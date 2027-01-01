use super::{audio::AudioWork, media, text::overlay_row};
use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use vidshrink_core::edit::music::EditMusic;
use vidshrink_core::edit::transition::TransitionKind;
use vidshrink_core::edit::{ClipTransition, seconds, slideshow, still, ticks};
use vidshrink_core::media::MediaInfo;
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::{edit_media, ffprobe::probe_media, tools::Tools};

pub(crate) struct SlidePanel {
    open: bool,
    picks: Vec<String>,
    music: Option<PathBuf>,
    fit: bool,
    seconds: f64,
    kind: Option<TransitionKind>,
    transition_time: f64,
    work: Option<AudioWork>,
}

impl Default for SlidePanel {
    fn default() -> Self {
        Self {
            open: false,
            picks: Vec::new(),
            music: None,
            fit: false,
            seconds: slideshow::DEFAULT_SECONDS,
            kind: None,
            transition_time: ClipTransition::DEFAULT_SECONDS,
            work: None,
        }
    }
}

impl SlidePanel {
    pub(in crate::app) fn cancel(&mut self) {
        self.work = None;
    }
}

struct SlideRequest {
    picks: Vec<String>,
    music_path: Option<PathBuf>,
    fit: bool,
    seconds: f64,
    kind: Option<TransitionKind>,
    transition_time: f64,
    info: Option<MediaInfo>,
    folder: PathBuf,
    storage: PathBuf,
}

struct SlideResult {
    files: Vec<media::Generated>,
    durations: Vec<i64>,
    transition: Option<ClipTransition>,
    music: Option<(String, i64)>,
    first: Option<crate::editor::EditorLoadedSource>,
}

fn build_slides(request: SlideRequest, cancel: &Cancel) -> Result<SlideResult, String> {
    let tools = Tools::locate(None).map_err(|error| error.to_string())?;
    let music = request
        .music_path
        .as_ref()
        .map(|path| {
            let info =
                probe_media(&tools, path, false, cancel).map_err(|error| error.to_string())?;
            if !info.has_audio() || info.duration_seconds <= 0.0 {
                return Err(tr_fmt(
                    "editor.music.failed",
                    &[&path.file_name().unwrap_or_default().to_string_lossy()],
                ));
            }
            Ok((
                path.to_str()
                    .ok_or_else(|| tr("rust.ui.editor.slide_invalid"))?
                    .to_owned(),
                ticks(info.duration_seconds),
            ))
        })
        .transpose()?;
    let count = request.picks.len();
    if count == 0 {
        return Err(tr("rust.ui.editor.slide_invalid"));
    }
    let existing = request.info.is_some();
    let mut info = if let Some(info) = request.info {
        info
    } else {
        let shape = image::image_dimensions(&request.picks[0])
            .ok()
            .map(|(width, height)| MediaInfo {
                width: i32::try_from(width).unwrap_or(i32::MAX),
                height: i32::try_from(height).unwrap_or(i32::MAX),
                ..MediaInfo::default()
            });
        let (width, height) = still::image_frame(shape.as_ref());
        MediaInfo {
            width,
            height,
            fps: still::FALLBACK_FPS,
            par_num: 1,
            par_den: 1,
            ..MediaInfo::default()
        }
    };
    info.fps = still::rate(Some(&info));
    let duration = if request.fit {
        music.as_ref().map_or(request.seconds, |(_, duration)| {
            slideshow::fit_seconds(seconds(*duration), count)
        })
    } else {
        request.seconds
    };
    let plan = slideshow::plan(
        count,
        duration,
        request.kind.map_or(0.0, |_| request.transition_time),
        info.fps,
    );
    let transition = request
        .kind
        .filter(|_| plan.transition_seconds > 0.0)
        .map(|kind| ClipTransition::new(kind, ticks(plan.transition_seconds)))
        .transpose()
        .map_err(|error| error.to_string())?;
    let mut files = Vec::with_capacity(count);
    let mut durations = Vec::with_capacity(count);
    for (image, duration) in request.picks.into_iter().zip(plan.seconds) {
        if cancel.is_canceled() {
            return Err(tr("main.action.cancel"));
        }
        let prepared = media::make_media(
            media::Request::Image(PathBuf::from(image)),
            &request.folder,
            Some(&info),
            duration,
            0,
            cancel,
        )?;
        let media::Prepared::Still { file, duration, .. } = prepared else {
            unreachable!()
        };
        files.push(file);
        durations.push(duration);
    }
    let first = if existing {
        None
    } else {
        Some(crate::editor::load_editor_source(
            &files[0].path,
            &request.storage,
        )?)
    };
    Ok(SlideResult {
        files,
        durations,
        transition,
        music,
        first,
    })
}

fn append_slides(
    timeline: &mut vidshrink_core::edit::EditTimeline,
    lengths: &[i64],
    transition: Option<ClipTransition>,
    first: bool,
    music: Option<(String, i64)>,
) -> Result<usize, vidshrink_core::edit::EditError> {
    let music = music
        .map(|(path, duration)| {
            let previous = timeline.music();
            let new = EditMusic::new(
                &path,
                duration,
                if first { 0 } else { timeline.duration() },
                previous.map_or(-12.0, EditMusic::level_db),
            )?;
            if let Some(previous) = previous {
                new.with_duck(
                    previous.duck(),
                    previous.duck_db(),
                    previous.duck_release_ms(),
                )
            } else {
                Ok(new)
            }
        })
        .transpose()?;
    if lengths.is_empty() {
        if music.is_some() {
            timeline.set_music(music);
        }
        return Ok(0);
    }
    timeline.append_sources(lengths, transition, first, music)
}

impl VidShrinkApp {
    fn choose_slide_files(&mut self, music: bool, cx: &mut Context<Self>) {
        if self.editor.slide_panel.work.is_some() || self.editor.loading {
            return;
        }
        let work = AudioWork::default();
        let id = work.id.clone();
        self.editor.slide_panel.work = Some(work);
        let prompt = if music {
            "editor.music.add"
        } else {
            "editor.slides.pick"
        };
        let rx = cx.prompt_for_paths(PathPromptOptions {
            directories: false,
            files: true,
            multiple: !music,
            prompt: Some(tr(prompt).into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = if let Ok(Ok(Some(paths))) = rx.await {
                Some(paths)
            } else {
                None
            };
            let _ = this.update(cx, |app, cx| {
                let panel = &mut app.editor.slide_panel;
                if !panel
                    .work
                    .as_ref()
                    .is_some_and(|work| Arc::ptr_eq(&work.id, &id))
                {
                    return;
                }
                panel.work = None;
                if let Some(paths) = picked {
                    if music {
                        panel.music = paths.into_iter().next();
                    } else {
                        let paths: Vec<_> = paths
                            .into_iter()
                            .filter_map(|path| path.into_os_string().into_string().ok())
                            .collect();
                        panel.picks = slideshow::order(&paths, &edit_media::proxy_key);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn start_editor_slides(&mut self, cx: &mut Context<Self>) {
        if self.editor.loading
            || self
                .editor
                .export_handle
                .as_ref()
                .is_some_and(|job| job.snapshot().0)
        {
            return;
        }
        let panel = &mut self.editor.slide_panel;
        if panel.work.is_some() || panel.picks.is_empty() {
            return;
        }
        let request = SlideRequest {
            picks: panel.picks.clone(),
            music_path: panel.music.clone(),
            fit: panel.fit,
            seconds: panel.seconds,
            kind: panel.kind,
            transition_time: panel.transition_time,
            info: self.editor.source_info.clone(),
            folder: crate::editor::project_store_dir(&self.storage_dir).join(still::FOLDER_NAME),
            storage: self.storage_dir.clone(),
        };
        let work = AudioWork::default();
        let id = work.id.clone();
        let cancel = work.cancel.clone();
        panel.work = Some(work);
        let task = cx
            .background_executor()
            .spawn(async move { build_slides(request, &cancel) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                if !app
                    .editor
                    .slide_panel
                    .work
                    .as_ref()
                    .is_some_and(|work| Arc::ptr_eq(&work.id, &id))
                {
                    return;
                }
                app.editor.slide_panel.work = None;
                cx.notify();
                if app.editor.loading
                    || app
                        .editor
                        .export_handle
                        .as_ref()
                        .is_some_and(|job| job.snapshot().0)
                {
                    return;
                }
                match result {
                    Ok(mut result) => {
                        let first = result.first.is_some();
                        let skip = usize::from(first);
                        let count = result.files.len();
                        if let Some(loaded) = result.first.take() {
                            result.files[0].keep = true;
                            app.install_editor_source(loaded, cx);
                        }
                        match append_slides(
                            &mut app.editor.timeline,
                            &result.durations[skip..],
                            result.transition,
                            first,
                            result.music,
                        ) {
                            Ok(index) => {
                                for file in result.files.iter_mut().skip(skip) {
                                    app.editor
                                        .sources
                                        .push(file.path.to_string_lossy().into_owned());
                                    file.keep = true;
                                }
                                app.editor.selected_clip = index;
                                app.after_editor_timeline_change(
                                    tr_fmt("editor.slides.done", &[&count.to_string()]),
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
    pub(in crate::app) fn render_slide_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.editor.slide_panel;
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "editor-slides",
                tr("editor.slides.open"),
                state.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.slide_panel.open = !app.editor.slide_panel.open;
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
                            "editor-slides-cancel",
                            tr("main.action.cancel"),
                            false,
                            cx.listener(|app, _, _, cx| {
                                app.editor.slide_panel.cancel();
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element();
        }
        let mut files = overlay_row()
            .child(action_button(
                "editor-slide-images",
                tr("editor.slides.pick"),
                false,
                cx.listener(|app, _, _, cx| app.choose_slide_files(false, cx)),
            ))
            .child(tr_fmt(
                "editor.slides.count",
                &[&state.picks.len().to_string()],
            ))
            .child(action_button(
                "editor-slide-music",
                tr("editor.music.add"),
                false,
                cx.listener(|app, _, _, cx| app.choose_slide_files(true, cx)),
            ));
        if let Some(path) = &state.music {
            files = files
                .child(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                )
                .child(action_button(
                    "editor-no-music",
                    tr("editor.slides.no-music"),
                    false,
                    cx.listener(|app, _, _, cx| {
                        app.editor.slide_panel.music = None;
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "editor-fit-music",
                    tr("editor.slides.fit"),
                    state.fit,
                    cx.listener(|app, _, _, cx| {
                        app.editor.slide_panel.fit = !app.editor.slide_panel.fit;
                        cx.notify();
                    }),
                ));
        }

        let mut timings = overlay_row();
        for (transition, key, value) in [
            (false, "editor.slides.seconds", state.seconds),
            (
                true,
                "editor.clip.transition.duration",
                state.transition_time,
            ),
        ] {
            let label = tr(key);
            timings = timings.child(format!("{label}: {}", bicim(value, "0.##")));
            for (i, delta, glyph) in [(0u32, -0.5, "−"), (1, 0.5, "+")] {
                timings = timings.child(action_button_aria(
                    (key, i),
                    glyph,
                    format!("{label} {glyph}"),
                    false,
                    cx.listener(move |app, _, _, cx| {
                        let panel = &mut app.editor.slide_panel;
                        if transition {
                            panel.transition_time = (panel.transition_time + delta)
                                .clamp(ClipTransition::MIN_SECONDS, ClipTransition::MAX_SECONDS);
                        } else {
                            panel.seconds = still::clamp_seconds(panel.seconds + delta);
                        }
                        cx.notify();
                    }),
                ));
            }
        }
        let mut kinds = overlay_row().child(tr("editor.clip.transition"));
        for kind in [None].into_iter().chain(TransitionKind::ALL.map(Some)) {
            let key = format!(
                "editor.clip.transition.{}",
                kind.map_or("none", TransitionKind::key)
            );
            kinds = kinds.child(action_button(
                format!("slide-{key}"),
                tr(&key),
                kind == state.kind,
                cx.listener(move |app, _, _, cx| {
                    app.editor.slide_panel.kind = kind;
                    cx.notify();
                }),
            ));
        }
        panel
            .child(files)
            .child(timings)
            .child(kinds)
            .when(!state.picks.is_empty(), |panel| {
                panel.child(action_button(
                    "editor-slides-build",
                    tr("editor.slides.build"),
                    true,
                    cx.listener(|app, _, _, cx| app.start_editor_slides(cx)),
                ))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vidshrink_core::edit::EditTimeline;

    #[test]
    fn editor_slides_add_transitions_and_music_in_one_undo_step() {
        let mut timeline = EditTimeline::from_source(ticks(2.0)).unwrap();
        let transition = ClipTransition::new(TransitionKind::Dissolve, ticks(0.5)).unwrap();
        let plan = slideshow::plan(2, 2.0, 0.5, 30.0);
        let lengths: Vec<_> = plan.seconds.into_iter().map(ticks).collect();
        let index = append_slides(
            &mut timeline,
            &lengths,
            Some(transition),
            false,
            Some(("music.wav".into(), ticks(4.0))),
        )
        .unwrap();
        assert_eq!(index, 1);
        assert_eq!(timeline.clips()[1].transition, None);
        assert_eq!(timeline.clips()[2].transition, Some(transition));
        assert_eq!(timeline.music().unwrap().start(), ticks(2.0));
        assert!(timeline.undo());
        assert_eq!(timeline.clips().len(), 1);
        assert!(timeline.music().is_none());
    }
    #[test]
    fn editor_builds_still_slides_and_proxies_with_real_ffmpeg() {
        let Ok(tools) = Tools::locate(None) else {
            return;
        };
        let folder = std::env::temp_dir().join(format!("vs-slides-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut picks = Vec::new();
        for (name, color) in [
            ("a.png", [10, 30, 60, 255]),
            ("b.png", [220, 180, 120, 255]),
        ] {
            let path = folder.join(name);
            image::RgbaImage::from_pixel(160, 90, image::Rgba(color))
                .save(&path)
                .unwrap();
            picks.push(path.to_string_lossy().into_owned());
        }
        let request = SlideRequest {
            picks,
            music_path: None,
            fit: false,
            seconds: 0.5,
            kind: None,
            transition_time: 0.0,
            info: None,
            folder: folder.join("stills"),
            storage: folder.join("settings"),
        };
        let cancel = Cancel::default();
        let result = build_slides(request, &cancel).unwrap();
        assert_eq!(result.files.len(), 2);
        let first = result.first.as_ref().unwrap();
        assert_eq!((first.info.width, first.info.height), (160, 90));
        let proxy = edit_media::create_proxy(
            &tools.ffmpeg,
            &first.source_str,
            &folder.join("proxy"),
            first.info.duration_seconds,
            (first.info.width, first.info.height),
            &cancel,
            None,
        )
        .unwrap();
        assert_eq!(
            edit_media::find_proxy(&folder.join("proxy"), &first.source_str).as_deref(),
            Some(proxy.as_path())
        );
        assert!(
            probe_media(&tools, &proxy, false, &cancel)
                .unwrap()
                .duration_seconds
                > 0.0
        );
        drop(result);
        let _ = std::fs::remove_dir_all(folder);
    }
}
