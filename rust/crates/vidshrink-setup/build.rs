use vidshrink_resource::{Manifest, embed};

fn main() {
    embed(
        "VidShrinkPlayer-Setup.exe",
        "VidShrink Setup",
        Manifest::Embedded,
    );
}
