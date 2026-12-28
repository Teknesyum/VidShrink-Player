pub const PRORES: &str = "prores_ks";
pub const DNXHR: &str = "dnxhd";
pub const FFV1: &str = "ffv1";
pub const CINEFORM: &str = "cfhd";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntermediateProfile {
    pub encoder: &'static str,
    pub profile: &'static str,
    pub pixel_format: &'static str,
    pub label: &'static str,
    pub options: &'static [&'static str],
}

impl IntermediateProfile {
    pub fn id(&self) -> String {
        format!("{}:{}", self.encoder, self.profile)
    }
}

const fn profile(
    encoder: &'static str,
    profile: &'static str,
    pixel_format: &'static str,
    label: &'static str,
    options: &'static [&'static str],
) -> IntermediateProfile {
    IntermediateProfile {
        encoder,
        profile,
        pixel_format,
        label,
        options,
    }
}

pub const ALL: [IntermediateProfile; 12] = [
    profile(PRORES, "proxy", "yuv422p10le", "ProRes 422 Proxy", &[]),
    profile(PRORES, "lt", "yuv422p10le", "ProRes 422 LT", &[]),
    profile(PRORES, "standard", "yuv422p10le", "ProRes 422", &[]),
    profile(PRORES, "hq", "yuv422p10le", "ProRes 422 HQ", &[]),
    profile(PRORES, "4444", "yuv444p10le", "ProRes 4444", &[]),
    profile(DNXHR, "dnxhr_lb", "yuv422p", "DNxHR LB", &[]),
    profile(DNXHR, "dnxhr_sq", "yuv422p", "DNxHR SQ", &[]),
    profile(DNXHR, "dnxhr_hq", "yuv422p", "DNxHR HQ", &[]),
    profile(DNXHR, "dnxhr_hqx", "yuv422p10le", "DNxHR HQX", &[]),
    profile(DNXHR, "dnxhr_444", "yuv444p10le", "DNxHR 444", &[]),
    profile(
        FFV1,
        "archive",
        "",
        "FFV1",
        &["-level", "3", "-g", "1", "-slicecrc", "1"],
    ),
    profile(
        CINEFORM,
        "film3+",
        "yuv422p10le",
        "CineForm",
        &["-quality", "film3+"],
    ),
];

pub fn is_intermediate(codec: &str) -> bool {
    ALL.iter().any(|p| p.encoder.eq_ignore_ascii_case(codec))
}

pub fn find(codec: &str, profile: Option<&str>) -> Option<&'static IntermediateProfile> {
    let profile = profile?;
    ALL.iter()
        .find(|p| p.encoder.eq_ignore_ascii_case(codec) && p.profile.eq_ignore_ascii_case(profile))
}

pub fn from_id(id: &str) -> Option<&'static IntermediateProfile> {
    ALL.iter().find(|p| p.id().eq_ignore_ascii_case(id))
}
