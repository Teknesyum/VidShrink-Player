pub const MEDIA: &[&str] = &[
    "mp4", "mkv", "mov", "avi", "webm", "wmv", "flv", "m4v", "mpg", "mpeg", "ts", "m2ts", "3gp",
    "ogv", "vob", "asf", "rm", "rmvb", "divx", "mxf", "f4v", "mts", "dav", "gif",
];
pub const AUDIO: &[&str] = &[
    "mp3", "m4a", "m4b", "aac", "adt", "adts", "flac", "wav", "wma", "ogg", "oga", "opus", "mka",
    "aif", "aifc", "aiff", "au", "snd", "mp2", "mpa", "ac3", "ape", "wv", "weba",
];
pub const PLAYLIST: &[&str] = &[
    "m3u", "m3u8", "pls", "wpl", "zpl", "asx", "wax", "wvx", "wmx",
];
pub const DEFAULT_APP: &[&str] = &["mp4", "mkv", "mov", "avi", "webm"];
pub const BULK_DEFAULT: &[&str] = &[
    "3g2", "3gp", "3gp2", "3gpp", "aac", "adt", "adts", "aif", "aifc", "aiff", "asf", "asx", "au",
    "avi", "dav", "divx", "f4v", "flac", "flv", "gif", "m1v", "m2t", "m2ts", "m2v", "m3u", "m4a",
    "m4v", "mk3d", "mka", "mkv", "mod", "mov", "mp2", "mp2v", "mp3", "mp4", "mp4v", "mpa", "mpe",
    "mpeg", "mpg", "mpv2", "mts", "mxf", "ogv", "rm", "rmvb", "snd", "ts", "tts", "vob", "wav",
    "wax", "webm", "wm", "wma", "wmv", "wmx", "wpl", "wvx",
];

pub const ENQUEUE_FLAG: &str = "--siraya-ekle";
pub const SHRINK_FLAG: &str = "--kucult";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShrinkTarget {
    pub key: &'static str,
    pub label_name: &'static str,
    pub megabytes: u32,
}

const fn target(key: &'static str, label_name: &'static str, megabytes: u32) -> ShrinkTarget {
    ShrinkTarget {
        key,
        label_name,
        megabytes,
    }
}

pub const SHRINK_TARGETS: &[ShrinkTarget] = &[
    target("01-size-8", "target.01-size-8", 8),
    target("02-whatsapp-chat", "target.02-whatsapp-chat", 16),
    target("03-discord-free", "target.03-discord-free", 20),
    target("04-email-gmail", "target.04-email-gmail", 25),
    target(
        "05-discord-nitro-basic",
        "target.05-discord-nitro-basic",
        50,
    ),
    target("06-size-100", "target.06-size-100", 100),
];
const LEGACY_SHRINK_TARGETS: &[u32] = &[250, 500, 1000, 2000, 1024, 2048];

pub fn accepted_shrink_targets() -> Vec<u32> {
    SHRINK_TARGETS
        .iter()
        .map(|t| t.megabytes)
        .chain(LEGACY_SHRINK_TARGETS.iter().copied())
        .collect()
}

pub fn open_menu() -> impl Iterator<Item = &'static str> {
    MEDIA.iter().chain(AUDIO).chain(PLAYLIST).copied()
}
