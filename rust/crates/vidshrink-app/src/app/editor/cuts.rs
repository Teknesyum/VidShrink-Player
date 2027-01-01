use super::audio::AudioWork;
use super::text::overlay_row;
use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use vidshrink_core::edit::auto_split::AutoSplit;
use vidshrink_core::edit::cut_list::{self, CutListContext, CutListFormat};
use vidshrink_core::edit::project::otio;
use vidshrink_core::edit::scene_split;
use vidshrink_core::edit::{EditError, EditTimeline};
use vidshrink_core::media::MediaInfo;
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::capabilities::Capabilities;
use vidshrink_ffmpeg::edit_projects::same_path;
use vidshrink_ffmpeg::measure::{Meter, scene_seconds};
use vidshrink_ffmpeg::tools::Tools;

#[derive(Default)]
pub(crate) struct CutPanel {
    open: bool,
    work: Option<AudioWork>,
    mode: SplitMode,
    format: Document,
}

impl CutPanel {
    pub(in crate::app) fn cancel(&mut self) {
        self.work = None;
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum SplitMode {
    #[default]
    Count,
    Duration,
    Size,
}

impl SplitMode {
    fn key(self) -> &'static str {
        match self {
            Self::Count => "editor.split.count",
            Self::Duration => "editor.split.duration",
            Self::Size => "editor.split.size",
        }
    }

    fn split(self, value: f64, bytes: i64) -> AutoSplit {
        match self {
            Self::Count => AutoSplit::Count(value),
            Self::Duration => AutoSplit::Duration(value),
            Self::Size => AutoSplit::Size {
                megabytes: value,
                source_bytes: bytes,
            },
        }
    }

    fn values(self) -> &'static [f64] {
        match self {
            Self::Count => &[2., 3., 4., 5., 10., 20.],
            Self::Duration => &[1., 2., 5., 10., 30., 60.],
            Self::Size => &[5., 10., 25., 50., 100., 250.],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Document {
    #[default]
    Csv,
    Edl,
    FcpXml,
    Chapters,
    Otio,
}

impl Document {
    fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Edl => "edl",
            Self::FcpXml => "xml",
            Self::Chapters => "txt",
            Self::Otio => "otio",
        }
    }

    fn kind(self) -> Option<CutListFormat> {
        match self {
            Self::Csv => Some(CutListFormat::Csv),
            Self::Edl => Some(CutListFormat::Edl),
            Self::FcpXml => Some(CutListFormat::FcpXml),
            Self::Chapters => Some(CutListFormat::YouTube),
            Self::Otio => None,
        }
    }
}

fn propose_split(timeline: &mut EditTimeline, split: AutoSplit) -> Result<usize, EditError> {
    let duration = timeline.source_duration().ok_or(EditError::Duration)?;
    let boundaries = split.boundaries(duration)?;
    timeline.split_source(&boundaries, scene_split::MIN_PIECE_TICKS, 0)
}

fn scan_scenes(info: &MediaInfo, cancel: &Cancel) -> Result<Vec<i64>, String> {
    let tools = Tools::locate(None).map_err(|error| error.to_string())?;
    let capabilities = Capabilities::load(&tools, cancel).map_err(|error| error.to_string())?;
    let meter = Meter {
        tools: &tools,
        capabilities: &capabilities,
        cancel,
    };
    let scenes = meter
        .scenes(info)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| tr("rust.ui.editor.scene_unreadable"))?;
    Ok(scene_split::to_ticks(&scene_seconds(&scenes)))
}

fn read_document(
    path: &Path,
    timeline: &EditTimeline,
    sources: &[String],
    fps: f64,
) -> Result<vidshrink_core::edit::EditState, String> {
    let failure = || {
        tr_fmt(
            "editor.cutlist.unreadable",
            &[&path.file_name().unwrap_or_default().to_string_lossy()],
        )
    };
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let text = text.trim_start_matches('\u{feff}');
    let mut state = timeline.state().clone();
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("otio"))
    {
        let imported = otio::read(text).ok_or_else(failure)?;
        let source_ids = imported
            .sources
            .iter()
            .map(|imported| sources.iter().position(|known| same_path(known, imported)))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| tr("rust.ui.editor.otio_sources"))?;
        if !imported.markers.is_empty() || imported.skipped != 0 {
            return Err(tr("rust.ui.editor.otio_items"));
        }
        state.clips = imported
            .clips
            .into_iter()
            .map(|mut clip| {
                clip.source = *source_ids.get(clip.source).ok_or_else(failure)?;
                Ok(clip)
            })
            .collect::<Result<_, String>>()?;
        state.texts = imported.texts;
        state.music = imported.music;
    } else {
        let format = CutListFormat::of(path.to_str().ok_or_else(failure)?)
            .filter(|format| format.can_read())
            .ok_or_else(failure)?;
        let duration = timeline.source_duration().ok_or_else(failure)?;
        let rows = cut_list::read(format, text, fps, duration).ok_or_else(failure)?;
        state.clips = rows
            .iter()
            .map(|row| row.to_clip().map_err(|error| error.to_string()))
            .collect::<Result<_, _>>()?;
    }
    Ok(state)
}

fn document_text(
    document: Document,
    timeline: &EditTimeline,
    sources: &[String],
    info: &MediaInfo,
) -> Result<String, EditError> {
    let context = CutListContext {
        width: info.width,
        height: info.height,
        has_audio: info.has_audio(),
        ..CutListContext::new(sources, info.fps)
    };
    match document.kind() {
        Some(kind) => cut_list::write(kind, timeline, &context),
        None => otio::write(timeline, &context, &[]),
    }
}

impl VidShrinkApp {
    fn cut_job(&mut self, cx: &mut Context<Self>) -> Option<(Arc<()>, Cancel)> {
        if !self.editor_edit_allowed() || self.editor.cut_panel.work.is_some() {
            return None;
        }
        let work = AudioWork::default();
        let result = (work.id.clone(), work.cancel.clone());
        self.editor.cut_panel.work = Some(work);
        cx.notify();
        Some(result)
    }

    fn finish_cut_job(&mut self, id: &Arc<()>, cx: &mut Context<Self>) -> bool {
        if !self
            .editor
            .cut_panel
            .work
            .as_ref()
            .is_some_and(|work| Arc::ptr_eq(&work.id, id))
        {
            return false;
        }
        self.editor.cut_panel.work = None;
        cx.notify();
        true
    }

    fn start_editor_scene_scan(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.editor.source_info.clone() else {
            return;
        };
        let Some((id, cancel)) = self.cut_job(cx) else {
            return;
        };
        let job = cx
            .background_executor()
            .spawn(async move { scan_scenes(&info, &cancel) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |app, cx| {
                if !app.finish_cut_job(&id, cx) {
                    return;
                }
                match result {
                    Ok(boundaries) => app.apply_editor_split(cx, "editor.scene.done", |timeline| {
                        timeline.split_source(&boundaries, scene_split::MIN_PIECE_TICKS, 0)
                    }),
                    Err(error) => app.editor_edit_error(&error, cx),
                }
            });
        })
        .detach();
    }

    fn apply_editor_split(
        &mut self,
        cx: &mut Context<Self>,
        key: &'static str,
        split: impl FnOnce(&mut EditTimeline) -> Result<usize, EditError>,
    ) {
        if !self.editor_edit_allowed() {
            self.editor_edit_error(&tr("rust.ui.editor.cut_changed"), cx);
            return;
        }
        match split(&mut self.editor.timeline) {
            Ok(0) => {
                self.status_line = tr("editor.scene.none");
                cx.notify();
            }
            Ok(count) => self.after_editor_timeline_change(tr_fmt(key, &[&count.to_string()]), cx),
            Err(error) => self.editor_edit_error(&error.to_string(), cx),
        }
    }

    fn choose_cut_import(&mut self, cx: &mut Context<Self>) {
        let Some((id, cancel)) = self.cut_job(cx) else {
            return;
        };
        let original = self.editor.timeline.clone();
        let sources = self.editor.sources.clone();
        let fps = self
            .editor
            .source_info
            .as_ref()
            .map_or(0.0, |info| info.fps);
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("editor.cutlist.files").into()),
        });
        cx.spawn(async move |this, cx| {
            let result = if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
                && !cancel.is_canceled()
            {
                let snapshot = original.clone();
                let work = cx
                    .background_executor()
                    .spawn(async move { read_document(&path, &snapshot, &sources, fps) });
                Some(work.await)
            } else {
                None
            };
            let _ = this.update(cx, |app, cx| {
                if !app.finish_cut_job(&id, cx) {
                    return;
                }
                match result {
                    Some(_) if !app.editor_edit_allowed() => {
                        app.editor_edit_error(&tr("rust.ui.editor.cut_changed"), cx)
                    }
                    Some(Ok(state)) if app.editor.timeline.state() == original.state() => {
                        app.apply_timeline_edit(cx, |timeline| timeline.restore(state))
                    }
                    Some(Ok(_)) => app.editor_edit_error(&tr("rust.ui.editor.cut_changed"), cx),
                    Some(Err(error)) => app.editor_edit_error(&error, cx),
                    None => {}
                }
            });
        })
        .detach();
    }

    fn choose_cut_export(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.editor.source_info.clone() else {
            return;
        };
        let Some((id, cancel)) = self.cut_job(cx) else {
            return;
        };
        let timeline = self.editor.timeline.clone();
        let sources = self.editor.sources.clone();
        let document = self.editor.cut_panel.format;
        let name = format!("VidShrink.{}", document.extension());
        let rx = cx.prompt_for_new_path(&self.storage_dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let result = if let Ok(Ok(Some(path))) = rx.await
                && !cancel.is_canceled()
            {
                let work = cx.background_executor().spawn(async move {
                    let path = if path.extension().is_some() {
                        path
                    } else {
                        path.with_extension(document.extension())
                    };
                    let output = path.to_string_lossy();
                    if sources.iter().any(|source| same_path(source, &output)) {
                        return Err(tr_fmt("editor.batch.same-output", &[&output]));
                    }
                    let text = document_text(document, &timeline, &sources, &info)
                        .map_err(|error| error.to_string())?;
                    if cancel.is_canceled() {
                        return Ok(String::new());
                    }
                    std::fs::write(&path, text).map_err(|error| error.to_string())?;
                    Ok(output.into_owned())
                });
                Some(work.await)
            } else {
                None
            };
            let _ = this.update(cx, |app, cx| {
                if !app.finish_cut_job(&id, cx) {
                    return;
                }
                match result {
                    Some(Ok(path)) if !path.is_empty() => {
                        app.status_line = tr_fmt("editor.cutlist.exported", &[&path]);
                        cx.notify();
                    }
                    Some(Err(error)) => app.editor_edit_error(&error, cx),
                    _ => {}
                }
            });
        })
        .detach();
    }
}

impl VidShrinkApp {
    pub(in crate::app) fn render_cut_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.editor.cut_panel;
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "editor-cut-panel",
                tr("editor.split.auto"),
                state.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.cut_panel.open = !app.editor.cut_panel.open;
                    cx.notify();
                }),
            ));
        if !state.open {
            return panel.into_any_element();
        }
        if state.work.is_some() {
            return panel
                .child(
                    overlay_row()
                        .child(tr("rust.ui.editor.media_working"))
                        .child(action_button(
                            "editor-cut-cancel",
                            tr("main.action.cancel"),
                            false,
                            cx.listener(|app, _, _, cx| {
                                app.editor.cut_panel.cancel();
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element();
        }
        let mut modes = overlay_row().child(action_button(
            "editor-scan-scenes",
            tr("editor.scene.split"),
            false,
            cx.listener(|app, _, _, cx| app.start_editor_scene_scan(cx)),
        ));
        for mode in [SplitMode::Count, SplitMode::Duration, SplitMode::Size] {
            modes = modes.child(action_button(
                mode.key(),
                tr(mode.key()),
                mode == state.mode,
                cx.listener(move |app, _, _, cx| {
                    app.editor.cut_panel.mode = mode;
                    cx.notify();
                }),
            ));
        }
        let mut values = overlay_row().child(tr(state.mode.key()));
        for (index, value) in state.mode.values().iter().copied().enumerate() {
            let mode = state.mode;
            let value_text = bicim(value, "0.##");
            values = values.child(action_button_aria(
                ("editor-split-value", index),
                value_text.clone(),
                format!("{} · {value_text}", tr(mode.key())),
                false,
                cx.listener(move |app, _, _, cx| {
                    let bytes = app
                        .editor
                        .source_info
                        .as_ref()
                        .map_or(0, |info| info.file_size_bytes);
                    app.apply_editor_split(cx, "editor.split.done", |timeline| {
                        propose_split(timeline, mode.split(value, bytes))
                    });
                }),
            ));
        }
        let mut formats = overlay_row().child(action_button(
            "editor-import-cuts",
            tr("editor.cutlist.import"),
            false,
            cx.listener(|app, _, _, cx| app.choose_cut_import(cx)),
        ));
        for document in [
            Document::Csv,
            Document::Edl,
            Document::FcpXml,
            Document::Chapters,
            Document::Otio,
        ] {
            let extension = document.extension();
            formats = formats.child(action_button(
                format!("editor-cut-format-{extension}"),
                extension.to_ascii_uppercase(),
                document == state.format,
                cx.listener(move |app, _, _, cx| {
                    app.editor.cut_panel.format = document;
                    cx.notify();
                }),
            ));
        }
        formats = formats.child(action_button(
            "editor-export-cuts",
            tr("editor.cutlist.export"),
            true,
            cx.listener(|app, _, _, cx| app.choose_cut_export(cx)),
        ));
        panel
            .child(modes)
            .child(values)
            .child(formats)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vidshrink_core::edit::ticks;

    #[test]
    fn editor_auto_split_and_cut_list_roundtrip_preserve_order_and_undo() {
        let mut timeline = EditTimeline::from_source(ticks(6.0)).unwrap();
        assert_eq!(
            propose_split(&mut timeline, AutoSplit::Count(3.0)).unwrap(),
            2
        );
        let source = ["example.mp4".to_owned()];
        let info = MediaInfo {
            fps: 25.0,
            width: 320,
            height: 180,
            ..Default::default()
        };
        let csv = document_text(Document::Csv, &timeline, &source, &info).unwrap();
        let read = cut_list::read(CutListFormat::Csv, &csv, 25.0, ticks(6.0)).unwrap();
        assert_eq!(read, cut_list::entries(&timeline));
        for fmt in [
            Document::Edl,
            Document::FcpXml,
            Document::Chapters,
            Document::Otio,
        ] {
            assert!(
                !document_text(fmt, &timeline, &source, &info)
                    .unwrap()
                    .is_empty()
            );
        }
        let otio = document_text(Document::Otio, &timeline, &source, &info).unwrap();
        assert_eq!(otio::read(&otio).unwrap().clips, timeline.clips());
        assert!(timeline.undo());
        assert_eq!(timeline.clips().len(), 1);
    }
    #[test]
    fn editor_scene_scan_returns_real_ffmpeg_boundaries() {
        use vidshrink_ffmpeg::{ffprobe::probe_media, tools::run};
        let Ok(tools) = Tools::locate(None) else {
            return;
        };
        let folder = std::env::temp_dir().join(format!("vs-scenes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("two-scenes.mp4");
        let mut args: Vec<String> = [
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=black:s=160x90:r=24:d=2",
            "-f",
            "lavfi",
            "-i",
            "color=white:s=160x90:r=24:d=2",
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1:a=0",
            "-c:v",
            "libx264",
            "-threads",
            "2",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        args.push(path.to_string_lossy().into_owned());
        let cancel = Cancel::default();
        let sample = run(&tools.ffmpeg, &args, Some(Duration::from_secs(20)), &cancel).unwrap();
        assert_eq!(
            sample.code,
            0,
            "{}",
            String::from_utf8_lossy(&sample.stderr)
        );
        let info = probe_media(&tools, &path, false, &cancel).unwrap();
        let boundaries = scan_scenes(&info, &cancel).unwrap();
        let mut timeline = EditTimeline::from_source(ticks(info.duration_seconds)).unwrap();
        assert_eq!(
            timeline
                .split_source(&boundaries, scene_split::MIN_PIECE_TICKS, 0)
                .unwrap(),
            1
        );
        assert!((vidshrink_core::edit::seconds(timeline.clip_start(1).unwrap()) - 2.0).abs() < 0.1);
        let _ = std::fs::remove_dir_all(folder);
    }
}
