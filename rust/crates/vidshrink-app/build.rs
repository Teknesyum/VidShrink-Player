use vidshrink_resource::{Manifest, embed};

fn main() {
    embed(
        "VidShrinkPlayer.App.exe",
        "VidShrink Player",
        Manifest::FromDependency,
    );
}
