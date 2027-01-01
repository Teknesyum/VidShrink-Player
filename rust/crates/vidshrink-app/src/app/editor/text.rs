use crate::app::*;
use crate::i18n::tr;
use gpui::Div;
use vidshrink_core::edit::text::{TextLayer, TextMotion};
use vidshrink_core::edit::{EditError, EditTimeline, seconds, ticks};
use vidshrink_core::sayi::bicim;

#[derive(Default)]
pub(crate) struct TextPanel {
    open: bool,
    selection: usize,
    input: Option<(usize, Field, String)>,
    focus: Option<FocusHandle>,
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Content,
    Font,
    Size,
    Color,
    X,
    Y,
    Start,
    End,
    Outline,
    Shadow,
    FadeIn,
    FadeOut,
    InTime,
    OutTime,
}

impl Field {
    fn key(self) -> &'static str {
        match self {
            Self::Content => "editor.text.content",
            Self::Font => "editor.text.font",
            Self::Size => "editor.text.size",
            Self::Color => "editor.text.color",
            Self::X => "editor.text.x",
            Self::Y => "editor.text.y",
            Self::Start => "rust.ui.editor.start_seconds",
            Self::End => "rust.ui.editor.end_seconds",
            Self::Outline => "editor.text.outline",
            Self::Shadow => "editor.text.shadow",
            Self::FadeIn => "editor.clip.fade-in",
            Self::FadeOut => "editor.clip.fade-out",
            Self::InTime => "rust.ui.editor.text_in_seconds",
            Self::OutTime => "rust.ui.editor.text_out_seconds",
        }
    }

    fn display(self, layer: &TextLayer, offset: i64) -> String {
        match self {
            Self::Content => return layer.text.clone(),
            Self::Font => return layer.font_name.clone(),
            Self::Color => return format!("#{:06X}", layer.color),
            _ => {}
        }
        let (x, y) = layer.keyframe_position_at(offset);
        let value = match self {
            Self::Size => layer.size,
            Self::X => x * 100.0,
            Self::Y => y * 100.0,
            Self::Start => seconds(layer.start),
            Self::End => seconds(layer.end),
            Self::Outline => layer.outline.unwrap_or(0.0),
            Self::Shadow => layer.shadow,
            Self::FadeIn => seconds(layer.fade_in),
            Self::FadeOut => seconds(layer.fade_out),
            Self::InTime => seconds(layer.motion_in_length),
            Self::OutTime => seconds(layer.motion_out_length),
            _ => unreachable!(),
        };
        bicim(value, "0.##")
    }

    fn update(self, layer: &mut TextLayer, offset: i64, value: &str) -> Result<(), EditError> {
        match self {
            Self::Content => layer.text = value.to_owned(),
            Self::Font => layer.font_name = value.trim().to_owned(),
            Self::Color => {
                layer.color = u32::from_str_radix(value.trim().trim_start_matches('#'), 16)
                    .ok()
                    .filter(|&value| value <= 0xFF_FFFF)
                    .ok_or(EditError::Color)?;
            }
            field => {
                let value = super::clip::parse_number(value).ok_or(EditError::TextRange)?;
                let (x, y) = layer.keyframe_position_at(offset);
                match field {
                    Self::Size => {
                        layer.size = value.clamp(TextLayer::MIN_SIZE, TextLayer::MAX_SIZE)
                    }
                    Self::X => {
                        *layer = layer.with_position_at(offset, (value / 100.0).clamp(0.0, 1.0), y)
                    }
                    Self::Y => {
                        *layer = layer.with_position_at(offset, x, (value / 100.0).clamp(0.0, 1.0))
                    }
                    Self::Start => *layer = layer.trimmed_to(ticks(value), layer.end)?,
                    Self::End => *layer = layer.trimmed_to(layer.start, ticks(value))?,
                    Self::Outline => layer.outline = Some(value.clamp(0.0, TextLayer::MAX_OUTLINE)),
                    Self::Shadow => layer.shadow = value.clamp(0.0, TextLayer::MAX_SHADOW),
                    Self::FadeIn => layer.fade_in = ticks(value.max(0.0)).min(layer.length()),
                    Self::FadeOut => layer.fade_out = ticks(value.max(0.0)).min(layer.length()),
                    Self::InTime => {
                        layer.motion_in_length = ticks(value.max(0.0)).min(layer.length())
                    }
                    Self::OutTime => {
                        layer.motion_out_length = ticks(value.max(0.0)).min(layer.length())
                    }
                    _ => unreachable!(),
                }
            }
        }
        layer.validate()
    }
}

fn add_title(timeline: &mut EditTimeline, time: i64, text: &str) -> Result<usize, EditError> {
    let end = timeline.duration();
    let length = end.min(ticks(3.0)).max(1);
    let start = time.clamp(0, (end - length).max(0));
    timeline.add_text(TextLayer::new(text, start, start + length)?)
}

pub(super) fn overlay_row() -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(tema::SPACE_1))
}

impl VidShrinkApp {
    fn edit_text(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut TextLayer, i64) -> Result<(), EditError>,
    ) {
        let selection = self.editor.text_panel.selection;
        let time = self.editor.playhead_ticks;
        self.apply_timeline_edit(cx, |timeline| {
            let Some(mut layer) = timeline.texts().get(selection).cloned() else {
                return Ok(false);
            };
            let offset = time
                .saturating_sub(layer.start)
                .clamp(0, layer.length().saturating_sub(1));
            update(&mut layer, offset)?;
            if layer.end > timeline.duration() {
                return Err(EditError::TextRange);
            }
            timeline.update_text(selection, layer)
        });
    }

    fn text_input_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let command = key.modifiers.control || key.modifiers.platform;
        let input = &mut self.editor.text_panel.input;
        let Some((index, field, text)) = input else {
            return;
        };
        match key.key.as_str() {
            "escape" => *input = None,
            "enter" if *field == Field::Content && key.modifiers.shift => text.push('\n'),
            "enter" => {
                let (index, field, text) = input.take().unwrap();
                if index == self.editor.text_panel.selection {
                    self.edit_text(cx, |layer, offset| field.update(layer, offset, &text));
                }
            }
            "backspace" => {
                text.pop();
            }
            "a" if command => text.clear(),
            "v" if command => {
                if let Some(value) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let room = 8_192usize.saturating_sub(text.len());
                    text.extend(value.chars().take(room));
                }
            }
            _ if !command && *index == self.editor.text_panel.selection => {
                if let Some(value) = key.key_char.as_ref().filter(|_| text.len() < 8_192) {
                    text.push_str(value);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn title_field(&self, layer: &TextLayer, field: Field, cx: &mut Context<Self>) -> AnyElement {
        let selection = self.editor.text_panel.selection;
        let label = tr(field.key());
        if let Some((index, active, value)) = &self.editor.text_panel.input
            && *index == selection
            && *active == field
            && let Some(focus) = self.editor.text_panel.focus.as_ref()
        {
            return div()
                .id("editor-active-text")
                .track_focus(focus)
                .role(Role::TextInput)
                .aria_label(label.clone())
                .border_1()
                .border_color(palette().renk_1.to_hsla())
                .rounded(px(tema::RADIUS))
                .p(px(tema::SPACE_1))
                .on_key_down(cx.listener(|app, event: &KeyDownEvent, _, cx| {
                    cx.stop_propagation();
                    app.text_input_key(event, cx);
                }))
                .child(format!("{label} · {value}▏"))
                .into_any_element();
        }

        let value = layer.start;
        let offset = self
            .editor
            .playhead_ticks
            .saturating_sub(value)
            .clamp(0, layer.length().saturating_sub(1));
        let value = field.display(layer, offset);
        let excerpt: String = value.chars().take(48).collect();
        action_button(
            field.key(),
            format!("{label} · {excerpt}"),
            false,
            cx.listener(move |app, _, win, cx| {
                let focus = app
                    .editor
                    .text_panel
                    .focus
                    .get_or_insert_with(|| cx.focus_handle());
                win.focus(focus, cx);
                app.editor.text_panel.input = Some((selection, field, value.clone()));
                cx.notify();
            }),
        )
    }
}

impl VidShrinkApp {
    pub(in crate::app) fn render_text_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(tema::SPACE_2))
            .child(overlay_row().child(action_button(
                "editor-text-panel",
                tr("editor.text.panel"),
                self.editor.text_panel.open,
                cx.listener(|app, _, _, cx| {
                    app.editor.text_panel.open = !app.editor.text_panel.open;
                    app.editor.text_panel.input = None;
                    cx.notify();
                }),
            )));
        if !self.editor.text_panel.open {
            return panel.into_any_element();
        }
        let mut pick = overlay_row().child(action_button(
            "editor-text-add",
            tr("editor.text.add"),
            true,
            cx.listener(|app, _, _, cx| {
                let new_index = app.editor.timeline.texts().len();
                let time = app.editor.playhead_ticks;
                app.apply_timeline_edit(cx, |timeline| {
                    add_title(timeline, time, &tr("editor.text.content")).map(|_| true)
                });
                if app.editor.timeline.texts().len() > new_index {
                    app.editor.text_panel.selection = new_index;
                }
            }),
        ));
        for (index, layer) in self.editor.timeline.texts().iter().enumerate() {
            let label: String = layer.text.chars().take(28).collect();
            pick = pick.child(action_button(
                ("editor-title", index),
                label,
                index == self.editor.text_panel.selection,
                cx.listener(move |app, _, _, cx| {
                    app.editor.text_panel.selection = index;
                    app.editor.text_panel.input = None;
                    cx.notify();
                }),
            ));
        }
        panel = panel.child(pick);
        let Some(layer) = self
            .editor
            .timeline
            .texts()
            .get(self.editor.text_panel.selection)
        else {
            return panel.into_any_element();
        };
        let mut form = overlay_row();
        for field in [
            Field::Content,
            Field::Font,
            Field::Size,
            Field::Color,
            Field::X,
            Field::Y,
            Field::Start,
            Field::End,
            Field::Outline,
            Field::Shadow,
            Field::FadeIn,
            Field::FadeOut,
            Field::InTime,
            Field::OutTime,
        ] {
            form = form.child(self.title_field(layer, field, cx));
        }
        form = form
            .child(action_button(
                "title-bold",
                tr("editor.text.bold"),
                layer.bold,
                cx.listener(|app, _, _, cx| {
                    app.edit_text(cx, |layer, _| {
                        layer.bold = !layer.bold;
                        Ok(())
                    })
                }),
            ))
            .child(action_button(
                "title-italic",
                tr("editor.text.italic"),
                layer.italic,
                cx.listener(|app, _, _, cx| {
                    app.edit_text(cx, |layer, _| {
                        layer.italic = !layer.italic;
                        Ok(())
                    })
                }),
            ))
            .child(action_button(
                "title-box",
                tr("editor.text.box"),
                layer.boxed,
                cx.listener(|app, _, _, cx| {
                    app.edit_text(cx, |layer, _| {
                        layer.boxed = !layer.boxed;
                        Ok(())
                    })
                }),
            ))
            .child(action_button(
                "title-key",
                tr("editor.text.keyframe"),
                false,
                cx.listener(|app, _, _, cx| {
                    app.edit_text(cx, |layer, at| {
                        *layer = if layer.has_keyframe_near(at, 0) {
                            layer.without_keyframe_near(at, 0)
                        } else {
                            layer.with_keyframe_at(at)
                        };
                        Ok(())
                    })
                }),
            ))
            .child(action_button(
                "title-delete",
                tr("editor.delete"),
                false,
                cx.listener(|app, _, _, cx| {
                    let index = app.editor.text_panel.selection;
                    app.editor.text_panel.input = None;
                    app.apply_timeline_edit(cx, |timeline| {
                        timeline.delete_text(index).map(|()| true)
                    });
                    app.editor.text_panel.selection =
                        index.min(app.editor.timeline.texts().len().saturating_sub(1));
                }),
            ));
        panel
            .child(
                div()
                    .id("editor-text-properties")
                    .max_h(px(tema::SPACE_5 * 7.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(tema::SPACE_2))
                    .child(form)
                    .child(self.title_motion(layer, true, cx))
                    .child(self.title_motion(layer, false, cx)),
            )
            .into_any_element()
    }

    fn title_motion(&self, layer: &TextLayer, enter: bool, cx: &mut Context<Self>) -> Div {
        let group = if enter {
            "editor.text.motion-in"
        } else {
            "editor.text.motion-out"
        };
        let mut controls = overlay_row().child(tr(group));
        let active = if enter {
            layer.motion_in
        } else {
            layer.motion_out
        };
        for (index, motion) in TextMotion::ALL.into_iter().enumerate() {
            if !enter && motion == TextMotion::Typewriter {
                continue;
            }
            let name = tr(&format!("editor.text.motion.{}", motion.key()));
            controls = controls.child(action_button_aria(
                (group, index),
                name.clone(),
                format!("{}: {name}", tr(group)),
                motion == active,
                cx.listener(move |app, _, _, cx| {
                    app.edit_text(cx, |layer, _| {
                        let length = layer.length();
                        let (current, time, opposite) = if enter {
                            (
                                &mut layer.motion_in,
                                &mut layer.motion_in_length,
                                layer.motion_out_length,
                            )
                        } else {
                            (
                                &mut layer.motion_out,
                                &mut layer.motion_out_length,
                                layer.motion_in_length,
                            )
                        };
                        *current = motion;
                        *time = if motion == TextMotion::None {
                            0
                        } else {
                            let duration = if *time > 0 { *time } else { ticks(0.5) };
                            duration.min(length.saturating_sub(opposite))
                        };
                        Ok(())
                    });
                }),
            ));
        }
        controls
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_title_updates_are_undoable() {
        let mut timeline = EditTimeline::from_source(ticks(5.0)).unwrap();
        let index = add_title(&mut timeline, ticks(4.0), "Title").unwrap();
        let mut text = timeline.texts()[index].clone();
        assert_eq!(text.start, ticks(2.0));
        Field::Color.update(&mut text, 0, "#FF12A4").unwrap();
        Field::X.update(&mut text, 0, "23,5").unwrap();
        assert!(timeline.update_text(index, text).unwrap());
        assert!(timeline.undo());
        assert_eq!(timeline.texts()[index].color, TextLayer::DEFAULT_COLOR);
        assert!(timeline.redo());
        assert_eq!(timeline.texts()[index].position_at(0).0, 0.235);
    }
}
