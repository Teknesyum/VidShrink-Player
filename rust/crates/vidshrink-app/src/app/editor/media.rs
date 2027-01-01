use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use std::sync::atomic::{AtomicU64, Ordering};
use vidshrink_core::edit::layer::VideoLayer;
use vidshrink_core::edit::still::{self, StillShape};
use vidshrink_core::edit::{EditError, EditTimeline, seconds, ticks};
use vidshrink_core::media::MediaInfo;
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::edit_media::still_name;
use vidshrink_ffmpeg::ffprobe::probe_media;
use vidshrink_ffmpeg::tools::{Tools, run};

struct MediaJob {
    token: Arc<()>,
    cancel: Cancel,
}

impl Drop for MediaJob {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub(crate) struct MediaPanel {
    open: bool,
    layer: usize,
    job: Option<MediaJob>,
    image_seconds: f64,
    freeze_seconds: f64,
}

impl Default for MediaPanel {
    fn default() -> Self {
        Self {
            open: false,
            layer: 0,
            job: None,
            image_seconds: still::IMAGE_SECONDS,
            freeze_seconds: still::FREEZE_SECONDS,
        }
    }
}

impl MediaPanel {
    pub(crate) fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.cancel();
        }
    }
}

pub(super) enum Request {
    Layer(PathBuf),
    Image(PathBuf),
    Color(&'static str),
    Freeze { source: String, at: f64 },
}

pub(super) enum Prepared {
    Layer(VideoLayer),
    Still {
        file: Generated,
        duration: i64,
        append: bool,
    },
}

pub(super) struct Generated {
    pub(super) path: PathBuf,
    pub(super) keep: bool,
}

impl Drop for Generated {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn unique_still(folder: &Path, extension: &str) -> Generated {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let nonce = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let name = still_name(
        "rust",
        &[
            &std::process::id().to_string(),
            &timestamp.to_string(),
            &nonce.to_string(),
        ],
    );
    let path = folder.join(name).with_extension(extension);
    Generated { path, keep: false }
}

pub(super) fn make_media(
    request: Request,
    folder: &Path,
    info: Option<&MediaInfo>,
    duration: f64,
    at: i64,
    cancel: &Cancel,
) -> Result<Prepared, String> {
    let tools = Tools::locate(None).map_err(|error| error.to_string())?;
    if let Request::Layer(path) = request {
        let media = probe_media(&tools, &path, false, cancel).map_err(|error| error.to_string())?;
        if media.width <= 0 || media.height <= 0 {
            return Err(tr_fmt(
                "editor.layer.failed",
                &[&path.file_name().unwrap_or_default().to_string_lossy()],
            ));
        }
        let path = path.to_str().ok_or_else(|| EditError::Path.to_string())?;
        return VideoLayer::new(path, ticks(media.duration_seconds), at)
            .map(Prepared::Layer)
            .map_err(|error| error.to_string());
    }

    let shape = StillShape {
        size: still::frame(info),
        fps: still::rate(info),
        seconds: duration,
    };
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let target = unique_still(folder, "mp4");
    let output = target
        .path
        .to_str()
        .ok_or_else(|| EditError::Path.to_string())?;
    let execute = |args: &[String]| {
        let out = run(&tools.ffmpeg, args, Some(Duration::from_secs(120)), cancel)
            .map_err(|error| error.to_string())?;
        if out.code != 0 {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
        Ok(())
    };
    let append = matches!(request, Request::Image(_));
    match request {
        Request::Image(path) => {
            let path = path.to_str().ok_or_else(|| EditError::Path.to_string())?;
            execute(&still::from_image(path, output, shape))?;
        }
        Request::Color(color) => {
            execute(&still::from_color(color, output, shape).map_err(|error| error.to_string())?)?;
        }
        Request::Freeze { source, at } => {
            let frame = unique_still(folder, "png");
            let frame_path = frame
                .path
                .to_str()
                .ok_or_else(|| EditError::Path.to_string())?;
            execute(&still::grab_frame(&source, at, frame_path))?;
            execute(&still::from_image(frame_path, output, shape))?;
        }
        Request::Layer(_) => unreachable!(),
    }
    let media =
        probe_media(&tools, &target.path, false, cancel).map_err(|error| error.to_string())?;
    Ok(Prepared::Still {
        file: target,
        duration: ticks(media.duration_seconds),
        append,
    })
}

fn place_still(
    timeline: &mut EditTimeline,
    duration: i64,
    at: Option<i64>,
) -> Result<usize, EditError> {
    match at {
        Some(at) => timeline.insert_source(duration, at.clamp(0, timeline.duration())),
        None => timeline
            .add_source(duration)
            .map(|_| timeline.clips().len() - 1),
    }
}

impl VidShrinkApp {
    fn choose_overlay_media(&mut self, layer: bool, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                tr(if layer {
                    "editor.layer.add"
                } else {
                    "rust.ui.editor.still_image"
                })
                .into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = selection.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |app, cx| {
                    app.start_overlay_media(
                        if layer {
                            Request::Layer(path)
                        } else {
                            Request::Image(path)
                        },
                        cx,
                    );
                });
            }
        })
        .detach();
    }

    fn freeze_at_playhead(&mut self, cx: &mut Context<Self>) {
        let timeline = &self.editor.timeline;
        let time = self
            .editor
            .playhead_ticks
            .min(timeline.duration().saturating_sub(1));
        let Ok(at) = timeline.to_source(time) else {
            return;
        };
        let Some(source) = timeline
            .clip_index_at(time)
            .and_then(|index| self.editor.sources.get(timeline.clips()[index].source))
            .cloned()
        else {
            return;
        };
        self.start_overlay_media(
            Request::Freeze {
                source,
                at: seconds(at),
            },
            cx,
        );
    }

    fn start_overlay_media(&mut self, request: Request, cx: &mut Context<Self>) {
        if !self.editor_edit_allowed() || self.editor.media_panel.job.is_some() {
            return;
        }
        let freezing = matches!(request, Request::Freeze { .. });
        let at = if freezing {
            self.editor
                .playhead_ticks
                .min(self.editor.timeline.duration().saturating_sub(1))
        } else {
            self.editor.playhead_ticks
        };
        let duration = if freezing {
            self.editor.media_panel.freeze_seconds
        } else {
            self.editor.media_panel.image_seconds
        };
        let info = self.editor.source_info.clone();
        let folder = crate::editor::project_store_dir(&self.storage_dir).join(still::FOLDER_NAME);
        let cancel = Cancel::default();
        let token = Arc::new(());
        self.editor.media_panel.job = Some(MediaJob {
            token: token.clone(),
            cancel: cancel.clone(),
        });
        let work = cx.background_executor().spawn(async move {
            make_media(request, &folder, info.as_ref(), duration, at, &cancel)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |app, cx| {
                if !app
                    .editor
                    .media_panel
                    .job
                    .as_ref()
                    .is_some_and(|job| Arc::ptr_eq(&job.token, &token))
                {
                    return;
                }
                app.editor.media_panel.job = None;
                if !app.editor_edit_allowed() {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(Prepared::Layer(layer)) => {
                        let index = app.editor.timeline.layers().len();
                        app.apply_timeline_edit(cx, |timeline| {
                            timeline.add_layer(layer).map(|_| true)
                        });
                        app.editor.media_panel.layer =
                            index.min(app.editor.timeline.layers().len().saturating_sub(1));
                    }
                    Ok(Prepared::Still {
                        mut file,
                        duration,
                        append,
                    }) => {
                        let path = file.path.to_string_lossy().into_owned();
                        match place_still(
                            &mut app.editor.timeline,
                            duration,
                            (!append).then_some(at),
                        ) {
                            Ok(index) => {
                                debug_assert_eq!(
                                    app.editor.timeline.clips()[index].source,
                                    app.editor.sources.len()
                                );
                                app.editor.selected_clip = index;
                                app.editor.sources.push(path);
                                file.keep = true;
                                app.after_editor_timeline_change(
                                    tr("rust.ui.editor.clip_updated"),
                                    cx,
                                );
                            }
                            Err(error) => app.editor_edit_error(&error.to_string(), cx),
                        }
                    }
                    Err(error) => app.editor_edit_error(&error, cx),
                }
            });
        })
        .detach();
        cx.notify();
    }
}

impl VidShrinkApp {
    fn update_layer(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut VideoLayer)) {
        let index = self.editor.media_panel.layer;
        self.apply_timeline_edit(cx, |timeline| {
            let Some(mut layer) = timeline.layers().get(index).cloned() else {
                return Ok(false);
            };
            change(&mut layer);
            timeline.update_layer(index, layer)
        });
    }

    pub(in crate::app) fn render_media_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        use super::text::overlay_row;
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(overlay_row().child(action_button(
                "editor-media-panel",
                tr("rust.ui.editor.media_panel"),
                self.editor.media_panel.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.media_panel.open = !app.editor.media_panel.open;
                    cx.notify();
                }),
            )));
        if !self.editor.media_panel.open {
            return panel.into_any_element();
        }
        let has_job = self.editor.media_panel.job.is_some();
        let mut stills = overlay_row();
        if has_job {
            stills = stills
                .child(tr("rust.ui.editor.media_working"))
                .child(action_button(
                    "editor-cancel-media",
                    tr("main.action.cancel"),
                    false,
                    cx.listener(|app, _, _, cx| {
                        app.editor.media_panel.cancel();
                        cx.notify();
                    }),
                ));
        } else {
            stills = stills
                .child(action_button(
                    "editor-still-image",
                    tr("rust.ui.editor.still_image"),
                    false,
                    cx.listener(|app, _, _, cx| app.choose_overlay_media(false, cx)),
                ))
                .child(action_button(
                    "editor-freeze",
                    tr("editor.still.freeze"),
                    false,
                    cx.listener(|app, _, _, cx| app.freeze_at_playhead(cx)),
                ));
            for (label, color) in [
                ("editor.still.black", still::BLACK),
                ("editor.still.white", still::WHITE),
            ] {
                stills = stills.child(action_button(
                    label,
                    tr(label),
                    false,
                    cx.listener(move |app, _, _, cx| {
                        app.start_overlay_media(Request::Color(color), cx);
                    }),
                ));
            }
        }
        for (freeze, key, value) in [
            (
                false,
                "editor.still.image-seconds",
                self.editor.media_panel.image_seconds,
            ),
            (
                true,
                "editor.still.freeze-seconds",
                self.editor.media_panel.freeze_seconds,
            ),
        ] {
            let name = tr(key);
            stills = stills.child(format!("{name}: {}", bicim(value, "0.##")));
            for (index, step, glyph) in [(0u32, -0.5, "−"), (1, 0.5, "+")] {
                stills = stills.child(action_button_aria(
                    (key, index),
                    glyph,
                    format!("{name} {glyph}"),
                    false,
                    cx.listener(move |app, _, _, cx| {
                        let target = if freeze {
                            &mut app.editor.media_panel.freeze_seconds
                        } else {
                            &mut app.editor.media_panel.image_seconds
                        };
                        *target = still::clamp_seconds(*target + step);
                        cx.notify();
                    }),
                ));
            }
        }

        let mut layers = overlay_row().child(tr("editor.layer"));
        if !has_job {
            layers = layers.child(action_button(
                "editor-add-layer",
                tr("editor.layer.add"),
                true,
                cx.listener(|app, _, _, cx| app.choose_overlay_media(true, cx)),
            ));
        }
        for (index, layer) in self.editor.timeline.layers().iter().enumerate() {
            let label = Path::new(layer.path())
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            layers = layers.child(action_button(
                ("editor-layer", index),
                label,
                self.editor.media_panel.layer == index,
                cx.listener(move |app, _, _, cx| {
                    app.editor.media_panel.layer = index;
                    cx.notify();
                }),
            ));
        }
        let panel = panel.child(stills).child(layers);
        let Some(layer) = self
            .editor
            .timeline
            .layers()
            .get(self.editor.media_panel.layer)
        else {
            return panel.into_any_element();
        };
        let mut controls = overlay_row()
            .child(action_button(
                "editor-layer-green",
                tr("editor.layer.green"),
                layer.chroma_key,
                cx.listener(|app, _, _, cx| {
                    app.update_layer(cx, |layer| layer.chroma_key = !layer.chroma_key)
                }),
            ))
            .child(action_button(
                "editor-layer-move",
                tr("editor.layer.to-playhead"),
                false,
                cx.listener(|app, _, _, cx| {
                    let at = app.editor.playhead_ticks;
                    app.update_layer(cx, |layer| layer.start = at);
                }),
            ))
            .child(action_button(
                "editor-layer-remove",
                tr("editor.layer.remove"),
                false,
                cx.listener(|app, _, _, cx| {
                    let index = app.editor.media_panel.layer;
                    app.apply_timeline_edit(cx, |timeline| {
                        timeline.delete_layer(index).map(|()| true)
                    });
                    app.editor.media_panel.layer =
                        index.min(app.editor.timeline.layers().len().saturating_sub(1));
                }),
            ));
        for (key, x, y) in [
            ("editor.layer.position.top-left", 0.05, 0.05),
            ("editor.layer.position.top-right", 0.95, 0.05),
            ("editor.layer.position.bottom-left", 0.05, 0.95),
            ("editor.layer.position.bottom-right", 0.95, 0.95),
            ("editor.layer.position.center", 0.5, 0.5),
        ] {
            controls = controls.child(action_button(
                key,
                tr(key),
                (layer.x, layer.y) == (x, y),
                cx.listener(move |app, _, _, cx| {
                    app.update_layer(cx, |layer| {
                        layer.x = x;
                        layer.y = y;
                    });
                }),
            ));
        }
        let size = tr("editor.layer.size");
        controls = controls.child(format!("{size} · {}%", bicim(layer.scale * 100.0, "0.#")));
        for (key, step, glyph) in [("layer-smaller", -0.05, "−"), ("layer-larger", 0.05, "+")] {
            controls = controls.child(action_button_aria(
                key,
                glyph,
                format!("{size} {glyph}"),
                false,
                cx.listener(move |app, _, _, cx| {
                    app.update_layer(cx, |layer| {
                        layer.scale =
                            (layer.scale + step).clamp(VideoLayer::MIN_SCALE, VideoLayer::MAX_SCALE)
                    });
                }),
            ));
        }
        panel.child(controls).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_still_insertion_and_video_layers_share_timeline_history() {
        let mut timeline = EditTimeline::from_source(ticks(5.0)).unwrap();
        let placed = place_still(&mut timeline, ticks(1.0), Some(0)).unwrap();
        assert_eq!(placed, 0);
        assert_eq!(timeline.clips()[placed].source, 1);
        let mut layer = VideoLayer::new("test.mp4", ticks(2.0), ticks(1.0)).unwrap();
        layer.chroma_key = true;
        assert_eq!(timeline.add_layer(layer.clone()).unwrap(), 0);
        assert!(timeline.undo());
        assert!(timeline.layers().is_empty());
        assert!(timeline.undo());
        assert_eq!(timeline.clips().len(), 1);
        assert!(timeline.redo());
        assert!(timeline.redo());
        assert_eq!(timeline.layers(), &[layer]);
    }
    #[test]
    fn editor_still_layer_and_title_render_with_real_ffmpeg() {
        if Tools::locate(None).is_err() {
            eprintln!("SKIPPED: ffmpeg/ffprobe");
            return;
        }
        let temp =
            std::env::temp_dir().join(format!("vidshrink-editor-overlay-{}", std::process::id()));
        let info = MediaInfo {
            width: 160,
            height: 90,
            fps: 25.0,
            ..Default::default()
        };
        let cancel = Cancel::default();
        let prepare =
            |color| make_media(Request::Color(color), &temp, Some(&info), 1.0, 0, &cancel).unwrap();
        let Prepared::Still {
            file: base,
            duration,
            ..
        } = prepare(still::BLACK)
        else {
            unreachable!()
        };
        let Prepared::Still {
            file: overlay,
            duration: overlay_duration,
            ..
        } = prepare(still::WHITE)
        else {
            unreachable!()
        };
        let primary = base.path.to_str().unwrap().to_owned();
        let other = overlay.path.to_str().unwrap().to_owned();
        let mut timeline = EditTimeline::from_source(duration).unwrap();
        let appended = place_still(&mut timeline, overlay_duration, None).unwrap();
        assert_eq!(appended, 1);
        timeline
            .add_layer(VideoLayer::new(&other, overlay_duration, 0).unwrap())
            .unwrap();
        let text = vidshrink_core::edit::text::TextLayer::new("Title", 0, duration).unwrap();
        timeline.add_text(text).unwrap();
        let job = vidshrink_core::edit::project::EditProjectJob {
            sources: vec![primary, other],
            timeline,
            mode: vidshrink_core::edit::export::ExportMode::Full,
            audio_track: Default::default(),
        };
        let state = Arc::new(std::sync::Mutex::new(
            crate::editor::EditorExportState::default(),
        ));
        let output = temp.join("export.mp4");
        let result = crate::editor::run_editor_export(&job, &output, &cancel, &state);
        assert_eq!(
            result.status,
            crate::editor::EditorExportStatus::Completed,
            "{:?}",
            result.message
        );
        let probed = probe_media(&Tools::locate(None).unwrap(), &output, false, &cancel).unwrap();
        assert_eq!((probed.width, probed.height), (160, 90));
        assert!((probed.duration_seconds - 2.0).abs() < 0.1);
        drop((base, overlay));
        let _ = std::fs::remove_dir_all(&temp);
    }
}
