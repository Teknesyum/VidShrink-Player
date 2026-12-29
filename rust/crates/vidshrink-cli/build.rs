use vidshrink_resource::{Manifest, embed};

fn main() {
    embed("vidshrink.exe", "vidshrink", Manifest::Embedded);
}
