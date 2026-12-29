use super::identity::{SETUP, UNINSTALL_KEY, VENDOR_PATH};
use super::paths::{file_name, same_text};
use super::text::Texts;

pub const DEFAULT: &str = "Software\\Classes";
const PREFIXES: &[&str] = &["HKCU:\\", "HKEY_CURRENT_USER\\", "HKCU\\"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassesRoot(String);

impl ClassesRoot {
    pub fn new(root: &str) -> Self {
        Self(root.trim_end_matches('\\').to_owned())
    }

    pub fn parse(root: &str) -> Result<Self, String> {
        let trimmed = root.trim().trim_end_matches('\\');
        PREFIXES
            .iter()
            .find_map(|prefix| {
                let head = trimmed.get(..prefix.len())?;
                head.eq_ignore_ascii_case(prefix)
                    .then(|| Self::new(&trimmed[prefix.len()..]))
            })
            .ok_or_else(|| format!("Kayit koku HKCU:\\ altinda olmali: {root}"))
    }

    pub fn path(&self) -> &str {
        &self.0
    }

    pub fn is_default(&self) -> bool {
        same_text(&self.0, DEFAULT)
    }

    pub fn write_allowed(&self, process: &str) -> bool {
        !self.is_default() || same_text(file_name(process), SETUP)
    }

    pub fn require_write(&self, process: &str, texts: Texts) -> Result<(), String> {
        if self.write_allowed(process) {
            return Ok(());
        }
        Err(texts.with("setup.registry.only-setup-writes", &[&SETUP, &self.0]))
    }

    pub fn software(&self) -> &str {
        if self.is_default() {
            "Software"
        } else {
            &self.0
        }
    }

    pub fn shell_labels(&self) -> String {
        format!("{}\\{VENDOR_PATH}\\ShellLabels", self.software())
    }

    pub fn uninstall_key(&self) -> String {
        if self.is_default() {
            format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{UNINSTALL_KEY}")
        } else {
            self.sibling(&format!("Uninstall\\{UNINSTALL_KEY}"))
        }
    }

    pub fn environment_key(&self) -> String {
        if self.is_default() {
            "Environment".to_owned()
        } else {
            self.sibling("Environment")
        }
    }

    fn sibling(&self, name: &str) -> String {
        match self.0.rfind('\\') {
            Some(slash) => format!("{}\\{name}", &self.0[..slash]),
            None => name.to_owned(),
        }
    }
}
