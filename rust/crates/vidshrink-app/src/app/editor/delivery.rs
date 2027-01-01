use super::{audio::AudioWork, text::overlay_row};
use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use vidshrink_core::edit::project::EditProject;
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::edit_batch::{EditBatch, EditBatchState, EditBatchSummary};
use vidshrink_ffmpeg::{edit_assets::source_stamp, edit_projects, runner::Runner, tools::Tools};

#[derive(Default)]
pub(crate) struct DeliveryPanel {
    open: bool,
    work: Option<AudioWork>,
}

impl DeliveryPanel {
    pub(in crate::app) fn cancel(&mut self) {
        self.work = None;
    }
}

fn run_batch(
    paths: Vec<String>,
    cancel: &Cancel,
) -> Result<(EditBatchSummary, Vec<String>), String> {
    let tools = Tools::locate(None).map_err(|error| error.to_string())?;
    let capabilities = Capabilities::load(&tools, cancel).map_err(|error| error.to_string())?;
    let runner = Runner {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let mut batch = EditBatch::default();
    batch.add(paths);
    let summary = batch.run(cancel, |path| runner.deliver_project(path, None), |_| {});
    let errors = batch
        .items()
        .iter()
        .filter_map(|item| match item.state() {
            EditBatchState::Failed(error) => Some(error.to_string()),
            _ => None,
        })
        .collect();
    Ok((summary, errors))
}

impl VidShrinkApp {
    fn start_delivery_work(&mut self, cx: &mut Context<Self>) -> Option<(Arc<()>, Cancel)> {
        if !self.editor_edit_allowed() || self.editor.delivery_panel.work.is_some() {
            return None;
        }
        let work = AudioWork::default();
        let token = (work.id.clone(), work.cancel.clone());
        self.editor.delivery_panel.work = Some(work);
        cx.notify();
        Some(token)
    }

    fn finish_delivery_work(&mut self, id: &Arc<()>, cx: &mut Context<Self>) -> bool {
        if !self
            .editor
            .delivery_panel
            .work
            .as_ref()
            .is_some_and(|work| Arc::ptr_eq(&work.id, id))
        {
            return false;
        }
        self.editor.delivery_panel.work = None;
        cx.notify();
        self.editor_edit_allowed()
    }

    fn choose_batch_projects(&mut self, cx: &mut Context<Self>) {
        let Some((id, cancel)) = self.start_delivery_work(cx) else {
            return;
        };
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr("editor.batch.add").into()),
        });
        cx.spawn(async move |this, cx| {
            let report = if let Ok(Ok(Some(paths))) = selection.await
                && !cancel.is_canceled()
            {
                let task = cx.background_executor().spawn(async move {
                    let paths = paths
                        .into_iter()
                        .map(|path| path.to_string_lossy().into_owned())
                        .collect();
                    run_batch(paths, &cancel)
                });
                Some(task.await)
            } else {
                None
            };
            let _ = this.update(cx, |app, cx| {
                if !app.finish_delivery_work(&id, cx) {
                    return;
                }
                match report {
                    Some(Ok((summary, errors))) => {
                        let counts = [
                            &summary.done.to_string(),
                            &summary.failed.to_string(),
                            &summary.canceled.to_string(),
                        ];
                        app.status_line = tr_fmt(
                            "rust.ui.editor.batch_summary",
                            &[counts[0], counts[1], counts[2]],
                        );
                        if !errors.is_empty() {
                            app.status_line
                                .push_str(&format!(" · {}", errors.join(" · ")));
                        }
                        cx.notify();
                    }
                    Some(Err(error)) => app.editor_edit_error(&error, cx),
                    None => {}
                }
            });
        })
        .detach();
    }

    fn choose_project_save(&mut self, cx: &mut Context<Self>) {
        let Some((id, cancel)) = self.start_delivery_work(cx) else {
            return;
        };
        let job = self.editor.build_export_job();
        let selection = cx.prompt_for_new_path(&self.storage_dir, Some("VidShrink.vsproj.json"));
        cx.spawn(async move |this, cx| {
            let result = if let Ok(Ok(Some(path))) = selection.await
                && !cancel.is_canceled()
            {
                let task = cx.background_executor().spawn(async move {
                    let job = job?;
                    let output = path.to_string_lossy();
                    if job
                        .sources
                        .iter()
                        .any(|path| edit_projects::same_path(path, &output))
                    {
                        return Err(tr_fmt("editor.batch.same-output", &[&output]));
                    }
                    let mut stamps = job
                        .sources
                        .iter()
                        .map(|path| source_stamp(path).ok_or_else(|| tr("editor.project.stale")));
                    let primary = stamps.next().ok_or_else(|| tr("editor.project.stale"))??;
                    let extras = stamps.collect::<Result<Vec<_>, _>>()?;
                    let mut project = EditProject::from_timeline(primary, &job.timeline, extras)
                        .map_err(|error| error.to_string())?;
                    project.export_mode = Some(crate::editor::mode_key(job.mode).into());
                    project.audio_track = job.audio_track;
                    if cancel.is_canceled() {
                        return Ok(String::new());
                    }
                    edit_projects::write(&path, &project).map_err(|error| error.to_string())?;
                    Ok(output.into_owned())
                });
                Some(task.await)
            } else {
                None
            };
            let _ = this.update(cx, |app, cx| {
                if !app.finish_delivery_work(&id, cx) {
                    return;
                }
                match result {
                    Some(Ok(path)) if !path.is_empty() => {
                        app.status_line = tr_fmt("editor.project.saved", &[&path]);
                        cx.notify();
                    }
                    Some(Err(error)) => app.editor_edit_error(&error, cx),
                    _ => {}
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn render_delivery_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "editor-delivery-panel",
                tr("editor.batch.open"),
                self.editor.delivery_panel.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.delivery_panel.open = !app.editor.delivery_panel.open;
                    cx.notify();
                }),
            ));
        if !self.editor.delivery_panel.open {
            return panel.into_any_element();
        }
        if self.editor.delivery_panel.work.is_some() {
            return panel
                .child(
                    overlay_row()
                        .child(tr("rust.ui.editor.media_working"))
                        .child(action_button(
                            "editor-delivery-cancel",
                            tr("main.action.cancel"),
                            false,
                            cx.listener(|app, _, _, cx| {
                                app.editor.delivery_panel.cancel();
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element();
        }
        panel
            .child(
                overlay_row()
                    .child(action_button(
                        "editor-save-project",
                        tr("editor.project.save"),
                        false,
                        cx.listener(|app, _, _, cx| app.choose_project_save(cx)),
                    ))
                    .child(action_button(
                        "editor-batch",
                        tr("editor.batch.start"),
                        false,
                        cx.listener(|app, _, _, cx| app.choose_batch_projects(cx)),
                    )),
            )
            .into_any_element()
    }
}
