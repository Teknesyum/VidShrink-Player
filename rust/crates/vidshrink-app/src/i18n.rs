use std::path::Path;
use std::sync::{LazyLock, RwLock};
use vidshrink_core::locale::{Strings, is_right_to_left};
use vidshrink_locales::{Language, choose, languages, load};
use vidshrink_update::store::APP_VERSION_MARKER;

static ACTIVE: LazyLock<RwLock<UiStrings>> =
    LazyLock::new(|| RwLock::new(UiStrings::load_for(None)));

pub fn set_active(strings: &UiStrings) {
    let mut guard = ACTIVE.write().unwrap_or_else(|e| e.into_inner());
    *guard = strings.clone();
}

pub fn tr(key: &str) -> String {
    let guard = ACTIVE.read().unwrap_or_else(|e| e.into_inner());
    guard.strings.display(key)
}

pub fn tr_fmt(key: &str, args: &[&str]) -> String {
    let guard = ACTIVE.read().unwrap_or_else(|e| e.into_inner());
    guard.strings.display_format(key, args)
}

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

#[derive(Clone)]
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
    use std::path::PathBuf;

    #[test]
    fn locales_load_tr_en_and_rtl_arabic_with_nonempty_keys() {
        let all = UiStrings::all_languages();
        assert_eq!(all.len(), 42);

        let tr_ui = UiStrings::load_code("tr");
        assert_eq!(tr_ui.code(), "tr");
        assert!(!tr_ui.is_rtl());
        assert_eq!(tr_ui.t("main.tab.player"), "Oynatıcı");
        assert!(!tr_ui.t("main.update.available").is_empty());

        let en_ui = UiStrings::load_code("en");
        assert_eq!(en_ui.code(), "en");
        assert!(!en_ui.is_rtl());
        assert!(!en_ui.t("main.tab.player").is_empty());
        assert_ne!(en_ui.t("main.tab.player"), tr_ui.t("main.tab.player"));

        let ar_ui = UiStrings::load_code("ar");
        assert_eq!(ar_ui.code(), "ar");
        assert!(ar_ui.is_rtl());
        assert!(!ar_ui.t("main.tab.player").is_empty());
        assert_ne!(ar_ui.t("main.tab.player"), "main.tab.player");

        set_active(&en_ui);
        assert_eq!(tr("main.tab.player"), en_ui.t("main.tab.player"));
        set_active(&tr_ui);
        assert_eq!(tr("main.tab.player"), "Oynatıcı");
    }

    #[test]
    fn app_version_reads_real_version_not_hardcoded_v2() {
        let v = app_version();
        assert_ne!(v, "v2.0");
        assert!(v.starts_with('v'));
        assert!(v.len() >= 4);
    }

    #[test]
    fn no_hardcoded_turkish_ui_strings_outside_locales() {
        let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        collect_rs(&src_dir, &mut files);
        let mut offenders = Vec::new();
        for file in files {
            let name = file.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(name, "i18n.rs" | "storage.rs" | "bench.rs" | "main.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&file).expect("read rs");
            let mut skip_depth: i32 = 0;
            let mut pending_cfg_test = false;
            for (line_no, line) in text.lines().enumerate() {
                let trimmed = line.trim();
                if skip_depth > 0 {
                    skip_depth += brace_delta(line);
                    if skip_depth < 0 {
                        skip_depth = 0;
                    }
                    continue;
                }
                if trimmed == "#[cfg(test)]" {
                    pending_cfg_test = true;
                    continue;
                }
                if pending_cfg_test {
                    let delta = brace_delta(line);
                    if line.contains('{') {
                        skip_depth = delta.max(0);
                        pending_cfg_test = false;
                    } else if trimmed.ends_with(';') {
                        pending_cfg_test = false;
                    }
                    continue;
                }
                if has_turkish_in_string_literal(line) {
                    offenders.push(format!(
                        "{}:{}: {}",
                        file.strip_prefix(&src_dir).unwrap_or(&file).display(),
                        line_no + 1,
                        trimmed
                    ));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "Gömülü Türkçe arayüz metni bulundu ({} satır):\n{}",
            offenders.len(),
            offenders.join("\n")
        );
    }

    fn brace_delta(line: &str) -> i32 {
        let mut delta = 0;
        let mut in_str = false;
        let mut escaped = false;
        for ch in line.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' && in_str {
                escaped = true;
                continue;
            }
            if ch == '"' {
                in_str = !in_str;
                continue;
            }
            if !in_str {
                if ch == '{' {
                    delta += 1;
                } else if ch == '}' {
                    delta -= 1;
                }
            }
        }
        delta
    }

    fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_rs(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }

    fn has_turkish_in_string_literal(line: &str) -> bool {
        let mut in_str = false;
        let mut escaped = false;
        for ch in line.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' && in_str {
                escaped = true;
                continue;
            }
            if ch == '"' {
                in_str = !in_str;
                continue;
            }
            if in_str
                && matches!(
                    ch,
                    'ç' | 'ğ' | 'ı' | 'ö' | 'ş' | 'ü' | 'Ç' | 'Ğ' | 'İ' | 'Ö' | 'Ş' | 'Ü'
                )
            {
                return true;
            }
        }
        false
    }
}
