use super::text::overlay_row;
use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use vidshrink_core::edit::audio::{EditAudioClip, EditAudioKind};
use vidshrink_core::edit::music::EditMusic;
use vidshrink_core::edit::{EditClip, EditError, EditTimeline, seconds, ticks};
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::ffprobe::probe_media;
use vidshrink_ffmpeg::tools::Tools;

const LEVELS: [f64; 6] = [-24., -18., -12., -6., 0., 6.];

pub(super) struct AudioWork {
    pub(super) id: Arc<()>,
    pub(super) cancel: Cancel,
}

impl Default for AudioWork {
    fn default() -> Self {
        Self {
            id: Arc::new(()),
            cancel: Cancel::default(),
        }
    }
}

impl Drop for AudioWork {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Default)]
pub(crate) struct AudioPanel {
    open: bool,
    selected: usize,
    work: Option<AudioWork>,
}

impl AudioPanel {
    pub(in crate::app) fn cancel(&mut self) {
        self.work = None;
    }
}

enum AudioInput {
    Music,
    Extra,
    Detach { index: usize, clip: Box<EditClip> },
}

fn music_at(
    timeline: &EditTimeline,
    path: &str,
    duration: i64,
    playhead: i64,
    fps: f64,
) -> Result<EditMusic, EditError> {
    let end = timeline.duration();
    let frame = if fps.is_finite() && fps > 0.0 {
        1.0 / fps
    } else {
        0.0
    };
    let start = if frame > 0.0 {
        ticks(vidshrink_core::sayi::yuvarla(seconds(playhead) / frame, 0) * frame)
    } else {
        playhead
    };
    let start = if start >= end - ticks(frame).max(1) || start.saturating_add(duration) > end {
        0
    } else {
        start.max(0)
    };
    let previous = timeline.music();
    let music = EditMusic::new(
        path,
        duration,
        start,
        previous.map_or(-12.0, EditMusic::level_db),
    )?;
    if let Some(previous) = previous {
        music.with_duck(
            previous.duck(),
            previous.duck_db(),
            previous.duck_release_ms(),
        )
    } else {
        Ok(music)
    }
}

fn update_music(
    timeline: &mut EditTimeline,
    change: impl FnOnce(EditMusic, i64) -> Result<Option<EditMusic>, EditError>,
) -> Result<bool, EditError> {
    let Some(music) = timeline.music().cloned() else {
        return Ok(false);
    };
    let next = change(music, timeline.duration())?;
    Ok(timeline.set_music(next))
}

impl VidShrinkApp {
    fn choose_editor_audio(&mut self, music: bool, cx: &mut Context<Self>) {
        if !self.editor_edit_allowed() || self.editor.audio_panel.work.is_some() {
            return;
        }
        let work = AudioWork::default();
        let id = work.id.clone();
        self.editor.audio_panel.work = Some(work);
        let prompt = tr(if music {
            "editor.music.add"
        } else {
            "rust.ui.editor.add_audio"
        });
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            let path = match selection.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            let _ = this.update(cx, |app, cx| {
                if app
                    .editor
                    .audio_panel
                    .work
                    .as_ref()
                    .is_some_and(|work| Arc::ptr_eq(&work.id, &id))
                {
                    app.editor.audio_panel.work = None;
                    if let Some(path) = path {
                        let input = if music {
                            AudioInput::Music
                        } else {
                            AudioInput::Extra
                        };
                        app.probe_editor_audio(path, input, cx);
                    } else {
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn detach_editor_audio(&mut self, cx: &mut Context<Self>) {
        let index = self.editor.selected_clip;
        let Some(clip) = self.editor.timeline.clips().get(index) else {
            return;
        };
        let Some(source) = self.editor.sources.get(clip.source) else {
            return;
        };
        if clip.effects.muted
            || clip.reversed()
            || clip.speed() != vidshrink_core::edit::ClipSpeed::NORMAL
        {
            self.editor_edit_error(&tr("editor.sound.detach.failed"), cx);
            return;
        }
        self.probe_editor_audio(
            PathBuf::from(source),
            AudioInput::Detach {
                index,
                clip: Box::new(clip.clone()),
            },
            cx,
        );
    }

    fn probe_editor_audio(&mut self, path: PathBuf, kind: AudioInput, cx: &mut Context<Self>) {
        if !self.editor_edit_allowed() || self.editor.audio_panel.work.is_some() {
            return;
        }
        let at = self.editor.playhead_ticks;
        let fps = self
            .editor
            .source_info
            .as_ref()
            .map_or(0.0, |info| info.fps);
        let work = AudioWork::default();
        let id = work.id.clone();
        let cancel = work.cancel.clone();
        self.editor.audio_panel.work = Some(work);
        let source = path.clone();
        let task = cx.background_executor().spawn(async move {
            let tools = Tools::locate(None).map_err(|error| error.to_string())?;
            probe_media(&tools, &source, false, &cancel).map_err(|error| error.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                if !app
                    .editor
                    .audio_panel
                    .work
                    .as_ref()
                    .is_some_and(|work| Arc::ptr_eq(&work.id, &id))
                {
                    return;
                }
                app.editor.audio_panel.work = None;
                cx.notify();
                if !app.editor_edit_allowed() {
                    return;
                }
                let duration = match result {
                    Ok(info) if info.has_audio() && info.duration_seconds > 0.0 => {
                        ticks(info.duration_seconds)
                    }
                    Ok(_) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        app.editor_edit_error(&tr_fmt("editor.music.failed", &[&name]), cx);
                        return;
                    }
                    Err(error) => {
                        app.editor_edit_error(&error, cx);
                        return;
                    }
                };
                let Some(path) = path.to_str() else {
                    app.editor_edit_error(&EditError::Path.to_string(), cx);
                    return;
                };
                let selected = app.editor.timeline.audio_clips().len();
                app.apply_timeline_edit(cx, |timeline| match kind {
                    AudioInput::Music => {
                        let music = music_at(timeline, path, duration, at, fps)?;
                        Ok(timeline.set_music(Some(music)))
                    }
                    AudioInput::Extra => {
                        let start = at.clamp(0, timeline.duration().saturating_sub(1));
                        let clip = EditAudioClip::new(
                            path,
                            duration,
                            (0, duration),
                            start,
                            0.0,
                            EditAudioKind::Narration,
                        )?;
                        timeline.add_audio(clip);
                        Ok(true)
                    }
                    AudioInput::Detach { index, clip } => {
                        if timeline.clips().get(index) != Some(clip.as_ref()) {
                            return Ok(false);
                        }
                        timeline.detach_audio(index, path)
                    }
                });
                if app.editor.timeline.audio_clips().len() > selected {
                    app.editor.audio_panel.selected = selected;
                }
            });
        })
        .detach();
        cx.notify();
    }
}

impl VidShrinkApp {
    pub(in crate::app) fn render_audio_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "editor-audio-panel",
                tr("rust.ui.editor.audio_panel"),
                self.editor.audio_panel.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.audio_panel.open = !app.editor.audio_panel.open;
                    cx.notify();
                }),
            ));
        if !self.editor.audio_panel.open {
            return panel.into_any_element();
        }
        let mut import = overlay_row();
        if self.editor.audio_panel.work.is_some() {
            import = import
                .child(tr("rust.ui.editor.media_working"))
                .child(action_button(
                    "editor-audio-cancel",
                    tr("main.action.cancel"),
                    false,
                    cx.listener(|app, _, _, cx| {
                        app.editor.audio_panel.cancel();
                        cx.notify();
                    }),
                ));
        } else {
            let key = if self.editor.timeline.music().is_some() {
                "editor.music.replace"
            } else {
                "editor.music.add"
            };
            import = import
                .child(action_button(
                    key,
                    tr(key),
                    true,
                    cx.listener(|app, _, _, cx| app.choose_editor_audio(true, cx)),
                ))
                .child(action_button(
                    "editor-extra-audio",
                    tr("rust.ui.editor.add_audio"),
                    false,
                    cx.listener(|app, _, _, cx| app.choose_editor_audio(false, cx)),
                ))
                .child(action_button(
                    "editor-detach-audio",
                    tr("editor.sound.detach"),
                    false,
                    cx.listener(|app, _, _, cx| app.detach_editor_audio(cx)),
                ));
        }
        panel
            .child(import)
            .when_some(self.editor.timeline.music(), |panel, music| {
                panel.child(self.render_music_controls(music, cx))
            })
            .child(self.render_extra_audio(cx))
            .into_any_element()
    }

    fn render_music_controls(&self, music: &EditMusic, cx: &mut Context<Self>) -> AnyElement {
        let filename = Path::new(music.path())
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let levels = audio_levels(
            "editor.music.level",
            music.level_db(),
            cx,
            |app, value, cx| {
                app.apply_timeline_edit(cx, |timeline| {
                    update_music(timeline, |music, _| {
                        music.placed(music.start(), value).map(Some)
                    })
                });
            },
        );
        let mut duck = overlay_row().child(action_button(
            "editor-music-duck",
            tr("editor.music.duck.on"),
            music.duck(),
            cx.listener(|app, _, _, cx| {
                app.apply_timeline_edit(cx, |timeline| {
                    update_music(timeline, |music, _| {
                        let args = (!music.duck(), music.duck_db(), music.duck_release_ms());
                        music.with_duck(args.0, args.1, args.2).map(Some)
                    })
                })
            }),
        ));
        if music.duck() {
            duck = duck.child(tr("editor.music.duck.amount"));
            for db in [6, 12, 18, 24] {
                duck = duck.child(action_button_aria(
                    ("editor-duck-db", db as u32),
                    format!("{db} dB"),
                    format!("{} {db} dB", tr("editor.music.duck.amount")),
                    music.duck_db() == f64::from(db),
                    cx.listener(move |app, _, _, cx| {
                        app.apply_timeline_edit(cx, |timeline| {
                            update_music(timeline, |music, _| {
                                let release = music.duck_release_ms();
                                music.with_duck(true, f64::from(db), release).map(Some)
                            })
                        });
                    }),
                ));
            }
            for (key, release) in [
                ("editor.music.duck.fast", 150),
                (
                    "editor.music.duck.medium",
                    EditMusic::DEFAULT_DUCK_RELEASE_MS,
                ),
                ("editor.music.duck.slow", 1000),
            ] {
                duck = duck.child(action_button(
                    key,
                    tr_fmt(key, &[&release.to_string()]),
                    music.duck_release_ms() == release,
                    cx.listener(move |app, _, _, cx| {
                        app.apply_timeline_edit(cx, |timeline| {
                            update_music(timeline, |music, _| {
                                let db = music.duck_db();
                                music.with_duck(true, db, release).map(Some)
                            })
                        })
                    }),
                ));
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(
                overlay_row()
                    .child(tr_fmt("editor.music.placed", &[&filename]))
                    .child(action_button(
                        "editor-music-move",
                        tr("editor.music.to-playhead"),
                        false,
                        cx.listener(move |app, _, _, cx| {
                            let at = app.editor.playhead_ticks;
                            app.apply_timeline_edit(cx, |timeline| {
                                update_music(timeline, |music, duration| {
                                    music
                                        .placed(
                                            at.clamp(0, duration.saturating_sub(1)),
                                            music.level_db(),
                                        )
                                        .map(Some)
                                })
                            })
                        }),
                    ))
                    .child(action_button(
                        "editor-music-remove",
                        tr("editor.music.remove"),
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.apply_timeline_edit(cx, |timeline| Ok(timeline.set_music(None)))
                        }),
                    )),
            )
            .child(levels)
            .child(duck)
            .into_any_element()
    }

    fn render_extra_audio(&self, cx: &mut Context<Self>) -> AnyElement {
        let index = self.editor.audio_panel.selected;
        let mut options = overlay_row();
        for (i, clip) in self.editor.timeline.audio_clips().iter().enumerate() {
            let label = Path::new(clip.path())
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            options = options.child(action_button(
                ("editor-audio-track", i),
                label,
                i == index,
                cx.listener(move |app, _, _, cx| {
                    app.editor.audio_panel.selected = i;
                    cx.notify();
                }),
            ));
        }
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(options);
        if let Some(clip) = self.editor.timeline.audio_clips().get(index) {
            panel = panel.child(audio_levels(
                "editor.sound.level",
                clip.level_db(),
                cx,
                move |app, level, cx| {
                    app.apply_timeline_edit(cx, |timeline| timeline.set_audio_level(index, level))
                },
            ));
            let mut controls = overlay_row()
                .child(action_button(
                    "editor-audio-move",
                    tr("editor.sound.to-playhead"),
                    false,
                    cx.listener(move |app, _, _, cx| {
                        let at = app.editor.playhead_ticks;
                        app.apply_timeline_edit(cx, |timeline| {
                            timeline
                                .move_audio(index, at.min(timeline.duration().saturating_sub(1)))
                        });
                    }),
                ))
                .child(action_button(
                    "editor-audio-remove",
                    tr("editor.sound.remove"),
                    false,
                    cx.listener(move |app, _, _, cx| {
                        app.apply_timeline_edit(cx, |timeline| {
                            timeline.delete_audio(index).map(|()| true)
                        });
                        app.editor.audio_panel.selected =
                            index.min(app.editor.timeline.audio_clips().len().saturating_sub(1));
                    }),
                ));
            for (head, key) in [
                (true, "rust.ui.editor.audio_trim_head"),
                (false, "rust.ui.editor.audio_trim_tail"),
            ] {
                controls = controls.child(action_button(
                    key,
                    tr(key),
                    false,
                    cx.listener(move |app, _, _, cx| {
                        let at = app.editor.playhead_ticks;
                        app.apply_timeline_edit(cx, |timeline| {
                            timeline.trim_audio(index, head, at)
                        });
                    }),
                ));
            }
            panel = panel.child(controls);
        }
        panel.into_any_element()
    }
}

fn audio_levels(
    key: &'static str,
    current: f64,
    cx: &mut Context<VidShrinkApp>,
    apply: impl Fn(&mut VidShrinkApp, f64, &mut Context<VidShrinkApp>) + Copy + 'static,
) -> AnyElement {
    let name = tr(key);
    let mut row = overlay_row().child(format!("{name}: {} dB", bicim(current, "0.#")));
    for (index, level) in LEVELS.into_iter().enumerate() {
        let label = format!("{} dB", bicim(level, "0"));
        row = row.child(action_button_aria(
            (key, index),
            label.clone(),
            format!("{name}: {label}"),
            current == level,
            cx.listener(move |app, _, _, cx| apply(app, level, cx)),
        ));
    }
    row.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vidshrink_core::edit::project::{EditProject, SourceStamp};

    #[test]
    fn editor_audio_replacement_keeps_mix_settings_and_project_state() {
        let mut timeline = EditTimeline::from_source(ticks(5.0)).unwrap();
        let first = music_at(&timeline, "first.wav", ticks(3.0), ticks(1.25), 25.0).unwrap();
        assert_eq!(first.start(), ticks(1.24));
        timeline.set_music(Some(
            first
                .placed(ticks(1.24), -6.0)
                .unwrap()
                .with_duck(true, 18.0, 1000)
                .unwrap(),
        ));
        let replacement = music_at(&timeline, "second.wav", ticks(3.0), ticks(3.0), 25.0).unwrap();
        assert_eq!(replacement.start(), 0);
        assert_eq!(replacement.level_db(), -6.0);
        assert!(replacement.duck());
        assert_eq!(replacement.duck_db(), 18.0);
        assert_eq!(replacement.duck_release_ms(), 1000);
        timeline.set_music(Some(replacement));
        let clip = EditAudioClip::new(
            "extra.wav",
            ticks(3.0),
            (0, ticks(3.0)),
            ticks(0.5),
            -3.0,
            EditAudioKind::Narration,
        )
        .unwrap();
        timeline.add_audio(clip);
        assert!(timeline.undo());
        assert!(timeline.audio_clips().is_empty());
        assert!(timeline.redo());

        let stamp = SourceStamp {
            path: "video.mp4".into(),
            size: 12,
            modified_utc_ticks: 42,
        };
        let project = EditProject::from_timeline(stamp.clone(), &timeline, vec![]).unwrap();
        let loaded = EditProject::parse(&project.to_json(), |_| None).unwrap();
        let restored = loaded.to_job(|_| Some(stamp.clone())).unwrap().timeline;
        assert_eq!(restored.music(), timeline.music());
        assert_eq!(restored.audio_clips(), timeline.audio_clips());
    }
}
