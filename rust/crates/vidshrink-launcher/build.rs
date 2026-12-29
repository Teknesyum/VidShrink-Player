use vidshrink_resource::{Manifest, embed};

fn main() {
    embed("VidShrinkPlayer.exe", "VidShrinkPlayer", Manifest::Embedded);
}
