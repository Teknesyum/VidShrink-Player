use std::path::Path;
use vidshrink_core::locale::{Strings, is_right_to_left};
use vidshrink_locales::{Language, choose, languages, load};
use vidshrink_update::store::APP_VERSION_MARKER;

pub fn app_version() -> String {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && let Some(found) = read_version_marker(dir)
    {
        return format_version_tag(&found);
    }
    format_version_tag(env!("VIDSHRINK_APP_VERSION"))
}

fn read_version_marker(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(APP_VERSION_MARKER)).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn format_version_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('v') || trimmed.starts_with('V') {
        trimmed.to_string()
    } else {
        format!("v{trimmed}")
    }
}

pub fn system_language() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        if let Some(win) = windows_locale() {
            return Some(win);
        }
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("C") {
                return Some(trimmed.replace('_', "-"));
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn windows_locale() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 1 {
        return None;
    }
    let text = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub struct UiStrings {
    strings: Strings,
    rtl: bool,
}

impl UiStrings {
    pub fn load_for(saved: Option<&str>) -> Self {
        let sys = system_language();
        let code = choose(saved, sys.as_deref());
        Self::load_code(code)
    }

    pub fn load_code(code: &str) -> Self {
        let strings = load(code);
        let rtl = is_right_to_left(strings.language());
        Self { strings, rtl }
    }

    pub fn code(&self) -> &str {
        self.strings.language()
    }

    pub fn is_rtl(&self) -> bool {
        self.rtl
    }

    pub fn t(&self, key: &str) -> String {
        self.strings.display(key)
    }

    pub fn tab_labels(&self) -> [String; 6] {
        [
            self.t("main.tab.player"),
            self.t("main.tab.editor"),
            self.t("main.tab.shrink"),
            self.t("main.tab.convert"),
            self.t("main.tab.recorder"),
            self.t("main.tab.settings"),
        ]
    }

    pub fn window_labels(&self) -> [String; 3] {
        [
            self.t("main.window.minimize"),
            self.t("main.window.maximize"),
            self.t("main.window.close"),
        ]
    }

    pub fn all_languages() -> Vec<Language> {
        languages()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_load_tr_en_and_rtl_arabic_with_nonempty_keys() {
        let all = UiStrings::all_languages();
        assert_eq!(all.len(), 42);

        let tr = UiStrings::load_code("tr");
        assert_eq!(tr.code(), "tr");
        assert!(!tr.is_rtl());
        assert_eq!(tr.t("main.tab.player"), "Oynatıcı");
        assert!(!tr.t("main.update.available").is_empty());

        let en = UiStrings::load_code("en");
        assert_eq!(en.code(), "en");
        assert!(!en.is_rtl());
        assert!(!en.t("main.tab.player").is_empty());
        assert_ne!(en.t("main.tab.player"), tr.t("main.tab.player"));

        let ar = UiStrings::load_code("ar");
        assert_eq!(ar.code(), "ar");
        assert!(ar.is_rtl());
        assert!(!ar.t("main.tab.player").is_empty());
        assert_ne!(ar.t("main.tab.player"), "main.tab.player");
    }

    #[test]
    fn app_version_reads_real_version_not_hardcoded_v2() {
        let v = app_version();
        assert_ne!(v, "v2.0");
        assert!(v.starts_with('v'));
        assert!(v.len() >= 4);
    }
}
