#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedFile {
    pub entry: &'static str,
    pub name: &'static str,
    pub sha256: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pin {
    pub url: &'static str,
    pub archive_sha256: Option<&'static str>,
    pub files: &'static [PinnedFile],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pins {
    pub libmpv: Pin,
    pub vulkan: Pin,
    pub ffmpeg: Pin,
}

pub const LIBMPV: &str = "libmpv-2.dll";
pub const VULKAN: &str = "vulkan-1.dll";
pub const VULKAN_LICENSE: &str = "VulkanRT-License.txt";

pub fn pins(architecture: &str) -> &'static Pins {
    if architecture.eq_ignore_ascii_case("arm64") {
        &ARM64
    } else {
        &X64
    }
}

const X64: Pins = Pins {
    libmpv: Pin {
        url: "https://github.com/Teknesyum/VidShrink-Player/releases/download/deps-libmpv-20260903/libmpv-2-x86_64-20260903.zip",
        archive_sha256: Some("1fc71846bd6e63d280e4f52d212f6f80695339e98632698930cf4ffe9f4bdbad"),
        files: &[PinnedFile {
            entry: "libmpv-2.dll",
            name: "libmpv-2.dll",
            sha256: "673e6397920ab64a9c5b3a618f7f16d38854efe72b58665f1f84e4e873b763a4",
        }],
    },
    vulkan: Pin {
        url: "https://github.com/Teknesyum/VidShrink-Player/releases/download/deps-libmpv-20260903/vulkan-1-x86_64-1.4.357.0.zip",
        archive_sha256: Some("38a05198c4bb467bf81dc17731a5a9f7f79147e80fdae638a18da23f4d9a8ae9"),
        files: &[PinnedFile {
            entry: "vulkan-1.dll",
            name: "vulkan-1.dll",
            sha256: "cd862090370454630b31b174e3d4eb474fda38ea034998d1fe1767b0c99a8696",
        }],
    },
    ffmpeg: Pin {
        url: "https://github.com/GyanD/codexffmpeg/releases/download/9.0/ffmpeg-9.0-full_build.zip",
        archive_sha256: None,
        files: &[
            PinnedFile {
                entry: "ffmpeg-9.0-full_build/bin/ffmpeg.exe",
                name: "ffmpeg.exe",
                sha256: "05f4251bce9293c2ab492cb17ca7724a0ffd0d06c881ba2ee83b82a89c2fc740",
            },
            PinnedFile {
                entry: "ffmpeg-9.0-full_build/bin/ffprobe.exe",
                name: "ffprobe.exe",
                sha256: "51e0780cd881f83749b029ed716cbb841c2eac6289f418050f2f2961b158896b",
            },
        ],
    },
};

const ARM64: Pins = Pins {
    libmpv: Pin {
        url: "https://github.com/Teknesyum/VidShrink-Player/releases/download/deps-libmpv-20260903/libmpv-2-aarch64-20260903.zip",
        archive_sha256: Some("a0dfcf27fa8468e4c52170779b27cec3a6bf2be57eac2e021ec6d39d36228156"),
        files: &[PinnedFile {
            entry: "libmpv-2.dll",
            name: "libmpv-2.dll",
            sha256: "3bfc5a042cc6ebe45ace74992dbc135ee84e3e1b33afac070f8902a2d64a22e9",
        }],
    },
    vulkan: Pin {
        url: "https://github.com/Teknesyum/VidShrink-Player/releases/download/deps-libmpv-20260903/vulkan-1-aarch64-1.4.357.0.zip",
        archive_sha256: Some("2495aea7ef927005cb34609a74a379537f9a154beb9f308b2fefd13c5b72c38b"),
        files: &[PinnedFile {
            entry: "vulkan-1.dll",
            name: "vulkan-1.dll",
            sha256: "cc5dd0bec8a7afef013c61ddd511d31500a3b3a45c229150a9ae73ead708ab76",
        }],
    },
    ffmpeg: Pin {
        url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-08-31-13-27/ffmpeg-n9.0.1-11-ge47273f4d9-winarm64-gpl-9.0.zip",
        archive_sha256: None,
        files: &[
            PinnedFile {
                entry: "ffmpeg-n9.0.1-11-ge47273f4d9-winarm64-gpl-9.0/bin/ffmpeg.exe",
                name: "ffmpeg.exe",
                sha256: "a169b9d26b2380be66211022525c9ac16affc923ba05b561024e57c5ed4281f9",
            },
            PinnedFile {
                entry: "ffmpeg-n9.0.1-11-ge47273f4d9-winarm64-gpl-9.0/bin/ffprobe.exe",
                name: "ffprobe.exe",
                sha256: "6b0b738a2df0186811f240a7036cd1279c0a08991981adecceefe6a2c2b2236c",
            },
        ],
    },
};
