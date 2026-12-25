use crate::{rgb_hex, rgba_hex, tema};
use gpui::{AnyElement, FontWeight, SharedString, Window, WindowControlArea, div, prelude::*, px};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Player,
    Editor,
    Shrink,
    Convert,
    Recorder,
    Settings,
}

impl AppTab {
    pub const ALL: [Self; 6] = [
        Self::Player,
        Self::Editor,
        Self::Shrink,
        Self::Convert,
        Self::Recorder,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Player => "Oynatıcı",
            Self::Editor => "Düzenleyici",
            Self::Shrink => "Küçült",
            Self::Convert => "Dönüştür",
            Self::Recorder => "Kaydedici",
            Self::Settings => "Ayarlar",
        }
    }
}

/// Single-row non-overlapping title bar + tab strip.
/// Layout: [Brand + Version] | [Tabs] | [Drag spacer] | [Window controls]
/// Uses GPUI's native WindowControlArea::Drag to avoid delayed BeginMoveDrag bugs.
pub fn render_title_bar<V: 'static>(
    active_tab: AppTab,
    version: &str,
    on_select_tab: impl Fn(&mut V, AppTab, &mut Window, &mut Context<V>) + Clone + 'static,
    cx: &mut Context<V>,
) -> AnyElement {
    let mut tabs_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(tema::SPACE_1));

    for tab in AppTab::ALL {
        let is_active = tab == active_tab;
        let handler = on_select_tab.clone();
        let btn = div()
            .id(SharedString::from(format!("tab-{}", tab.label())))
            .cursor_pointer()
            .px(px(tema::SPACE_3))
            .py(px(tema::SPACE_1 + 2.0))
            .rounded(px(tema::RADIUS))
            .text_size(px(tema::FONT_SIZE_1))
            .font_weight(if is_active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if is_active {
                rgb_hex(tema::RENK_1)
            } else {
                rgb_hex(tema::TEXT_BODY)
            })
            .bg(if is_active {
                rgba_hex((tema::RENK_1 << 8) | 0x22)
            } else {
                rgba_hex(0x00000000)
            })
            .border_b_2()
            .border_color(if is_active {
                rgb_hex(tema::RENK_1)
            } else {
                rgba_hex(0x00000000)
            })
            .hover(|s| s.bg(rgba_hex((tema::RENK_1 << 8) | 0x18)))
            .on_click(cx.listener(move |this, _ev, window, cx| {
                handler(this, tab, window, cx);
            }))
            .child(tab.label());
        tabs_row = tabs_row.child(btn);
    }

    let brand = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(tema::SPACE_2))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .text_size(px(tema::FONT_SIZE_2))
                .font_weight(FontWeight::BOLD)
                .child(div().text_color(rgb_hex(tema::TEXT_BODY)).child("Vid"))
                .child(div().text_color(rgb_hex(tema::RENK_2_TEXT)).child("Shrink"))
                .child(div().text_color(rgb_hex(tema::TEXT_BODY)).child(" Player")),
        )
        .child(
            div()
                .text_size(px(tema::FONT_SIZE_1 - 2.0))
                .text_color(rgb_hex(tema::TEXT_MUTED))
                .child(SharedString::from(version.to_string())),
        );

    let drag_spacer = div()
        .flex_1()
        .h_full()
        .window_control_area(WindowControlArea::Drag);

    let controls = div()
        .flex()
        .flex_row()
        .items_center()
        .h_full()
        .child(
            div()
                .id("win-min")
                .window_control_area(WindowControlArea::Min)
                .cursor_pointer()
                .w(px(40.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb_hex(tema::TEXT_BODY))
                .hover(|s| s.bg(rgba_hex(0xFFFFFF18)))
                .child("—"),
        )
        .child(
            div()
                .id("win-max")
                .window_control_area(WindowControlArea::Max)
                .cursor_pointer()
                .w(px(40.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb_hex(tema::TEXT_BODY))
                .hover(|s| s.bg(rgba_hex(0xFFFFFF18)))
                .child("□"),
        )
        .child(
            div()
                .id("win-close")
                .window_control_area(WindowControlArea::Close)
                .cursor_pointer()
                .w(px(42.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb_hex(tema::TEXT_BODY))
                .hover(|s| s.bg(rgb_hex(tema::DANGER)))
                .child("×"),
        );

    div()
        .w_full()
        .h(px(tema::TITLEBAR_H_MAX))
        .bg(rgba_hex(tema::GLASS))
        .border_b_1()
        .border_color(rgba_hex(tema::BORDER_DEFAULT))
        .pl(px(tema::SPACE_3))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(tema::SPACE_4))
        .child(brand)
        .child(tabs_row)
        .child(drag_spacer)
        .child(controls)
        .into_any_element()
}
