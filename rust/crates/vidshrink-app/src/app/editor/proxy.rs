use super::{audio::AudioWork, text::overlay_row};
use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use std::collections::BTreeMap;
use vidshrink_core::edit::proxy;
use vidshrink_ffmpeg::{edit_media, ffprobe::probe_media, tools::Tools};

#[derive(Default)]
pub(crate) struct ProxyPanel {
    work: Option<AudioWork>,
    paths: BTreeMap<String, String>,
}

impl ProxyPanel {
    pub(crate) fn cancel(&mut self) {
        self.work = None;
    }

    pub(crate) fn preview_sources(&self, sources: &[String]) -> Vec<String> {
        sources
            .iter()
            .map(|source| self.paths.get(source).unwrap_or(source).clone())
            .collect()
    }
}

#[derive(Clone, Copy)]
enum Task {
    Discover,
    Create,
    Remove,
}

fn process_proxies(
    task: Task,
    folder: &Path,
    sources: &[String],
    cancel: &Cancel,
) -> Result<BTreeMap<String, String>, String> {
    let tools = if matches!(task, Task::Create) {
        Some(Tools::locate(None).map_err(|error| error.to_string())?)
    } else {
        None
    };
    let mut paths = BTreeMap::new();
    for source in sources {
        if cancel.is_canceled() {
            break;
        }
        if let Some(tools) = &tools
            && edit_media::find_proxy(folder, source).is_none()
        {
            let info = probe_media(tools, Path::new(source), false, cancel)
                .map_err(|error| error.to_string())?;
            if info.width > 0 && info.height > 0 && info.duration_seconds > 0.0 {
                edit_media::create_proxy(
                    &tools.ffmpeg,
                    source,
                    folder,
                    info.duration_seconds,
                    (info.width, info.height),
                    cancel,
                    None,
                )
                .map_err(|error| error.to_string())?;
            }
        }
        if matches!(task, Task::Remove) {
            edit_media::delete_proxies(folder, source, None);
        }
        if let Some(path) = edit_media::find_proxy(folder, source) {
            paths.insert(source.clone(), path.to_string_lossy().into_owned());
        }
    }
    Ok(paths)
}

impl VidShrinkApp {
    pub(in crate::app) fn discover_editor_proxies(&mut self, cx: &mut Context<Self>) {
        self.start_proxy_task(Task::Discover, cx);
    }

    fn start_proxy_task(&mut self, task: Task, cx: &mut Context<Self>) {
        if self.editor.loading
            || self.editor.sources.is_empty()
            || self.editor.proxy_panel.work.is_some()
            || self
                .editor
                .export_handle
                .as_ref()
                .is_some_and(|handle| handle.snapshot().0)
        {
            return;
        }
        if matches!(task, Task::Remove) && !self.editor.proxy_panel.paths.is_empty() {
            self.editor.proxy_panel.paths.clear();
            if let Err(error) = self.editor.rebuild_preview(self.editor_playing) {
                self.editor_edit_error(&error, cx);
            }
        }
        let work = AudioWork::default();
        let id = work.id.clone();
        let cancel = work.cancel.clone();
        self.editor.proxy_panel.work = Some(work);
        let sources = self.editor.sources.clone();
        let folder = self.storage_dir.join(proxy::FOLDER_NAME);
        let worker = cx
            .background_executor()
            .spawn(async move { process_proxies(task, &folder, &sources, &cancel) });
        cx.spawn(async move |this, cx| {
            let result = worker.await;
            let _ = this.update(cx, |app, cx| {
                if !app
                    .editor
                    .proxy_panel
                    .work
                    .as_ref()
                    .is_some_and(|work| Arc::ptr_eq(&work.id, &id))
                {
                    return;
                }
                app.editor.proxy_panel.work = None;
                match result {
                    Ok(paths) => {
                        let includes_proxy = !paths.is_empty();
                        let changed = app.editor.proxy_panel.paths != paths;
                        app.editor.proxy_panel.paths = paths;
                        if changed
                            && let Err(error) = app.editor.rebuild_preview(app.editor_playing)
                        {
                            app.editor_edit_error(&error, cx);
                            return;
                        }
                        match task {
                            Task::Create if includes_proxy => {
                                app.status_line = tr("editor.proxy.ready")
                            }
                            Task::Remove if !includes_proxy => {
                                app.status_line = tr("editor.proxy.deleted")
                            }
                            Task::Remove => app.status_line = tr("rust.ui.editor.proxy_locked"),
                            _ => {}
                        }
                    }
                    Err(error) => {
                        app.editor_edit_error(&tr_fmt("editor.proxy.failed", &[&error]), cx)
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::app) fn render_proxy_controls(&self, cx: &mut Context<Self>) -> AnyElement {
        let panel = &self.editor.proxy_panel;
        if panel.work.is_some() {
            return overlay_row()
                .child(tr("rust.ui.editor.media_working"))
                .child(action_button(
                    "editor-proxy-cancel",
                    tr("main.action.cancel"),
                    false,
                    cx.listener(|app, _, _, cx| {
                        app.editor.proxy_panel.cancel();
                        cx.notify();
                    }),
                ))
                .into_any_element();
        }
        let missing = self
            .editor
            .sources
            .iter()
            .any(|source| !panel.paths.contains_key(source));
        let mut row = overlay_row().when(missing, |row| {
            row.child(action_button(
                "editor-proxy-create",
                tr("editor.proxy.create"),
                false,
                cx.listener(|app, _, _, cx| app.start_proxy_task(Task::Create, cx)),
            ))
        });
        if panel.paths.is_empty() {
            if self
                .editor
                .source_info
                .as_ref()
                .is_some_and(proxy::is_heavy)
            {
                row = row.child(tr("editor.proxy.suggest"));
            }
        } else {
            row = row
                .child(action_button(
                    "editor-proxy-delete",
                    tr("editor.proxy.delete"),
                    false,
                    cx.listener(|app, _, _, cx| app.start_proxy_task(Task::Remove, cx)),
                ))
                .child(tr("editor.proxy.ready"));
        }
        row.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_proxy_paths_replace_only_available_preview_media() {
        let panel = ProxyPanel {
            paths: BTreeMap::from([("one.mp4".into(), "one-proxy.mp4".into())]),
            ..Default::default()
        };
        let sources = vec!["one.mp4".into(), "two.mp4".into()];
        assert_eq!(
            panel.preview_sources(&sources),
            ["one-proxy.mp4", "two.mp4"]
        );
        assert_eq!(sources, ["one.mp4", "two.mp4"]);
    }
}
