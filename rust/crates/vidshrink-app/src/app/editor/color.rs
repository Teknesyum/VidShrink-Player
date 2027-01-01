use super::audio::AudioWork;
use super::clip::Number;
use super::text::overlay_row;
use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use std::io::Read;
use vidshrink_core::edit::lut::LutCube;
use vidshrink_core::edit::{ClipEffects, EditClip};
use vidshrink_core::sayi::yuvarla;

#[derive(Default)]
pub(crate) struct ColorPanel {
    open: bool,
    pending: Option<AudioWork>,
}

impl ColorPanel {
    pub(in crate::app) fn cancel(&mut self) {
        self.pending = None;
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ColorField {
    Brightness,
    Contrast,
    Saturation,
    Temperature,
    Shadows,
    Mids,
    Highlights,
    ShadowHue,
    ShadowAmount,
    MidHue,
    MidAmount,
    HighlightHue,
    HighlightAmount,
    LutMix,
}

impl ColorField {
    const ALL: [Self; 13] = [
        Self::Brightness,
        Self::Contrast,
        Self::Saturation,
        Self::Temperature,
        Self::Shadows,
        Self::Mids,
        Self::Highlights,
        Self::ShadowHue,
        Self::ShadowAmount,
        Self::MidHue,
        Self::MidAmount,
        Self::HighlightHue,
        Self::HighlightAmount,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Brightness => "editor.clip.brightness",
            Self::Contrast => "editor.clip.contrast",
            Self::Saturation => "editor.clip.saturation",
            Self::Temperature => "editor.clip.temperature",
            Self::Shadows => "editor.clip.curve-shadows",
            Self::Mids => "editor.clip.curve-mids",
            Self::Highlights => "editor.clip.curve-highlights",
            Self::ShadowHue => "editor.clip.shadow-hue",
            Self::ShadowAmount => "editor.clip.shadow-amount",
            Self::MidHue => "editor.clip.mid-hue",
            Self::MidAmount => "editor.clip.mid-amount",
            Self::HighlightHue => "editor.clip.highlight-hue",
            Self::HighlightAmount => "editor.clip.highlight-amount",
            Self::LutMix => "editor.clip.lut.mix",
        }
    }

    pub(super) fn value(self, fx: &ClipEffects) -> f64 {
        match self {
            Self::Brightness => fx.brightness,
            Self::Contrast => fx.contrast,
            Self::Saturation => fx.saturation,
            Self::Temperature => f64::from(fx.temperature),
            Self::Shadows => fx.curve_shadows,
            Self::Mids => fx.curve_mids,
            Self::Highlights => fx.curve_highlights,
            Self::ShadowHue => f64::from(fx.shadow_hue),
            Self::ShadowAmount => fx.shadow_amount,
            Self::MidHue => f64::from(fx.mid_hue),
            Self::MidAmount => fx.mid_amount,
            Self::HighlightHue => f64::from(fx.highlight_hue),
            Self::HighlightAmount => fx.highlight_amount,
            Self::LutMix => f64::from(fx.lut_mix),
        }
    }

    pub(super) fn update(self, fx: &mut ClipEffects, value: f64) {
        let integer = || yuvarla(value, 0) as i32;
        match self {
            Self::Brightness => fx.brightness = value,
            Self::Contrast => fx.contrast = value,
            Self::Saturation => fx.saturation = value,
            Self::Temperature => fx.temperature = integer(),
            Self::Shadows => fx.curve_shadows = value,
            Self::Mids => fx.curve_mids = value,
            Self::Highlights => fx.curve_highlights = value,
            Self::ShadowHue => fx.shadow_hue = integer(),
            Self::ShadowAmount => fx.shadow_amount = value,
            Self::MidHue => fx.mid_hue = integer(),
            Self::MidAmount => fx.mid_amount = value,
            Self::HighlightHue => fx.highlight_hue = integer(),
            Self::HighlightAmount => fx.highlight_amount = value,
            Self::LutMix => fx.lut_mix = integer(),
        }
    }
}

fn read_lut(path: &Path, cancel: &Cancel) -> Option<String> {
    const LIMIT: u64 = 64 * 1024 * 1024;
    let path = std::path::absolute(path).ok()?;
    let file = std::fs::File::open(&path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return None;
    }
    let mut file = file.take(LIMIT + 1);
    let mut data = Vec::new();
    let mut chunk = [0; 8192];
    while !cancel.is_canceled() {
        let len = file.read(&mut chunk).ok()?;
        if len == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..len]);
    }
    if cancel.is_canceled() || data.len() as u64 > LIMIT {
        return None;
    }
    let content = std::str::from_utf8(&data).ok()?;
    LutCube::parse(content.trim_start_matches('\u{feff}'))?;
    path.into_os_string().into_string().ok()
}

fn set_lut(fx: &ClipEffects, lut: Option<String>) -> ClipEffects {
    ClipEffects {
        lut_mix: if fx.lut.is_some() && lut.is_some() {
            fx.lut_mix
        } else {
            ClipEffects::MAX_LUT_MIX
        },
        lut,
        ..fx.clone()
    }
}

impl VidShrinkApp {
    fn choose_editor_lut(&mut self, cx: &mut Context<Self>) {
        if !self.editor_edit_allowed() || self.editor.color_panel.pending.is_some() {
            return;
        }
        let index = self.editor.selected_clip;
        let Some(clip) = self.editor.timeline.clips().get(index).cloned() else {
            return;
        };
        let job = AudioWork::default();
        let id = job.id.clone();
        let cancel = job.cancel.clone();
        self.editor.color_panel.pending = Some(job);
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("editor.clip.lut.files").into()),
        });
        cx.spawn(async move |this, cx| {
            let selection = match selection.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            let result = if let Some(path) = selection {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let work = cx
                    .background_executor()
                    .spawn(async move { read_lut(&path, &cancel) });
                Some((name, work.await))
            } else {
                None
            };
            let _ = this.update(cx, |app, cx| {
                if !app
                    .editor
                    .color_panel
                    .pending
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(&current.id, &id))
                {
                    return;
                }
                app.editor.color_panel.pending = None;
                cx.notify();
                if !app.editor_edit_allowed()
                    || app.editor.timeline.clips().get(index) != Some(&clip)
                {
                    return;
                }
                match result {
                    Some((_, Some(path))) => app.apply_timeline_edit(cx, |tl| {
                        tl.set_effects(&[index], |fx| set_lut(fx, Some(path.clone())))
                    }),
                    Some((name, None)) => {
                        app.editor_edit_error(&tr_fmt("editor.clip.lut.unreadable", &[&name]), cx)
                    }
                    None => {}
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::app) fn render_color_panel(
        &self,
        clip: &EditClip,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_1))
            .child(action_button(
                "editor-color-panel",
                tr("editor.text.color"),
                self.editor.color_panel.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.color_panel.open = !app.editor.color_panel.open;
                    cx.notify();
                }),
            ));
        if !self.editor.color_panel.open {
            return panel.into_any_element();
        }

        let mut fields = overlay_row();
        for field in ColorField::ALL {
            fields = fields.child(self.clip_number(Number::Color(field), clip, cx));
        }
        let mut presets = overlay_row().child(tr("editor.clip.look"));
        let fx = &clip.effects;
        for (key, preset) in [
            ("editor.clip.look.none", ClipEffects::default()),
            ("editor.clip.look.bw", ClipEffects::black_white()),
            ("editor.clip.look.old-film", ClipEffects::old_film()),
        ] {
            presets = presets.child(action_button(
                key,
                tr(key),
                fx.with_color(&preset) == *fx,
                cx.listener(move |app, _, _, cx| {
                    app.edit_clip(cx, |tl, index| {
                        tl.set_effects(&[index], |fx| fx.with_color(&preset))
                    })
                }),
            ));
        }
        presets = presets.child(action_button(
            "editor-auto-color",
            tr("editor.clip.auto-color"),
            fx.auto_color,
            cx.listener(|app, _, _, cx| {
                app.edit_clip(cx, |tl, index| {
                    tl.set_effects(&[index], |fx| ClipEffects {
                        auto_color: !fx.auto_color,
                        ..fx.clone()
                    })
                })
            }),
        ));
        let mut lut = overlay_row();
        if self.editor.color_panel.pending.is_some() {
            lut = lut
                .child(tr("rust.ui.editor.media_working"))
                .child(action_button(
                    "editor-lut-cancel",
                    tr("main.action.cancel"),
                    false,
                    cx.listener(|app, _, _, cx| {
                        app.editor.color_panel.cancel();
                        cx.notify();
                    }),
                ));
        } else {
            lut = lut.child(action_button(
                "editor-lut-load",
                tr("editor.clip.lut.load"),
                false,
                cx.listener(|app, _, _, cx| app.choose_editor_lut(cx)),
            ));
        }
        if let Some(path) = &fx.lut {
            lut = lut
                .child(
                    Path::new(path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                )
                .child(self.clip_number(Number::Color(ColorField::LutMix), clip, cx))
                .child(action_button(
                    "editor-lut-clear",
                    tr("editor.clip.lut.remove"),
                    false,
                    cx.listener(|app, _, _, cx| {
                        app.edit_clip(cx, |tl, index| {
                            tl.set_effects(&[index], |fx| set_lut(fx, None))
                        })
                    }),
                ));
        } else {
            lut = lut.child(tr("editor.clip.lut.none"));
        }
        panel
            .child(presets)
            .child(fields)
            .child(lut)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vidshrink_core::edit::{
        EditTimeline, filters,
        project::{EditProject, SourceStamp},
        ticks,
    };

    #[test]
    fn editor_color_adjustments_serialize_and_keep_match_and_geometry() {
        let mut timeline = EditTimeline::from_source(ticks(2.0)).unwrap();
        timeline
            .set_effects(&[0], |fx| ClipEffects {
                flip_h: true,
                match_gain: [1.1, 1.2, 0.9],
                ..fx.clone()
            })
            .unwrap();
        Number::Color(ColorField::Shadows)
            .edit(&mut timeline, 0, 0.2)
            .unwrap();
        timeline
            .set_effects(&[0], |fx| {
                set_lut(
                    &fx.with_color(&ClipEffects::old_film()),
                    Some("sample.cube".into()),
                )
            })
            .unwrap();
        Number::Color(ColorField::LutMix)
            .edit(&mut timeline, 0, 50.0)
            .unwrap();
        assert!(timeline.undo());
        assert!(timeline.redo());
        let stamp = SourceStamp {
            path: "video.mp4".into(),
            size: 1,
            modified_utc_ticks: 2,
        };
        let project = EditProject::from_timeline(stamp.clone(), &timeline, vec![]).unwrap();
        let restored = EditProject::parse(&project.to_json(), |path| Some(path.to_owned()))
            .unwrap()
            .to_job(|_| Some(stamp.clone()))
            .unwrap()
            .timeline;
        assert_eq!(timeline.clips(), restored.clips());
        let fx = &restored.clips()[0].effects;
        assert!(fx.flip_h && fx.has_match());
        assert!(
            filters::color_parts(fx, &|path, _| Some(path.into()))
                .iter()
                .any(|item| item.contains("lut3d"))
        );
    }
}
