use super::text::Texts;

pub const OFFLINE_MARKER: &str = "vidshrink-offline.txt";
pub const OFFLINE_TOOLS: &str = "tools";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub tag: String,
    pub rid: String,
}

impl Bundle {
    pub fn parse(marker: &str) -> Option<Self> {
        let find = |name: &str| {
            marker
                .lines()
                .filter_map(|line| line.split_once('='))
                .rfind(|(key, _)| key.trim() == name)
                .map(|(_, value)| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        Some(Self {
            tag: find("tag")?,
            rid: find("rid")?,
        })
    }

    pub fn archive_name(rid: &str) -> String {
        format!("VidShrinkPlayer-Offline-{rid}.zip")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    pub uninstall: bool,
    pub install_root: Option<String>,
    pub registry_root: String,
    pub language: String,
    pub skip_shortcuts: bool,
    pub no_launch: bool,
    pub shortcut_folder: Option<String>,
    pub tag: Option<String>,
    pub asset_source: Option<String>,
    pub download_ffmpeg: bool,
    pub timings: bool,
    pub silent: bool,
    pub add_to_path: bool,
    pub remove_settings: bool,
}

impl Default for Arguments {
    fn default() -> Self {
        Self {
            uninstall: false,
            install_root: None,
            registry_root: "HKCU:\\Software\\Classes".to_owned(),
            language: "auto".to_owned(),
            skip_shortcuts: false,
            no_launch: false,
            shortcut_folder: None,
            tag: None,
            asset_source: None,
            download_ffmpeg: false,
            timings: false,
            silent: false,
            add_to_path: false,
            remove_settings: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Help,
    Run(Arguments),
}

pub fn parse(args: &[String], texts: Texts) -> Result<Request, String> {
    let mut out = Arguments::default();
    let mut all = args.iter();
    while let Some(arg) = all.next() {
        let mut value = || {
            all.next()
                .cloned()
                .ok_or_else(|| texts.with("setup.arg.value-expected", &[arg]))
        };
        match arg.to_lowercase().as_str() {
            "--help" | "-h" | "/?" => return Ok(Request::Help),
            "--uninstall" => out.uninstall = true,
            "--install-root" => out.install_root = Some(value()?),
            "--registry-root" => out.registry_root = value()?,
            "--menu-language" => {
                out.language = value()?;
                if !matches!(out.language.as_str(), "auto" | "tr" | "en") {
                    return Err(texts.with("setup.arg.bad-menu-language", &[&out.language]));
                }
            }
            "--skip-shortcuts" => out.skip_shortcuts = true,
            "--no-launch" => out.no_launch = true,
            "--shortcut-dir" => out.shortcut_folder = Some(value()?),
            "--tag" => out.tag = Some(value()?),
            "--asset-source" => out.asset_source = Some(value()?),
            "--download-ffmpeg" => out.download_ffmpeg = true,
            "--timings" => out.timings = true,
            "--silent" => {
                out.silent = true;
                out.no_launch = true;
            }
            "--add-to-path" => out.add_to_path = true,
            "--remove-settings" => out.remove_settings = true,
            "--console" | "--panel" => {}
            _ => return Err(texts.with("setup.arg.unknown-option", &[arg])),
        }
    }
    Ok(Request::Run(out))
}

pub fn use_panel(args: &[String]) -> bool {
    if args.is_empty() {
        return true;
    }
    let has = |names: &[&str]| {
        args.iter()
            .any(|a| names.contains(&a.to_lowercase().as_str()))
    };
    has(&["--panel"]) && !has(&["--console", "--silent", "--uninstall", "--help", "-h", "/?"])
}

pub fn is_silent(args: &[String]) -> bool {
    args.iter().any(|a| a.eq_ignore_ascii_case("--silent"))
}
