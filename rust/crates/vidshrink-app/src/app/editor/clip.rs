use super::color::ColorField;
use crate::app::*;
use crate::i18n::{tr, tr_fmt};
use gpui::{Div, FocusHandle};
use vidshrink_core::edit::keyframes::{CropKey, Ease, TransformKey, VolumeKey};
use vidshrink_core::edit::ramp;
use vidshrink_core::edit::transition::TransitionKind;
use vidshrink_core::edit::{
    ClipEffects, ClipSpeed, ClipTransition, EditClip, EditError, EditTimeline, seconds, ticks,
};
use vidshrink_core::sayi::{bicim, yuvarla};

#[derive(Default)]
pub(crate) struct ClipPanel {
    open: bool,
    ease: Ease,
    input: Option<(usize, Number, String)>,
    focus: Option<FocusHandle>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Number {
    Transition,
    Speed,
    Scale,
    X,
    Y,
    Angle,
    Left,
    Top,
    Right,
    Bottom,
    Blur,
    FadeIn,
    FadeOut,
    Volume,
    Color(ColorField),
}

impl Number {
    fn label(self) -> &'static str {
        match self {
            Self::Transition => "editor.clip.transition.duration",
            Self::Speed => "editor.speed",
            Self::Scale => "editor.clip.scale",
            Self::X => "editor.clip.offset-x",
            Self::Y => "editor.clip.offset-y",
            Self::Angle => "editor.clip.angle",
            Self::Left => "rust.ui.editor.crop_left",
            Self::Top => "rust.ui.editor.crop_top",
            Self::Right => "rust.ui.editor.crop_right",
            Self::Bottom => "rust.ui.editor.crop_bottom",
            Self::Blur => "editor.clip.blur",
            Self::FadeIn => "editor.clip.fade-in",
            Self::FadeOut => "editor.clip.fade-out",
            Self::Volume => "editor.clip.volume",
            Self::Color(field) => field.label(),
        }
    }

    fn value(self, clip: &EditClip) -> f64 {
        let fx = &clip.effects;
        match self {
            Self::Transition => clip
                .transition
                .map_or(ClipTransition::DEFAULT_SECONDS, |t| seconds(t.duration())),
            Self::Speed => clip.speed().to_f64(),
            Self::Scale => fx.scale * 100.0,
            Self::X => fx.offset_x * 100.0,
            Self::Y => fx.offset_y * 100.0,
            Self::Angle => fx.angle,
            Self::Left => fx.crop_left * 100.0,
            Self::Top => fx.crop_top * 100.0,
            Self::Right => fx.crop_right * 100.0,
            Self::Bottom => fx.crop_bottom * 100.0,
            Self::Blur => fx.blur_sigma,
            Self::FadeIn => seconds(fx.fade_in),
            Self::FadeOut => seconds(fx.fade_out),
            Self::Volume => fx.volume_db,
            Self::Color(field) => field.value(fx),
        }
    }

    pub(super) fn edit(
        self,
        timeline: &mut EditTimeline,
        index: usize,
        value: f64,
    ) -> Result<bool, EditError> {
        let Some(clip) = timeline.clips().get(index) else {
            return Ok(false);
        };
        let length = seconds(clip.timeline_length());
        match self {
            Self::Transition => match clip.transition {
                Some(transition) => set_transition(timeline, index, Some(transition.kind()), value),
                None => Ok(false),
            },
            Self::Speed => {
                let speed = value.clamp(ClipSpeed::MIN.to_f64(), ClipSpeed::MAX.to_f64());
                timeline.set_speed(
                    index,
                    ClipSpeed::from_f64(speed).unwrap_or(ClipSpeed::NORMAL),
                    clip.reversed(),
                )
            }
            _ => timeline.set_effects(&[index], |original| {
                let mut fx = original.clone();
                match self {
                    Self::Scale => fx.scale = value / 100.0,
                    Self::X => fx.offset_x = value / 100.0,
                    Self::Y => fx.offset_y = value / 100.0,
                    Self::Angle => fx.angle = value,
                    Self::Left => fx.crop_left = value / 100.0,
                    Self::Top => fx.crop_top = value / 100.0,
                    Self::Right => fx.crop_right = value / 100.0,
                    Self::Bottom => fx.crop_bottom = value / 100.0,
                    Self::Blur => fx.blur_sigma = value,
                    Self::FadeIn => fx.fade_in = ticks(value.clamp(0.0, length)),
                    Self::FadeOut => fx.fade_out = ticks(value.clamp(0.0, length)),
                    Self::Volume => fx.volume_db = value,
                    Self::Color(field) => field.update(&mut fx, value),
                    Self::Speed | Self::Transition => unreachable!(),
                }
                fx
            }),
        }
    }
}

fn set_transition(
    timeline: &mut EditTimeline,
    index: usize,
    kind: Option<TransitionKind>,
    duration: f64,
) -> Result<bool, EditError> {
    if index == 0 {
        return Ok(false);
    }
    let length =
        ticks(yuvarla(duration, 2).clamp(ClipTransition::MIN_SECONDS, ClipTransition::MAX_SECONDS));
    let transition = kind
        .map(|kind| ClipTransition::new(kind, length))
        .transpose()?;
    timeline.set_transition(&[index], transition)
}

#[derive(Clone, Copy)]
enum KeyTrack {
    Volume,
    Crop,
    Transform,
    Clear,
}

impl KeyTrack {
    fn label(self) -> &'static str {
        match self {
            Self::Volume => "editor.clip.keys.add-volume",
            Self::Crop => "editor.clip.keys.add-crop",
            Self::Transform => "editor.clip.keys.add-transform",
            Self::Clear => "editor.clip.keys.clear",
        }
    }

    fn apply(
        self,
        timeline: &mut EditTimeline,
        index: usize,
        time: i64,
        ease: Ease,
    ) -> Result<bool, EditError> {
        let start = timeline.clip_start(index)?;
        let length = timeline.clips()[index].timeline_length();
        let offset = time
            .saturating_sub(start)
            .clamp(0, length.saturating_sub(1));
        timeline.set_effects(&[index], |original| {
            let mut fx = original.clone();
            match self {
                Self::Volume => {
                    fx.volume_keys = fx.volume_keys.with(VolumeKey {
                        offset,
                        db: fx.volume_db,
                        ease,
                    })
                }
                Self::Crop if !fx.has_fit() => {
                    fx.crop_keys = fx.crop_keys.with(CropKey {
                        offset,
                        left: fx.crop_left,
                        top: fx.crop_top,
                        right: fx.crop_right,
                        bottom: fx.crop_bottom,
                        ease,
                    })
                }
                Self::Crop => {}
                Self::Transform => {
                    fx.transform_keys = fx.transform_keys.with(TransformKey {
                        offset,
                        scale: fx.scale,
                        offset_x: fx.offset_x,
                        offset_y: fx.offset_y,
                        angle: fx.angle,
                        ease,
                    })
                }
                Self::Clear => {
                    fx.volume_keys = Default::default();
                    fx.crop_keys = Default::default();
                    fx.transform_keys = Default::default();
                }
            }
            fx
        })
    }
}

fn ramp_ends(fast: ClipSpeed, rising: bool) -> (ClipSpeed, ClipSpeed) {
    let rounded = (fast.hundredths() + ramp::DEFAULT_FACTOR / 2) / ramp::DEFAULT_FACTOR;
    let slow = ClipSpeed::from_hundredths(rounded.max(ClipSpeed::MIN.hundredths()))
        .unwrap_or(ClipSpeed::MIN);
    if rising { (slow, fast) } else { (fast, slow) }
}

pub(super) fn parse_number(text: &str) -> Option<f64> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

pub(in crate::app) fn unrendered(timeline: &EditTimeline) -> bool {
    timeline.has_effects()
        || timeline.has_transitions()
        || !timeline.texts().is_empty()
        || !timeline.layers().is_empty()
        || timeline
            .clips()
            .iter()
            .any(|c| c.reversed() || c.speed() != ClipSpeed::NORMAL || c.smooth)
}

fn row() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(tema::SPACE_1))
}

impl VidShrinkApp {
    pub(super) fn edit_clip(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut EditTimeline, usize) -> Result<bool, EditError>,
    ) {
        if self.editor.loading
            || self
                .editor
                .export_handle
                .as_ref()
                .is_some_and(|handle| handle.snapshot().0)
        {
            return;
        }
        let index = self.editor.selected_clip;
        if self.editor.timeline.clips().get(index).is_none() {
            return;
        }
        self.editor.clip_panel.input = None;
        match change(&mut self.editor.timeline, index) {
            Ok(true) => self.after_editor_timeline_change(tr("rust.ui.editor.clip_updated"), cx),
            Ok(false) => cx.notify(),
            Err(error) => {
                self.status_line = tr_fmt("rust.ui.editor.edit_error", &[&error.to_string()]);
                cx.notify();
            }
        }
    }

    pub(super) fn clip_number(
        &self,
        field: Number,
        clip: &EditClip,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = tr(field.label());
        let (value, editing) = match &self.editor.clip_panel.input {
            Some((index, active, value))
                if *active == field && *index == self.editor.selected_clip =>
            {
                (format!("{value}▏"), true)
            }
            _ => (bicim(field.value(clip), "0.##"), false),
        };
        if editing && let Some(focus) = self.editor.clip_panel.focus.as_ref() {
            return div()
                .id("editor-active-field")
                .track_focus(focus)
                .role(Role::TextInput)
                .aria_label(label.clone())
                .border_1()
                .border_color(palette().renk_1.to_hsla())
                .rounded(px(tema::RADIUS))
                .p(px(tema::SPACE_1))
                .on_key_down(cx.listener(|app, event: &KeyDownEvent, _, cx| {
                    cx.stop_propagation();
                    app.clip_number_key(event, cx);
                }))
                .child(format!("{label} · {value}"))
                .into_any_element();
        }
        action_button(
            field.label(),
            format!("{label} · {value}"),
            false,
            cx.listener(move |app, _, win, cx| {
                let Some(clip) = app.editor.timeline.clips().get(app.editor.selected_clip) else {
                    return;
                };
                let focus = app
                    .editor
                    .clip_panel
                    .focus
                    .get_or_insert_with(|| cx.focus_handle());
                win.focus(focus, cx);
                app.editor.clip_panel.input = Some((
                    app.editor.selected_clip,
                    field,
                    bicim(field.value(clip), "0.##"),
                ));
                cx.notify();
            }),
        )
    }

    fn clip_number_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let command = stroke.modifiers.control || stroke.modifiers.platform;
        let clipboard = if stroke.key == "v" && command {
            cx.read_from_clipboard().and_then(|item| item.text())
        } else {
            None
        };
        let Some((index, field, text)) = &mut self.editor.clip_panel.input else {
            return;
        };
        if *index != self.editor.selected_clip {
            self.editor.clip_panel.input = None;
            cx.notify();
            return;
        }
        match stroke.key.as_str() {
            "escape" => self.editor.clip_panel.input = None,
            "enter" => {
                if let Some(value) = parse_number(text) {
                    let field = *field;
                    self.edit_clip(cx, |timeline, index| field.edit(timeline, index, value));
                    return;
                }
                self.status_line = tr("rust.ui.editor.invalid_number");
            }
            "backspace" => {
                text.pop();
            }
            "a" if command => text.clear(),
            _ if !command || clipboard.is_some() => {
                let chars = clipboard
                    .as_deref()
                    .or(stroke.key_char.as_deref())
                    .unwrap_or("");
                for ch in chars
                    .chars()
                    .filter(|ch| ch.is_ascii_digit() || matches!(ch, '-' | '.' | ','))
                    .take(24usize.saturating_sub(text.len()))
                {
                    text.push(ch);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(in crate::app) fn render_clip_panel(
        &self,
        clip: &EditClip,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(row().child(action_button(
                "open-clip-panel",
                tr("editor.clip.panel"),
                self.editor.clip_panel.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.clip_panel.open = !app.editor.clip_panel.open;
                    app.editor.clip_panel.input = None;
                    cx.notify();
                }),
            )));
        if !self.editor.clip_panel.open {
            return panel.into_any_element();
        }
        panel
            .child(
                div()
                    .id("editor-clip-settings")
                    .max_h(px(tema::SPACE_5 * 8.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_2))
                    .p(px(tema::SPACE_2))
                    .rounded(px(tema::RADIUS))
                    .bg(palette().panel.to_hsla())
                    .when(self.editor.selected_clip > 0, |panel| {
                        panel.child(self.render_transitions(clip, cx))
                    })
                    .child(self.render_clip_speed(clip, cx))
                    .child(self.render_clip_effects(clip, cx))
                    .child(self.render_clip_aspect(clip, cx))
                    .child(self.render_clip_keys(clip, cx)),
            )
            .into_any_element()
    }

    fn render_transitions(&self, clip: &EditClip, cx: &mut Context<Self>) -> Div {
        let mut controls = row().child(tr("editor.clip.transition"));
        for kind in [None].into_iter().chain(TransitionKind::ALL.map(Some)) {
            let key = kind.map_or("none", TransitionKind::key);
            controls = controls.child(action_button(
                format!("editor-transition-{key}"),
                tr(&format!("editor.clip.transition.{key}")),
                clip.transition.map(|t| t.kind()) == kind,
                cx.listener(move |app, _, _, cx| {
                    app.edit_clip(cx, |timeline, index| {
                        let duration = Number::Transition.value(&timeline.clips()[index]);
                        set_transition(timeline, index, kind, duration)
                    });
                }),
            ));
        }
        if clip.transition.is_some() {
            controls = controls.child(self.clip_number(Number::Transition, clip, cx));
        }
        controls
    }

    fn render_clip_speed(&self, clip: &EditClip, cx: &mut Context<Self>) -> Div {
        let mut controls = row().child(self.clip_number(Number::Speed, clip, cx));
        for (id, label, active) in [
            ("reverse", "editor.reverse", clip.reversed()),
            ("smooth", "editor.smooth-slow", clip.smooth),
            ("ramp-up", "editor.speed-ramp-up", false),
            ("ramp-down", "editor.speed-ramp-down", false),
        ] {
            controls = controls.child(action_button(
                id,
                tr(label),
                active,
                cx.listener(move |app, _, _, cx| {
                    app.edit_clip(cx, |timeline, index| {
                        let clip = &timeline.clips()[index];
                        match id {
                            "reverse" => timeline.set_speed(index, clip.speed(), !clip.reversed()),
                            "smooth" => timeline.set_smooth(&[index], !clip.smooth),
                            _ => {
                                let (from, to) = ramp_ends(clip.speed(), id == "ramp-up");
                                if from == to {
                                    return Ok(false);
                                }
                                timeline.ramp_speed(index, from, to, ramp::DEFAULT_SLICES)
                            }
                        }
                    });
                }),
            ));
        }
        controls
    }

    fn render_clip_effects(&self, clip: &EditClip, cx: &mut Context<Self>) -> Div {
        let mut effects = row();
        for field in [
            Number::Scale,
            Number::X,
            Number::Y,
            Number::Angle,
            Number::Left,
            Number::Top,
            Number::Right,
            Number::Bottom,
            Number::Blur,
            Number::FadeIn,
            Number::FadeOut,
            Number::Volume,
        ] {
            effects = effects.child(self.clip_number(field, clip, cx));
        }
        for (key, label, active) in [
            ("rotate", "editor.clip.rotate", clip.effects.rotation != 0),
            ("flip-h", "editor.clip.flip-h", clip.effects.flip_h),
            ("flip-v", "editor.clip.flip-v", clip.effects.flip_v),
            ("reset", "editor.clip.reset", false),
        ] {
            effects = effects.child(action_button(
                label,
                tr(label),
                active,
                cx.listener(move |app, _, _, cx| {
                    app.edit_clip(cx, |timeline, index| {
                        timeline.set_effects(&[index], |original| {
                            let mut fx = original.clone();
                            match key {
                                "rotate" => fx.rotation = (fx.rotation + 90) % 360,
                                "flip-h" => fx.flip_h = !fx.flip_h,
                                "flip-v" => fx.flip_v = !fx.flip_v,
                                _ => fx = ClipEffects::default(),
                            }
                            fx
                        })
                    });
                }),
            ));
        }
        effects
    }

    fn render_clip_aspect(&self, clip: &EditClip, cx: &mut Context<Self>) -> Div {
        let mut controls = row();
        let dimensions = self
            .editor
            .source_info
            .as_ref()
            .filter(|_| clip.source == 0)
            .map(|info| (info.width, info.height));
        for (num, den) in [(0, 0), (16, 9), (9, 16), (1, 1), (4, 5), (4, 3)] {
            let ratio = if num == 0 {
                tr("editor.clip.crop.none")
            } else {
                format!("{num}:{den}")
            };
            if let Some((width, height)) = dimensions {
                let label = format!("{} · {ratio}", tr("editor.clip.crop"));
                controls = controls.child(action_button(
                    ("clip-crop-ratio", (num * 100 + den) as u32),
                    label,
                    false,
                    cx.listener(move |app, _, _, cx| {
                        app.edit_clip(cx, |timeline, index| {
                            timeline
                                .set_effects(&[index], |fx| fx.with_aspect(num, den, width, height))
                        })
                    }),
                ));
            }
            if num != 0 {
                let label = format!("{} · {ratio}", tr("editor.clip.fit"));
                controls = controls.child(action_button(
                    ("clip-fit-ratio", (num * 100 + den) as u32),
                    label,
                    (num, den) == (clip.effects.fit_num, clip.effects.fit_den),
                    cx.listener(move |app, _, _, cx| {
                        app.edit_clip(cx, |timeline, index| {
                            timeline
                                .set_effects(&[index], |fx| fx.with_fit(num, den, &fx.pad_color))
                        })
                    }),
                ));
            }
        }
        if clip.effects.has_fit() {
            for (key, color) in [
                ("editor.clip.pad.black", ClipEffects::DEFAULT_PAD_COLOR),
                ("editor.clip.pad.white", "FFFFFF"),
            ] {
                controls = controls.child(action_button(
                    key,
                    tr(key),
                    clip.effects.pad_color == color,
                    cx.listener(move |app, _, _, cx| {
                        app.edit_clip(cx, |timeline, index| {
                            timeline.set_effects(&[index], |fx| {
                                fx.with_fit(fx.fit_num, fx.fit_den, color)
                            })
                        })
                    }),
                ));
            }
        }
        controls
    }

    fn render_clip_keys(&self, clip: &EditClip, cx: &mut Context<Self>) -> Div {
        let counts = [
            clip.effects.volume_keys.len().to_string(),
            clip.effects.crop_keys.len().to_string(),
            clip.effects.transform_keys.len().to_string(),
        ];
        let mut keys = row().child(tr_fmt(
            "editor.clip.keys.count",
            &[&counts[0], &counts[1], &counts[2]],
        ));
        for ease in Ease::ALL {
            let label = format!("editor.clip.keys.ease.{}", ease.key());
            keys = keys.child(action_button(
                label.clone(),
                tr(&label),
                self.editor.clip_panel.ease == ease,
                cx.listener(move |app, _, _, cx| {
                    app.editor.clip_panel.ease = ease;
                    cx.notify();
                }),
            ));
        }
        for track in [
            KeyTrack::Volume,
            KeyTrack::Crop,
            KeyTrack::Transform,
            KeyTrack::Clear,
        ] {
            keys = keys.child(action_button(
                track.label(),
                tr(track.label()),
                false,
                cx.listener(move |app, _, _, cx| {
                    let time = app.editor.playhead_ticks;
                    let ease = app.editor.clip_panel.ease;
                    app.edit_clip(cx, |timeline, index| {
                        track.apply(timeline, index, time, ease)
                    });
                }),
            ));
        }
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vidshrink_core::edit::project::{EditProject, SourceStamp};

    #[test]
    fn editor_clip_commands_are_undoable_and_restored_by_the_project() {
        let mut timeline = EditTimeline::from_source(ticks(10.0)).unwrap();
        timeline.split(ticks(5.0)).unwrap();
        assert!(set_transition(&mut timeline, 1, Some(TransitionKind::Wipe), 0.01).unwrap());
        assert!(Number::Speed.edit(&mut timeline, 1, 2.0).unwrap());
        assert!(Number::X.edit(&mut timeline, 1, 20.0).unwrap());
        assert!(
            KeyTrack::Transform
                .apply(&mut timeline, 1, ticks(6.0), Ease::Out)
                .unwrap()
        );
        assert!(unrendered(&timeline));
        assert!(timeline.undo());
        assert!(timeline.clips()[1].effects.transform_keys.is_empty());
        assert!(timeline.redo());

        let stamp = SourceStamp {
            path: "sample.mp4".into(),
            size: 5,
            modified_utc_ticks: 10,
        };
        let project = EditProject::from_timeline(stamp.clone(), &timeline, Vec::new()).unwrap();
        let project = EditProject::parse(&project.to_json(), |_| None).unwrap();
        let restored = project.to_job(|_| Some(stamp.clone())).unwrap().timeline;
        assert_eq!(restored.clips(), timeline.clips());
        let clip = &restored.clips()[1];
        assert_eq!(clip.effects.offset_x, 0.2);
        assert_eq!(
            clip.transition.unwrap().duration(),
            ticks(ClipTransition::MIN_SECONDS)
        );
        assert_eq!(clip.effects.transform_keys[0].offset, ticks(1.0));
    }

    #[test]
    fn editor_clip_numeric_input_accepts_decimal_comma_and_rejects_nonfinite() {
        assert_eq!(parse_number("-1,5"), Some(-1.5));
        for invalid in ["--1", "", "NaN", "inf"] {
            assert_eq!(parse_number(invalid), None);
        }
    }
}
