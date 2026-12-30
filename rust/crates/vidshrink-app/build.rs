use std::env;
use vidshrink_resource::{Manifest, embed};

fn main() {
    println!("cargo:rerun-if-env-changed=VIDSHRINK_RELEASE_VERSION");
    let version = env::var("VIDSHRINK_RELEASE_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".to_string()));
    println!("cargo:rustc-env=VIDSHRINK_APP_VERSION={version}");
    embed(
        "VidShrinkPlayer.App.exe",
        "VidShrink Player",
        Manifest::FromDependency,
    );
}
