use std::path::Path;

use gpui::{AnyElement, Context, FontWeight, Role, SharedString, div, prelude::*, px};
use vidshrink_ui::shell::AppTab;
use vidshrink_ui::{palette, tema};
use vidshrink_userdata::keymap::{Binding, FILE_NAME, Input, Keymap, Map, defaults};

use crate::app::{VidShrinkApp, action_button};

const MOD_ALT: i32 = 1;
const MOD_CONTROL: i32 = 2;
const MOD_SHIFT: i32 = 4;

fn sp(v: f32) -> gpui::Rems {
    gpui::Rems(v / 16.0)
}

#[derive(Debug, Clone)]
pub struct ShortcutsUiState {
    pub active_map: Map,
    pub capturing: Option<(Map, String)>,
    pub notice: Option<String>,
}

impl Default for ShortcutsUiState {
    fn default() -> Self {
        Self {
            active_map: Map::Player,
            capturing: None,
            notice: None,
        }
    }
}

pub fn gpui_key_to_canon(key: &str) -> Option<&'static str> {
    let lower = key.to_ascii_lowercase();
    match lower.as_str() {
        "a" => Some("A"),
        "b" => Some("B"),
        "c" => Some("C"),
        "d" => Some("D"),
        "e" => Some("E"),
        "f" => Some("F"),
        "g" => Some("G"),
        "h" => Some("H"),
        "i" => Some("I"),
        "j" => Some("J"),
        "k" => Some("K"),
        "l" => Some("L"),
        "m" => Some("M"),
        "n" => Some("N"),
        "o" => Some("O"),
        "p" => Some("P"),
        "q" => Some("Q"),
        "r" => Some("R"),
        "s" => Some("S"),
        "t" => Some("T"),
        "u" => Some("U"),
        "v" => Some("V"),
        "w" => Some("W"),
        "x" => Some("X"),
        "y" => Some("Y"),
        "z" => Some("Z"),
        "0" => Some("D0"),
        "1" => Some("D1"),
        "2" => Some("D2"),
        "3" => Some("D3"),
        "4" => Some("D4"),
        "5" => Some("D5"),
        "6" => Some("D6"),
        "7" => Some("D7"),
        "8" => Some("D8"),
        "9" => Some("D9"),
        "f1" => Some("F1"),
        "f2" => Some("F2"),
        "f3" => Some("F3"),
        "f4" => Some("F4"),
        "f5" => Some("F5"),
        "f6" => Some("F6"),
        "f7" => Some("F7"),
        "f8" => Some("F8"),
        "f9" => Some("F9"),
        "f10" => Some("F10"),
        "f11" => Some("F11"),
        "f12" => Some("F12"),
        "space" => Some("Space"),
        "enter" | "return" => Some("Return"),
        "escape" => Some("Escape"),
        "backspace" => Some("Back"),
        "tab" => Some("Tab"),
        "delete" => Some("Delete"),
        "insert" => Some("Insert"),
        "home" => Some("Home"),
        "end" => Some("End"),
        "pageup" => Some("PageUp"),
        "pagedown" => Some("PageDown"),
        "left" => Some("Left"),
        "right" => Some("Right"),
        "up" => Some("Up"),
        "down" => Some("Down"),
        "." | ">" => Some("OemPeriod"),
        "," | "<" => Some("OemComma"),
        "[" | "{" => Some("Oem4"),
        "]" | "}" => Some("OemCloseBrackets"),
        "/" | "?" => Some("OemQuestion"),
        "'" | "\"" => Some("OemQuotes"),
        "=" | "+" => Some("OemPlus"),
        "-" | "_" => Some("OemMinus"),
        "\\" | "|" => Some("OemPipe"),
        ";" | ":" => Some("OemSemicolon"),
        "`" | "~" => Some("OemTilde"),
        "mediaplaypause" => Some("MediaPlayPause"),
        "mediastop" => Some("MediaStop"),
        "medianexttrack" => Some("MediaNextTrack"),
        "mediaprevioustrack" => Some("MediaPreviousTrack"),
        _ => None,
    }
}

pub fn gpui_keystroke_to_input(keystroke: &gpui::Keystroke) -> Option<Input> {
    let canon = gpui_key_to_canon(keystroke.key.as_str())?;
    let mut mods = 0i32;
    if keystroke.modifiers.alt {
        mods |= MOD_ALT;
    }
    if keystroke.modifiers.control || keystroke.modifiers.platform {
        mods |= MOD_CONTROL;
    }
    if keystroke.modifiers.shift {
        mods |= MOD_SHIFT;
    }
    Input::parse(&format!("Key/{canon}/{mods}"))
}

pub fn lookup_binding(keymap: &Keymap, map: Map, input: &Input) -> Option<&'static Binding> {
    keymap.slots(map).find_map(|(binding, current)| {
        current
            .as_ref()
            .is_some_and(|c| c.conflicts_with(input))
            .then_some(binding)
    })
}

pub enum KeyTarget {
    Command(&'static Binding),
    Released,
    Free,
}

pub fn resolve_key(keymap: &Keymap, maps: &[Map], input: &Input) -> KeyTarget {
    if let Some(binding) = maps
        .iter()
        .find_map(|map| lookup_binding(keymap, *map, input))
    {
        return KeyTarget::Command(binding);
    }
    let default = maps
        .iter()
        .flat_map(|map| defaults(*map))
        .any(|binding| Input::parse(&binding.id).is_some_and(|key| key.conflicts_with(input)));
    if default {
        KeyTarget::Released
    } else {
        KeyTarget::Free
    }
}

pub fn is_ready(binding: &Binding) -> bool {
    let command = binding.command.as_str();
    match binding.map {
        Map::Shell => !matches!(command, "NextRegion" | "PreviousRegion"),
        Map::Player => !matches!(
            command,
            "SpeedAb"
                | "ToggleFill"
                | "Mirror"
                | "ToggleTopmost"
                | "CopyFrame"
                | "ToggleShuffle"
                | "RepeatCycle"
                | "SubtitleStep"
                | "SubtitleCopy"
                | "ClipExport"
                | "GifExport"
                | "MiniMode"
                | "ContextMenu"
                | "CompactOrFullscreen"
                | "Zoom"
        ),
        Map::Editor => matches!(
            command,
            "PlayPause" | "ShuttleStop" | "Split" | "DeleteSelected" | "Undo" | "Redo" | "Export"
        ),
    }
}

pub fn binding_label(binding: &Binding) -> String {
    let tab = |key: &str| crate::i18n::tr_fmt("shortcuts.shell.tab", &[&crate::i18n::tr(key)]);
    match binding.command.as_str() {
        "TabPlayer" => tab("main.tab.player"),
        "TabEditor" => tab("main.tab.editor"),
        "TabShrink" => tab("main.tab.shrink"),
        "TabConvert" => tab("main.tab.convert"),
        "TabRecorder" => tab("main.tab.recorder"),
        "TabSettings" => tab("main.tab.settings"),
        "OpenFile" => crate::i18n::tr("shortcuts.shell.open"),
        "NextRegion" => crate::i18n::tr("shortcuts.shell.region-next"),
        "PreviousRegion" => crate::i18n::tr("shortcuts.shell.region-prev"),
        "Help" => crate::i18n::tr("rust.ui.app.sc_help_v"),
        command => {
            let Some(key) = binding.label_key.as_deref() else {
                return command.to_owned();
            };
            match command {
                "Seek" | "Volume" | "SubtitleDelay" | "AudioDelay" => {
                    let amount = binding.amount.unwrap_or(0.0);
                    let sign = if amount < 0.0 { "−" } else { "+" };
                    crate::i18n::tr_fmt(key, &[&format!("{sign}{}", amount.abs())])
                }
                _ => crate::i18n::tr(key),
            }
        }
    }
}

pub fn help_rows(keymap: &Keymap, tab: AppTab) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();
    let maps: &[Map] = match tab {
        AppTab::Player => &[Map::Player, Map::Shell],
        AppTab::Editor => &[Map::Editor, Map::Shell],
        _ => &[Map::Shell],
    };
    for (binding, current) in maps.iter().flat_map(|map| keymap.slots(*map)) {
        let Some(input) = current.filter(|input| input.canonical().starts_with("Key/")) else {
            continue;
        };
        if !is_ready(binding) {
            continue;
        }
        let (label, keys) = (binding_label(binding), format_input_display(&input));
        match rows.iter_mut().find(|(_, known)| *known == label) {
            Some((known, _)) => {
                known.push_str(" / ");
                known.push_str(&keys);
            }
            None => rows.push((keys, label)),
        }
    }
    let fixed: &[&str] = match tab {
        AppTab::Player => &[
            "dbl", "hold", "wheel", "zoom", "seek", "bm", "arl", "gpi", "scale",
        ],
        AppTab::Shrink => &["ab", "scale"],
        _ => &["scale"],
    };
    rows.extend(fixed.iter().map(|name| {
        (
            crate::i18n::tr(&format!("rust.ui.app.sc_{name}_k")),
            crate::i18n::tr(&format!("rust.ui.app.sc_{name}_v")),
        )
    }));
    rows
}

pub fn format_input_display(input: &Input) -> String {
    let canon = input.canonical();
    let mut parts = canon.splitn(4, '/');
    let kind = parts.next().unwrap_or_default();
    if kind != "Key" {
        return canon;
    }
    let key = parts.next().unwrap_or_default();
    let mods: i32 = parts.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    let symbol = parts.next();

    let mut out = String::new();
    if (mods & MOD_CONTROL) != 0 {
        out.push_str("Ctrl+");
    }
    if (mods & MOD_ALT) != 0 {
        out.push_str("Alt+");
    }
    if (mods & MOD_SHIFT) != 0 {
        out.push_str("Shift+");
    }
    let key_text = symbol.unwrap_or(match key {
        "D0" => "0",
        "D1" => "1",
        "D2" => "2",
        "D3" => "3",
        "D4" => "4",
        "D5" => "5",
        "D6" => "6",
        "D7" => "7",
        "D8" => "8",
        "D9" => "9",
        "Back" => "Backspace",
        "Return" => "Enter",
        "OemPeriod" => ".",
        "OemComma" => ",",
        "Oem4" => "[",
        "OemCloseBrackets" => "]",
        "OemQuestion" => "/",
        "OemQuotes" => "'",
        "OemPlus" => "=",
        "OemMinus" => "-",
        "OemPipe" => "\\",
        other => other,
    });
    out.push_str(key_text);
    out
}

pub fn load_keymap_or_default(folder: &Path) -> Keymap {
    Keymap::load(folder).unwrap_or_else(|_| {
        let file = folder.join(FILE_NAME);
        let _ = std::fs::copy(&file, file.with_extension("json.bak"));
        Keymap::default()
    })
}

pub fn assign_with_notice(
    keymap: &mut Keymap,
    map: Map,
    id: &str,
    input: Input,
) -> Result<Option<String>, String> {
    let target_label = vidshrink_userdata::keymap::defaults(map)
        .find(|b| b.id == id)
        .map(binding_label)
        .unwrap_or_else(|| id.to_string());
    let key_display = format_input_display(&input);
    let conflicts = keymap.assign(map, id, input).map_err(|e| e.to_string())?;
    if conflicts.is_empty() {
        Ok(None)
    } else {
        let displaced: Vec<String> = conflicts.iter().map(|b| binding_label(b)).collect();
        Ok(Some(crate::i18n::tr_fmt(
            "shortcuts.moved",
            &[&key_display, &target_label, &displaced.join(", ")],
        )))
    }
}

pub fn render_shortcuts_section(app: &VidShrinkApp, cx: &mut Context<VidShrinkApp>) -> AnyElement {
    let pal = palette();
    let active_map = app.shortcuts_ui.active_map;
    let map_tabs = [
        (
            Map::Player,
            app.strings.t("main.tab.player"),
            "sc-map-player",
        ),
        (
            Map::Shell,
            crate::i18n::tr("rust.ui.shortcuts.map_shell"),
            "sc-map-shell",
        ),
        (
            Map::Editor,
            app.strings.t("main.tab.editor"),
            "sc-map-editor",
        ),
    ];

    let mut header_row = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(tema::SPACE_2))
        .child(
            div()
                .text_size(sp(tema::FONT_SIZE_2))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal.text_body.to_hsla())
                .child(crate::i18n::tr("rust.ui.shortcuts.title")),
        );

    let mut tabs_bar = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(tema::SPACE_1));
    for (m, label, id) in map_tabs {
        tabs_bar = tabs_bar.child(action_button(
            id,
            label,
            active_map == m,
            cx.listener(move |this, _, _, cx| {
                this.shortcuts_ui.active_map = m;
                this.shortcuts_ui.capturing = None;
                cx.notify();
            }),
        ));
    }
    tabs_bar = tabs_bar.child(action_button(
        "sc-reset-map",
        app.strings.t("shortcuts.reset"),
        false,
        cx.listener(move |this, _, _, cx| {
            this.reset_shortcuts_map(active_map, cx);
        }),
    ));
    header_row = header_row.child(tabs_bar);

    let mut list_box = div()
        .id("sc-list-box")
        .flex()
        .flex_col()
        .gap(px(tema::SPACE_1))
        .max_h(px(320.0))
        .overflow_y_scroll();

    for (idx, (binding, current)) in app
        .keymap
        .slots(active_map)
        .filter(|(b, _)| b.rebindable() && b.id.starts_with("Key/") && is_ready(b))
        .enumerate()
    {
        let label = binding_label(binding);
        let is_capturing = app
            .shortcuts_ui
            .capturing
            .as_ref()
            .is_some_and(|(m, cid)| *m == active_map && cid == &binding.id);
        let key_text = if is_capturing {
            app.strings.t("shortcuts.listening")
        } else if let Some(ref inp) = current {
            format_input_display(inp)
        } else {
            app.strings.t("shortcuts.unassigned")
        };
        let id_assign = binding.id.clone();
        let id_unbind = binding.id.clone();
        let assign_aria = format!("{label}: {key_text}");
        let unbind_label = crate::i18n::tr("rust.ui.shortcuts.unbind");
        let unbind_aria = format!("{unbind_label}: {label}");

        list_box = list_box.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(tema::SPACE_2))
                .px(px(tema::SPACE_2))
                .py(px(tema::SPACE_1))
                .rounded(px(tema::RADIUS))
                .bg(pal.surface.to_hsla())
                .child(
                    div()
                        .flex_1()
                        .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                        .text_color(pal.text_body.to_hsla())
                        .child(SharedString::from(label)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(tema::SPACE_1))
                        .child(
                            div()
                                .id(("sc-key-btn", idx))
                                .role(Role::Button)
                                .aria_label(assign_aria)
                                .px(px(tema::SPACE_2))
                                .py(px(2.0))
                                .rounded(px(tema::RADIUS))
                                .bg(if is_capturing {
                                    pal.renk_1.to_hsla()
                                } else {
                                    pal.panel.to_hsla()
                                })
                                .border_1()
                                .border_color(if is_capturing {
                                    pal.renk_1.to_hsla()
                                } else {
                                    pal.border_default.to_hsla()
                                })
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(if is_capturing {
                                    pal.surface.to_hsla()
                                } else {
                                    pal.text_body.to_hsla()
                                })
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.shortcuts_ui.capturing =
                                        Some((active_map, id_assign.clone()));
                                    window.focus(&this.focus_handle, cx);
                                    cx.notify();
                                }))
                                .child(SharedString::from(key_text)),
                        )
                        .child(
                            div()
                                .id(("sc-unbind-btn", idx))
                                .role(Role::Button)
                                .aria_label(unbind_aria)
                                .px(px(tema::SPACE_2))
                                .py(px(2.0))
                                .rounded(px(tema::RADIUS))
                                .bg(pal.panel.to_hsla())
                                .border_1()
                                .border_color(pal.border_default.to_hsla())
                                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                                .text_color(pal.text_muted.to_hsla())
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.unbind_shortcut(active_map, &id_unbind, cx);
                                }))
                                .child(SharedString::from(unbind_label)),
                        ),
                ),
        );
    }

    let mut card = div()
        .p(px(tema::SPACE_3))
        .rounded(px(tema::RADIUS))
        .bg(pal.panel.to_hsla())
        .border_1()
        .border_color(pal.border_default.to_hsla())
        .flex()
        .flex_col()
        .gap(px(tema::SPACE_2))
        .child(header_row)
        .child(
            div()
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .text_color(pal.text_muted.to_hsla())
                .child(SharedString::from(app.strings.t("shortcuts.change-tip"))),
        )
        .child(list_box);

    if let Some(ref notice) = app.shortcuts_ui.notice {
        card = card.child(
            div()
                .text_size(sp(tema::FONT_SIZE_1 - 2.0))
                .text_color(pal.renk_1.to_hsla())
                .child(SharedString::from(notice.clone())),
        );
    }

    card.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ks(key: &str, control: bool, alt: bool, shift: bool) -> gpui::Keystroke {
        gpui::Keystroke {
            modifiers: gpui::Modifiers {
                control,
                alt,
                shift,
                platform: false,
                function: false,
            },
            key: key.to_string(),
            key_char: None,
        }
    }

    #[test]
    fn gpui_keystroke_maps_to_keymap_inputs_and_resolves_commands() {
        let km = Keymap::default();

        let space = gpui_keystroke_to_input(&ks("space", false, false, false)).expect("space");
        assert_eq!(
            lookup_binding(&km, Map::Player, &space).map(|b| b.command.as_str()),
            Some("TogglePlay")
        );

        let ctrl_1 = gpui_keystroke_to_input(&ks("1", true, false, false)).expect("ctrl+1");
        assert_eq!(
            lookup_binding(&km, Map::Shell, &ctrl_1).map(|b| b.command.as_str()),
            Some("TabPlayer")
        );

        let ctrl_k = gpui_keystroke_to_input(&ks("k", true, false, false)).expect("ctrl+k");
        assert_eq!(
            lookup_binding(&km, Map::Editor, &ctrl_k).map(|b| b.command.as_str()),
            Some("Split")
        );

        let shift_right = gpui_keystroke_to_input(&ks("right", false, false, true)).expect("s+r");
        let b = lookup_binding(&km, Map::Player, &shift_right).expect("seek large");
        assert_eq!(b.command, "Seek");
        assert_eq!(b.amount, Some(300.0));
    }

    #[test]
    fn shortcut_assign_reports_conflict_unbinds_resets_and_persists() {
        crate::i18n::set_active(&crate::i18n::UiStrings::load_for(Some("tr")));
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-shortcuts-test-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");

        let mut km = Keymap::default();
        let m_key = gpui_keystroke_to_input(&ks("m", false, false, false)).expect("m");
        let notice =
            assign_with_notice(&mut km, Map::Player, "Key/Space/0", m_key.clone()).expect("assign");
        assert!(notice.is_some(), "conflicting key must report notice");
        assert_eq!(
            lookup_binding(&km, Map::Player, &m_key).map(|b| b.command.as_str()),
            Some("TogglePlay")
        );
        km.save(&dir).expect("save");

        let reloaded = load_keymap_or_default(&dir);
        assert_eq!(
            lookup_binding(&reloaded, Map::Player, &m_key).map(|b| b.command.as_str()),
            Some("TogglePlay")
        );

        km.unbind(Map::Player, "Key/Space/0").expect("unbind");
        assert!(lookup_binding(&km, Map::Player, &m_key).is_none());

        km.reset(Map::Player);
        assert_eq!(
            lookup_binding(&km, Map::Player, &m_key).map(|b| b.command.as_str()),
            Some("ToggleMute")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn released_default_key_does_nothing_until_reassigned() {
        let maps = [Map::Shell, Map::Player];
        let mut km = Keymap::default();
        let space = gpui_keystroke_to_input(&ks("space", false, false, false)).expect("space");
        let r = gpui_keystroke_to_input(&ks("r", false, false, false)).expect("r");
        assert!(matches!(
            resolve_key(&km, &maps, &space),
            KeyTarget::Command(_)
        ));
        assert!(matches!(resolve_key(&km, &maps, &r), KeyTarget::Free));

        km.unbind(Map::Player, "Key/Space/0").expect("unbind");
        assert!(matches!(
            resolve_key(&km, &maps, &space),
            KeyTarget::Released
        ));

        km.assign(Map::Player, "Key/Space/0", r.clone())
            .expect("assign");
        assert!(matches!(
            resolve_key(&km, &maps, &space),
            KeyTarget::Released
        ));
        assert!(
            matches!(resolve_key(&km, &maps, &r), KeyTarget::Command(b) if b.command == "TogglePlay")
        );
    }

    #[test]
    fn ready_commands_are_exactly_the_dispatched_ones() {
        let source = include_str!("app.rs");
        let from = source.find("fn dispatch_shell_command").expect("start");
        let to = source.find("fn tick_bench_probes").expect("end");
        let player = source.find("fn dispatch_player_command").expect("player");
        let editor = source.find("fn dispatch_editor_command").expect("editor");
        for (map, body) in [
            (Map::Shell, &source[from..player]),
            (Map::Player, &source[player..editor]),
            (Map::Editor, &source[editor..to]),
        ] {
            for binding in defaults(map) {
                assert_eq!(
                    is_ready(binding),
                    body.contains(&format!("\"{}\"", binding.command)),
                    "{map:?} {}",
                    binding.command
                );
            }
        }
    }

    #[test]
    fn help_follows_the_keymap_and_every_label_is_translated() {
        crate::i18n::set_active(&crate::i18n::UiStrings::load_for(Some("tr")));
        for map in [Map::Player, Map::Editor, Map::Shell] {
            for binding in defaults(map) {
                let label = binding_label(binding);
                assert!(!label.contains("{0}"), "{}: {label}", binding.command);
                assert_ne!(label, binding.command);
                assert_ne!(Some(&label), binding.label_key.as_ref());
            }
        }
        let mut km = Keymap::default();
        let r = gpui_keystroke_to_input(&ks("r", false, false, false)).expect("r");
        km.assign(Map::Player, "Key/M/0", r).expect("assign");
        let mute = crate::i18n::tr("main.player.menu.mute");
        let rows = help_rows(&km, AppTab::Player);
        assert!(
            rows.iter()
                .any(|(keys, label)| *label == mute && keys == "R")
        );
    }

    #[test]
    fn broken_keymap_file_is_kept_before_defaults_are_used() {
        let dir = tempfile_dir("broken");
        std::fs::write(dir.join(FILE_NAME), "{bozuk").expect("write");
        assert_eq!(load_keymap_or_default(&dir), Keymap::default());
        Keymap::default().save(&dir).expect("save");
        let backup = dir.join(FILE_NAME).with_extension("json.bak");
        assert_eq!(std::fs::read_to_string(backup).expect("backup"), "{bozuk");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn tempfile_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vidshrink-shortcuts-{name}-{}-{}",
            std::process::id(),
            crate::storage::now_unix_ms()
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }
}
