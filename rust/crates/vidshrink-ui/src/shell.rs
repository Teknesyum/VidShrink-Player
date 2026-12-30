use crate::yay::{Yay, YayAyarlari};
use crate::{palette, system_reduced_motion, tema};
use gpui::{
    AnyElement, FontWeight, MouseMoveEvent, Role, SharedString, Window, WindowControlArea, div,
    prelude::*, px,
};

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

#[derive(Debug, Clone, Copy)]
pub struct ChromeAutoHideInput {
    pub active_tab: AppTab,
    pub media_loaded: bool,
    pub is_playing: bool,
    pub pointer_in_top_zone: bool,
    pub pointer_on_bar: bool,
    pub focus_in_bar: bool,
    pub menu_open: bool,
    pub dragging: bool,
}

impl ChromeAutoHideInput {
    pub fn should_hide(self) -> bool {
        self.active_tab == AppTab::Player
            && self.media_loaded
            && self.is_playing
            && !self.pointer_in_top_zone
            && !self.pointer_on_bar
            && !self.focus_in_bar
            && !self.menu_open
            && !self.dragging
    }
}

#[derive(Debug, Clone)]
pub struct ChromeAutoHide {
    target_visible: bool,
    spring: Yay,
}

impl Default for ChromeAutoHide {
    fn default() -> Self {
        Self::new()
    }
}

impl ChromeAutoHide {
    pub fn new() -> Self {
        let reduced = system_reduced_motion();
        Self {
            target_visible: true,
            spring: Yay::new(YayAyarlari::HAREKET, 1.0).with_reduced_motion(reduced),
        }
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.spring.set_indirgenmis_hareket(reduced);
    }

    pub fn update_target(&mut self, input: ChromeAutoHideInput) {
        let visible = !input.should_hide();
        if visible != self.target_visible {
            self.target_visible = visible;
            self.spring.hedef_ver(if visible { 1.0 } else { 0.0 });
        }
    }

    pub fn force_visible(&mut self, visible: bool) {
        self.target_visible = visible;
        self.spring.hedef_ver(if visible { 1.0 } else { 0.0 });
    }

    pub fn tick(&mut self, dt_secs: f64) -> f32 {
        self.spring.ilerle(dt_secs);
        self.visibility()
    }

    pub fn visibility(&self) -> f32 {
        (self.spring.deger() as f32).clamp(0.0, 1.0)
    }

    pub fn offset_y(&self) -> f32 {
        -(1.0 - self.visibility()) * tema::TITLEBAR_H_MAX
    }

    pub fn is_target_visible(&self) -> bool {
        self.target_visible
    }

    pub fn is_interactive(&self) -> bool {
        self.target_visible && self.visibility() > 0.05
    }

    pub fn is_fully_hidden(&self) -> bool {
        !self.target_visible && self.visibility() <= 0.001 && self.spring.oturdu_mu()
    }

    pub fn is_animating(&self) -> bool {
        !self.spring.oturdu_mu()
    }
}

fn sp(v: f32) -> gpui::Rems {
    gpui::Rems(v / 16.0)
}

pub struct TitleBarProps<'a> {
    pub active_tab: AppTab,
    pub version: &'a str,
    pub tab_labels: [&'a str; 6],
    pub window_labels: [&'a str; 3],
    pub rtl: bool,
    pub update_badge: Option<&'a str>,
    pub media_name: Option<&'a str>,
    pub is_maximized: bool,
    pub offset_y: f32,
    pub visibility: f32,
    pub interactive: bool,
    pub floating: bool,
}

pub fn render_title_bar<V: 'static>(
    props: TitleBarProps<'_>,
    on_select_tab: impl Fn(&mut V, AppTab, &mut Window, &mut Context<V>) + Clone + 'static,
    on_pointer_hover: impl Fn(&mut V, bool, &mut Window, &mut Context<V>) + Clone + 'static,
    on_click_version: impl Fn(&mut V, &mut Window, &mut Context<V>) + Clone + 'static,
    cx: &mut Context<V>,
) -> AnyElement {
    let pal = palette();
    let mut tabs_row = div()
        .flex()
        .when(props.rtl, |el| el.flex_row_reverse())
        .when(!props.rtl, |el| el.flex_row())
        .items_center()
        .flex_shrink_0()
        .gap(px(tema::SPACE_1));

    for (idx, tab) in AppTab::ALL.into_iter().enumerate() {
        let is_active = tab == props.active_tab;
        let label = props.tab_labels[idx];
        let handler = on_select_tab.clone();
        let mut btn = div()
            .id(SharedString::from(format!("tab-{}", tab.label())))
            .role(Role::Tab)
            .aria_label(SharedString::from(label.to_string()))
            .aria_selected(is_active)
            .px(px(tema::SPACE_2 + tema::SPACE_1 * 0.5))
            .py(px(tema::SPACE_1))
            .rounded(px(tema::RADIUS))
            .text_size(sp(tema::FONT_SIZE_1 - 1.0))
            .font_weight(if is_active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if is_active {
                pal.renk_1.to_hsla()
            } else {
                pal.text_body.to_hsla()
            })
            .bg(if is_active {
                pal.renk_1.with_alpha(0x22).to_hsla()
            } else {
                pal.transparent.to_hsla()
            })
            .border_b_2()
            .border_color(if is_active {
                pal.renk_1.to_hsla()
            } else {
                pal.transparent.to_hsla()
            })
            .child(SharedString::from(label.to_string()));

        if props.interactive {
            btn = btn
                .cursor_pointer()
                .hover(move |s| s.bg(pal.renk_1.with_alpha(0x18).to_hsla()))
                .on_click(cx.listener(move |this, _ev, window, cx| {
                    handler(this, tab, window, cx);
                }));
        }
        tabs_row = tabs_row.child(btn);
    }

    let brand_icon = div()
        .w(px(tema::FONT_SIZE_2))
        .h(px(tema::FONT_SIZE_2))
        .rounded(px(tema::SPACE_1))
        .bg(pal.renk_1.to_hsla())
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(
            div()
                .w(px(tema::SPACE_1 + 2.0))
                .h(px(tema::SPACE_1 + 2.0))
                .rounded(px(1.0))
                .bg(pal.on_renk_1.to_hsla()),
        );

    let mut version_btn = div()
        .id("btn-titlebar-version")
        .role(Role::Button)
        .aria_label(SharedString::from(props.version.to_string()))
        .px(px(tema::SPACE_1))
        .py(px(2.0))
        .rounded(px(4.0))
        .text_size(sp(tema::FONT_SIZE_1 - 3.0))
        .text_color(if props.update_badge.is_some() {
            pal.renk_1.to_hsla()
        } else {
            pal.text_muted.to_hsla()
        })
        .child(SharedString::from(match props.update_badge {
            Some(badge) => format!("{} · {badge}", props.version),
            None => props.version.to_string(),
        }));
    if props.interactive {
        let ver_click = on_click_version.clone();
        version_btn = version_btn
            .cursor_pointer()
            .hover(move |s| s.text_color(pal.renk_1.to_hsla()))
            .on_click(cx.listener(move |this, _ev, window, cx| {
                ver_click(this, window, cx);
            }));
    }

    let brand = div()
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap(px(tema::SPACE_2))
        .child(brand_icon)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .text_size(sp(tema::FONT_SIZE_1 + 1.0))
                .font_weight(FontWeight::BOLD)
                .child(div().text_color(pal.text_body.to_hsla()).child("Vid"))
                .child(div().text_color(pal.renk_2_text.to_hsla()).child("Shrink")),
        )
        .child(version_btn);

    let media_label = props.media_name.filter(|s| !s.is_empty()).map(|name| {
        div()
            .min_w(px(0.0))
            .max_w(px(tema::SIDEBAR_WIDTH))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(sp(tema::FONT_SIZE_1 - 2.0))
            .text_color(pal.text_muted.to_hsla())
            .child(SharedString::from(name.to_string()))
    });

    let mut drag_spacer = div().flex_1().h_full().min_w(px(tema::TARGET_MIN * 2.0));
    if props.interactive {
        drag_spacer = drag_spacer.window_control_area(WindowControlArea::Drag);
    }

    let control_w = tema::TARGET_MIN + tema::SPACE_4;
    let mut min_btn = div()
        .id("win-min")
        .role(Role::Button)
        .aria_label(SharedString::from(props.window_labels[0].to_string()))
        .w(px(control_w))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(tema::SPACE_3 - 2.0))
                .h(px(1.5))
                .bg(pal.text_body.to_hsla()),
        );
    let mut max_btn = div()
        .id("win-max")
        .role(Role::Button)
        .aria_label(SharedString::from(props.window_labels[1].to_string()))
        .w(px(control_w))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(if props.is_maximized {
            div()
                .relative()
                .w(px(tema::SPACE_3 - 2.0))
                .h(px(tema::SPACE_3 - 2.0))
                .child(
                    div()
                        .absolute()
                        .top(px(0.0))
                        .right(px(0.0))
                        .w(px(tema::SPACE_2))
                        .h(px(tema::SPACE_2))
                        .border_1()
                        .border_color(pal.text_body.to_hsla()),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(0.0))
                        .left(px(0.0))
                        .w(px(tema::SPACE_2))
                        .h(px(tema::SPACE_2))
                        .bg(pal.app_bg.to_hsla())
                        .border_1()
                        .border_color(pal.text_body.to_hsla()),
                )
                .into_any_element()
        } else {
            div()
                .w(px(tema::SPACE_3 - 2.0))
                .h(px(tema::SPACE_3 - 2.0))
                .border_1()
                .border_color(pal.text_body.to_hsla())
                .into_any_element()
        });
    let mut close_btn = div()
        .id("win-close")
        .role(Role::Button)
        .aria_label(SharedString::from(props.window_labels[2].to_string()))
        .w(px(control_w + tema::SPACE_1 * 0.5))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(sp(tema::FONT_SIZE_2))
        .text_color(pal.text_body.to_hsla())
        .child("×");

    if props.interactive {
        min_btn = min_btn
            .window_control_area(WindowControlArea::Min)
            .cursor_pointer()
            .hover(move |s| s.bg(pal.hover_overlay.to_hsla()));
        max_btn = max_btn
            .window_control_area(WindowControlArea::Max)
            .cursor_pointer()
            .hover(move |s| s.bg(pal.hover_overlay.to_hsla()));
        close_btn = close_btn
            .window_control_area(WindowControlArea::Close)
            .cursor_pointer()
            .hover(move |s| s.bg(pal.danger.to_hsla()));
    }

    let controls = div()
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h_full()
        .child(min_btn)
        .child(max_btn)
        .child(close_btn);

    let mut bar = div()
        .w_full()
        .h(px(tema::TITLEBAR_H_MAX))
        .bg(pal.glass.to_hsla())
        .border_b_1()
        .border_color(pal.border_default.to_hsla())
        .pl(px(tema::SPACE_3))
        .opacity(props.visibility)
        .flex()
        .when(props.rtl, |el| el.flex_row_reverse())
        .when(!props.rtl, |el| el.flex_row())
        .items_center()
        .gap(px(tema::SPACE_3))
        .child(brand)
        .child(tabs_row);

    if let Some(label) = media_label {
        bar = bar.child(label);
    }

    bar = bar.child(drag_spacer).child(controls);

    if props.interactive {
        bar = bar.on_mouse_move(cx.listener(move |this, _ev: &MouseMoveEvent, window, cx| {
            on_pointer_hover(this, true, window, cx);
        }));
    }

    if props.floating {
        bar = bar
            .absolute()
            .left(px(0.0))
            .right(px(0.0))
            .top(px(props.offset_y));
    }

    bar.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_hides_only_while_playing_in_player_tab() {
        let playing = ChromeAutoHideInput {
            active_tab: AppTab::Player,
            media_loaded: true,
            is_playing: true,
            pointer_in_top_zone: false,
            pointer_on_bar: false,
            focus_in_bar: false,
            menu_open: false,
            dragging: false,
        };
        assert!(playing.should_hide());
        assert!(
            !(ChromeAutoHideInput {
                active_tab: AppTab::Editor,
                ..playing
            })
            .should_hide()
        );
        assert!(
            !(ChromeAutoHideInput {
                is_playing: false,
                ..playing
            })
            .should_hide()
        );
        assert!(
            !(ChromeAutoHideInput {
                pointer_in_top_zone: true,
                ..playing
            })
            .should_hide()
        );
        assert!(
            !(ChromeAutoHideInput {
                menu_open: true,
                ..playing
            })
            .should_hide()
        );
    }

    #[test]
    fn chrome_disables_interaction_when_hiding_starts() {
        let mut chrome = ChromeAutoHide::new();
        chrome.set_reduced_motion(false);
        assert!(chrome.is_interactive());
        chrome.force_visible(false);
        assert!(!chrome.is_interactive());
        assert!(chrome.offset_y() <= 0.0);
        for _ in 0..100 {
            chrome.tick(0.016);
        }
        assert!(chrome.is_fully_hidden());
        assert!((chrome.offset_y() + tema::TITLEBAR_H_MAX).abs() < 0.1);
    }
}
