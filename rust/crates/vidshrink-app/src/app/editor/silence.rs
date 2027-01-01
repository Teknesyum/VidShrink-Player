use super::{audio::AudioWork, text::overlay_row};
use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use vidshrink_core::edit::export::tracks;
use vidshrink_core::edit::silence::{self, IdleAction, SilenceCutOptions, SilenceScan};
use vidshrink_core::edit::{EditError, EditTimeline, clip::Range, seconds};
use vidshrink_core::sayi::bicim;
use vidshrink_ffmpeg::edit_media::scan_silence;
use vidshrink_ffmpeg::tools::Tools;

#[derive(Default)]
pub(crate) struct SilencePanel {
    open: bool,
    options: SilenceCutOptions,
    report: Option<SilenceScan>,
    actions: Vec<IdleAction>,
    work: Option<AudioWork>,
}

impl SilencePanel {
    pub(in crate::app) fn cancel(&mut self) {
        self.work = None;
        self.report = None;
        self.actions.clear();
    }

    fn ranges(&self, duration: i64) -> Vec<Range> {
        self.report
            .as_ref()
            .filter(|scan| scan.options.same_scan(&self.options))
            .map_or_else(Vec::new, |scan| {
                silence::to_ticks(&silence::plan(scan.all(), seconds(duration), &self.options))
            })
    }
}

fn apply_ranges(
    timeline: &mut EditTimeline,
    ranges: &[Range],
    actions: &[IdleAction],
) -> Result<bool, EditError> {
    let (cuts, faster) = silence::split(ranges, actions);
    timeline.reshape_source(&cuts, &faster, silence::SPEED_FACTOR, 0)
}

#[derive(Clone, Copy)]
enum OptionField {
    Threshold,
    Minimum,
    Before,
    After,
}

impl OptionField {
    fn key(self) -> &'static str {
        match self {
            Self::Threshold => "editor.silence.threshold",
            Self::Minimum => "editor.silence.min",
            Self::Before => "editor.silence.padding-start",
            Self::After => "editor.silence.padding-end",
        }
    }

    fn value(self, options: &SilenceCutOptions) -> f64 {
        match self {
            Self::Threshold => options.threshold_db,
            Self::Minimum => options.min_seconds,
            Self::Before => options.padding_start_seconds,
            Self::After => options.padding_end_seconds,
        }
    }

    fn offset(self, options: &mut SilenceCutOptions, direction: f64) {
        let step = if matches!(self, Self::Threshold) {
            5.0
        } else {
            0.1
        };
        let next = vidshrink_core::sayi::yuvarla(self.value(options) + direction * step, 2);
        match self {
            Self::Threshold => {
                options.threshold_db = next.clamp(
                    SilenceCutOptions::MIN_THRESHOLD_DB,
                    SilenceCutOptions::MAX_THRESHOLD_DB,
                )
            }
            Self::Minimum => {
                options.min_seconds =
                    next.clamp(silence::SCAN_MIN_SECONDS, SilenceCutOptions::MAX_SECONDS)
            }
            Self::Before => {
                options.padding_start_seconds = next.clamp(0.0, SilenceCutOptions::MAX_SECONDS)
            }
            Self::After => {
                options.padding_end_seconds = next.clamp(0.0, SilenceCutOptions::MAX_SECONDS)
            }
        }
    }
}

impl VidShrinkApp {
    fn scan_editor_silence(&mut self, cx: &mut Context<Self>) {
        if !self.editor_edit_allowed()
            || !self.editor.silence_panel.options.is_valid()
            || self.editor.silence_panel.work.is_some()
        {
            return;
        }
        let (Some(source), Some(duration)) = (
            self.editor.sources.first().cloned(),
            self.editor.timeline.source_duration(),
        ) else {
            return;
        };
        let options = self.editor.silence_panel.options.clone();
        self.editor.silence_panel.cancel();
        let work = AudioWork::default();
        let id = work.id.clone();
        let cancel = work.cancel.clone();
        self.editor.silence_panel.work = Some(work);
        let task = cx.background_executor().spawn(async move {
            let tools = Tools::locate(None).map_err(|error| error.to_string())?;
            scan_silence(
                &tools.ffmpeg,
                &source,
                &options,
                seconds(duration),
                &cancel,
                |_| {},
            )
            .map_err(|error| error.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |app, cx| {
                let panel = &mut app.editor.silence_panel;
                if !panel
                    .work
                    .as_ref()
                    .is_some_and(|work| Arc::ptr_eq(&work.id, &id))
                {
                    return;
                }
                panel.work = None;
                match result {
                    Ok(report) => {
                        panel.report = Some(report);
                        panel.actions = vec![IdleAction::Cut; panel.ranges(duration).len()];
                        cx.notify();
                    }
                    Err(error) => app.editor_edit_error(&error, cx),
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn apply_editor_silence(&mut self, cx: &mut Context<Self>) {
        if !self.editor_edit_allowed() {
            return;
        }
        let panel = &self.editor.silence_panel;
        let ranges = panel.ranges(self.editor.timeline.source_duration().unwrap_or(0));
        let actions = panel.actions.clone();
        if !ranges.is_empty() {
            self.apply_timeline_edit(cx, |timeline| apply_ranges(timeline, &ranges, &actions));
            self.editor.silence_panel.cancel();
            cx.notify();
        }
    }

    pub(in crate::app) fn render_silence_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let panel = &self.editor.silence_panel;
        let mut root = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "editor-scan-panel",
                tr("editor.silence.panel"),
                panel.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.silence_panel.open = !app.editor.silence_panel.open;
                    cx.notify();
                }),
            ));
        if !panel.open {
            return root.into_any_element();
        }
        if panel.work.is_some() {
            return root
                .child(
                    overlay_row()
                        .child(tr("editor.silence.scanning"))
                        .child(action_button(
                            "editor-cancel-scan",
                            tr("main.action.cancel"),
                            false,
                            cx.listener(|app, _, _, cx| {
                                app.editor.silence_panel.cancel();
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element();
        }
        let mut source = overlay_row()
            .child(action_button(
                "editor-scan-audio",
                tr("editor.silence.audio"),
                panel.options.silence,
                cx.listener(|app, _, _, cx| {
                    app.editor.silence_panel.cancel();
                    app.editor.silence_panel.options.silence =
                        !app.editor.silence_panel.options.silence;
                    cx.notify();
                }),
            ))
            .child(action_button(
                "editor-scan-black",
                tr("editor.silence.black"),
                panel.options.black,
                cx.listener(|app, _, _, cx| {
                    app.editor.silence_panel.cancel();
                    app.editor.silence_panel.options.black =
                        !app.editor.silence_panel.options.black;
                    cx.notify();
                }),
            ));
        let track_count = self
            .editor
            .source_info
            .as_ref()
            .map_or(0, |info| tracks::streams(info).len());
        for index in 0..track_count {
            let label = format!("{} {}", tr("editor.silence.track"), index + 1);
            source = source.child(action_button(
                ("editor-scan-track", index),
                label,
                panel.options.audio_track == index as i32,
                cx.listener(move |app, _, _, cx| {
                    app.editor.silence_panel.cancel();
                    app.editor.silence_panel.options.audio_track = index as i32;
                    cx.notify();
                }),
            ));
        }
        let mut options = overlay_row();
        for field in [
            OptionField::Threshold,
            OptionField::Minimum,
            OptionField::Before,
            OptionField::After,
        ] {
            let key = field.key();
            let label = tr(key);
            options = options.child(format!(
                "{label}: {}",
                bicim(field.value(&panel.options), "0.##")
            ));
            for (i, dir, glyph) in [(0u32, -1.0, "−"), (1, 1.0, "+")] {
                options = options.child(action_button_aria(
                    (key, i),
                    glyph,
                    format!("{label} {glyph}"),
                    false,
                    cx.listener(move |app, _, _, cx| {
                        let panel = &mut app.editor.silence_panel;
                        let old = panel.options.clone();
                        field.offset(&mut panel.options, dir);
                        if !old.same_scan(&panel.options) {
                            panel.cancel();
                        }
                        panel.actions.clear();
                        let duration = app.editor.timeline.source_duration().unwrap_or(0);
                        panel
                            .actions
                            .resize(panel.ranges(duration).len(), IdleAction::Cut);
                        cx.notify();
                    }),
                ));
            }
        }
        if panel.options.is_valid() {
            source = source.child(action_button(
                "editor-start-scan",
                tr("editor.silence.scan"),
                true,
                cx.listener(|app, _, _, cx| app.scan_editor_silence(cx)),
            ));
        }
        root = root.child(source).child(options);
        if panel.report.is_none() {
            return root.into_any_element();
        }

        let ranges = panel.ranges(self.editor.timeline.source_duration().unwrap_or(0));
        if ranges.is_empty() {
            return root.child(tr("editor.silence.none")).into_any_element();
        }
        let mut decisions = div()
            .id("editor-scan-results")
            .max_h(px(tema::SPACE_5 * 6.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1));
        for (index, &(from, to)) in ranges.iter().enumerate() {
            let action = panel.actions.get(index).copied().unwrap_or_default();
            let key = match action {
                IdleAction::Cut => "editor.cut",
                IdleAction::Keep => "rust.ui.editor.keep_span",
                IdleAction::Speed => "editor.speed",
            };
            decisions = decisions.child(action_button(
                ("editor-idle-span", index),
                format!(
                    "{}–{} · {}",
                    crate::editor::format_ticks(from),
                    crate::editor::format_ticks(to),
                    tr(key)
                ),
                action != IdleAction::Keep,
                cx.listener(move |app, _, _, cx| {
                    if let Some(action) = app.editor.silence_panel.actions.get_mut(index) {
                        *action = action.next();
                        cx.notify();
                    }
                }),
            ));
        }
        let cut_count = panel
            .actions
            .iter()
            .filter(|action| **action == IdleAction::Cut)
            .count();
        root.child(tr_fmt(
            "editor.silence.found",
            &[&ranges.len().to_string(), &cut_count.to_string()],
        ))
        .child(decisions)
        .when(
            panel
                .actions
                .iter()
                .any(|action| *action != IdleAction::Keep),
            |root| {
                root.child(action_button(
                    "editor-apply-silence",
                    tr("editor.silence.apply"),
                    true,
                    cx.listener(|app, _, _, cx| app.apply_editor_silence(cx)),
                ))
            },
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vidshrink_core::edit::ticks;

    #[test]
    fn editor_scan_uses_detected_source_ranges_and_one_undo_step() {
        let options = SilenceCutOptions {
            black: true,
            ..Default::default()
        };
        let report = SilenceScan {
            silence: vec![silence::IdleSpan {
                start: 1.0,
                end: 2.0,
            }],
            black: vec![silence::IdleSpan {
                start: 3.0,
                end: 4.0,
            }],
            options: options.clone(),
        };
        let mut panel = SilencePanel {
            options,
            report: Some(report),
            actions: vec![IdleAction::Cut, IdleAction::Speed],
            ..Default::default()
        };
        let mut timeline = EditTimeline::from_source(ticks(5.0)).unwrap();
        let ranges = panel.ranges(ticks(5.0));
        assert_eq!(ranges.len(), 2);
        assert!(apply_ranges(&mut timeline, &ranges, &panel.actions).unwrap());
        assert!(timeline.duration() < ticks(4.0));
        assert!(timeline.undo());
        assert_eq!(timeline.duration(), ticks(5.0));
        panel.options.threshold_db -= 5.0;
        assert!(panel.ranges(ticks(5.0)).is_empty());
    }
    #[test]
    fn editor_silence_scan_and_ducked_export_use_real_ffmpeg() {
        use vidshrink_core::edit::export::ExportMode;
        use vidshrink_core::edit::music::EditMusic;
        use vidshrink_core::edit::project::EditProjectJob;
        use vidshrink_ffmpeg::ffprobe::probe_media;
        use vidshrink_ffmpeg::tools::run;

        let Ok(tools) = Tools::locate(None) else {
            return;
        };
        let folder = std::env::temp_dir().join(format!("vs-editor-audio-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let source = folder.join("source.mp4");
        let sound = folder.join("tone.wav");
        let cancel = Cancel::default();
        for (args, path) in [
            (
                &[
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=black:s=160x90:r=25",
                    "-f",
                    "lavfi",
                    "-i",
                    "anullsrc",
                    "-t",
                    "2",
                    "-c:v",
                    "libx264",
                    "-threads",
                    "2",
                    "-c:a",
                    "aac",
                ][..],
                &source,
            ),
            (&["-f", "lavfi", "-i", "sine=f=400", "-t", "2"][..], &sound),
        ] {
            let mut command: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y"]
                .into_iter()
                .chain(args.iter().copied())
                .map(str::to_owned)
                .collect();
            command.push(path.to_string_lossy().into_owned());
            let captured = run(
                &tools.ffmpeg,
                &command,
                Some(Duration::from_secs(20)),
                &cancel,
            )
            .unwrap();
            assert_eq!(
                captured.code,
                0,
                "{}",
                String::from_utf8_lossy(&captured.stderr)
            );
        }
        let source_path = source.to_str().unwrap();
        let scan = scan_silence(
            &tools.ffmpeg,
            source_path,
            &SilenceCutOptions {
                black: true,
                ..Default::default()
            },
            2.0,
            &cancel,
            |_| {},
        )
        .unwrap();
        assert!(!scan.silence.is_empty() && !scan.black.is_empty());
        let mut timeline = EditTimeline::from_source(ticks(2.0)).unwrap();
        let music = EditMusic::new(sound.to_str().unwrap(), ticks(2.0), 0, -12.0)
            .unwrap()
            .with_duck(true, 12.0, 400)
            .unwrap();
        timeline.set_music(Some(music));
        let job = EditProjectJob {
            sources: vec![source_path.into()],
            timeline,
            mode: ExportMode::Full,
            audio_track: Default::default(),
        };
        let state = Arc::new(std::sync::Mutex::new(
            crate::editor::EditorExportState::default(),
        ));
        let output = folder.join("mixed.mp4");
        let result = crate::editor::run_editor_export(&job, &output, &cancel, &state);
        assert_eq!(
            result.status,
            crate::editor::EditorExportStatus::Completed,
            "{:?}",
            result.message
        );
        assert!(
            probe_media(&tools, &output, false, &cancel)
                .unwrap()
                .has_audio()
        );
        let _ = std::fs::remove_dir_all(folder);
    }
}
