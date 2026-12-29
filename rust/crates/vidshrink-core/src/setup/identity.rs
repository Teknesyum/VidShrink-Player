pub const NAME: &str = "VidShrink Player";
pub const FOLDER: &str = NAME;
pub const COMPACT: &str = "VidShrinkPlayer";
pub const PUBLISHER: &str = "Teknesyum";
pub const LAUNCHER: &str = "VidShrinkPlayer.exe";
pub const APP: &str = "VidShrinkPlayer.App.exe";
pub const SETUP: &str = "VidShrinkPlayer-Setup.exe";
pub const ROOT_UNINSTALLER: &str = "Uninstall VidShrink Player.exe";
pub const SHORTCUT: &str = "VidShrink Player.lnk";
pub const PROG_ID: &str = "Teknesyum.VidShrinkPlayer.Video";
pub const SHELL_PACKAGE: &str = "Teknesyum.VidShrinkPlayer.Shell";
pub const UNINSTALL_KEY: &str = COMPACT;
pub const VENDOR_KEY: &str = "Teknesyum";
pub const VENDOR_PATH: &str = "Teknesyum\\VidShrinkPlayer";
pub const REPOSITORY: &str = "Teknesyum/VidShrink-Player";
pub const APP_FOLDER: &str = "app";
pub const COMMAND_SHIM: &str = "@\"%~dp0..\\app\\vidshrink.exe\" %*";

pub mod legacy {
    pub const FOLDER: &str = "VidShrink";
    pub const LAUNCHER: &str = "VidShrink.exe";
    pub const APP: &str = "VidShrink.App.exe";
    pub const SETUP: &str = "VidShrink-Setup.exe";
    pub const SHORTCUT: &str = "VidShrink.lnk";
    pub const PROG_ID: &str = "Teknesyum.VidShrink.Video";
    pub const SHELL_PACKAGE: &str = "Teknesyum.VidShrink.Shell";
    pub const UNINSTALL_KEY: &str = "VidShrink";
}
