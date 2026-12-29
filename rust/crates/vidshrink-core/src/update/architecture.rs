#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchitectureDecision {
    pub architecture: &'static str,
    pub assumed_note: Option<&'static str>,
}

pub fn recognize(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_uppercase().as_str() {
        "X64" | "AMD64" | "X86_64" | "EM64T" => Some("x64"),
        "ARM64" | "AARCH64" => Some("arm64"),
        "X86" | "I386" | "I486" | "I586" | "I686" => Some("x86"),
        "ARM" | "ARMV6L" | "ARMV7L" => Some("arm"),
        _ => None,
    }
}

pub fn decide(candidates: &[Option<&str>], is_64_bit: bool) -> ArchitectureDecision {
    if let Some(architecture) = candidates.iter().flatten().find_map(|c| recognize(c)) {
        return ArchitectureDecision {
            architecture,
            assumed_note: None,
        };
    }
    let (architecture, note) = if is_64_bit {
        ("x64", "setup.arch.assumed-x64")
    } else {
        ("x86", "setup.arch.assumed-x86")
    };
    ArchitectureDecision {
        architecture,
        assumed_note: Some(note),
    }
}
