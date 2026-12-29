use crate::engine::codec::HostPlatform;

pub const RELEASED_RIDS: [&str; 6] = [
    "win-x64",
    "win-arm64",
    "osx-arm64",
    "osx-x64",
    "linux-x64",
    "linux-arm64",
];
pub const RELEASES_PAGE_URL: &str = "https://github.com/Teknesyum/VidShrink-Player/releases/latest";

pub fn rid(platform: HostPlatform, architecture: &str) -> String {
    let prefix = match platform {
        HostPlatform::Windows => "win",
        HostPlatform::MacOs => "osx",
        HostPlatform::Linux => "linux",
    };
    format!("{prefix}-{architecture}")
}

pub fn manifest(rid: &str) -> String {
    format!("manifest-{rid}.json")
}

pub fn app_archive(rid: &str) -> String {
    format!("vidshrink-{rid}.zip")
}

pub fn launcher_archive(rid: &str) -> String {
    format!("vidshrink-launcher-{rid}.zip")
}

pub fn package(rid: &str) -> String {
    format!("vidshrink-update-{rid}.zip")
}

pub fn checksums(rid: &str) -> String {
    format!("checksums-{rid}.txt")
}

pub fn latest_asset_url(asset: &str) -> String {
    format!("{RELEASES_PAGE_URL}/download/{asset}")
}

pub fn install_command(platform: HostPlatform) -> &'static str {
    match platform {
        HostPlatform::Windows => {
            "irm https://raw.githubusercontent.com/Teknesyum/VidShrink-Player/main/Install-VidShrink.ps1 | iex"
        }
        _ => {
            "curl -fsSL https://raw.githubusercontent.com/Teknesyum/VidShrink-Player/main/install-vidshrink.sh | sh"
        }
    }
}
