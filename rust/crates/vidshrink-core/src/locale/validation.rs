use super::words::VALIDATION;

const PATTERNS: &[(&str, &str, bool, &str)] = &[
    (
        " container does not support the selected ",
        " video encoder.",
        false,
        "main.validation.container-video-encoder",
    ),
    (
        " container does not support the selected ",
        " audio encoder.",
        false,
        "main.validation.container-audio-encoder",
    ),
    (
        " container does not support copying the source ",
        " video stream.",
        true,
        "main.validation.container-video-copy",
    ),
    (
        " container does not support copying the source ",
        " audio stream.",
        true,
        "main.validation.container-audio-copy",
    ),
    (
        "",
        " container carries only one audio track.",
        true,
        "main.validation.single-audio-container",
    ),
    (
        " audio encoder does not support ",
        " Hz.",
        false,
        "main.validation.audio-sample-rate",
    ),
    (
        " encoder does not support the ",
        " setting.",
        false,
        "main.validation.encoder-setting",
    ),
];

pub(super) fn key_of(english: &str) -> Option<(&'static str, &str, &str)> {
    if let Some((_, key)) = VALIDATION.iter().find(|(text, _)| *text == english) {
        return Some((key, "", ""));
    }
    let body = english.strip_prefix("The ").filter(|b| !b.contains('\n'))?;
    PATTERNS
        .iter()
        .find_map(|(middle, end, may_be_empty, key)| {
            let body = body.strip_suffix(end)?;
            body.rmatch_indices(middle)
                .map(|(at, _)| (&body[..at], &body[at + middle.len()..]))
                .find(|(first, second)| !first.is_empty() && (*may_be_empty || !second.is_empty()))
                .map(|(first, second)| (*key, first, second))
        })
}
