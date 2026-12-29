use super::filters::{self, LIMITER_FILTER, Size, SourceShape};
use super::preview::{EdlPart, EdlPreview};
use super::{EditClip, number, seconds};
use crate::engine::streams::NOISE_SUPPRESSION_FILTER;

pub const PREVIEW_BLUR_LABEL: &str = "vsblur";

#[derive(Debug, Clone, PartialEq)]
pub struct EditLook {
    source: SourceShape,
    pub canvas: Option<Size>,
    pub timed_video: Option<String>,
    pub timed_audio: Option<String>,
}

impl EditLook {
    pub fn new(
        preview: &EdlPreview,
        source: SourceShape,
        lut_for_mix: &dyn Fn(&str, i32) -> Option<String>,
    ) -> Self {
        let source = SourceShape {
            width: source.width.max(2),
            height: source.height.max(2),
            ..source
        };
        let clips: Vec<EditClip> = preview
            .parts()
            .iter()
            .filter(|p| !p.is_blend())
            .map(|p| p.clip.clone())
            .collect();
        let (timed_video, timed_audio) = timed(preview, lut_for_mix);
        Self {
            source,
            canvas: filters::canvas(&clips, &source, preview.frame()),
            timed_video,
            timed_audio,
        }
    }

    pub fn geometry(&self, part: &EdlPart) -> Option<String> {
        if part.is_blend() {
            return None;
        }
        let effects = &part.clip.effects;
        let frame = filters::frame_size(self.source.width, self.source.height, self.canvas);
        joined(
            [
                filters::geometry(effects, &self.source, self.canvas, &part_time(part)),
                filters::blur(effects, frame, PREVIEW_BLUR_LABEL),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect(),
        )
    }
}

pub fn part_time(part: &EdlPart) -> String {
    let speed = number(part.clip.speed().to_f64());
    if part.clip.reversed() {
        let end = number(seconds(part.edl_end() + part.head_consumed()));
        return format!("({end}-t)/{speed}");
    }
    let origin = seconds(part.edl_start - part.head_consumed());
    if origin < 0.0 {
        format!("(t+{})/{speed}", number(-origin))
    } else {
        format!("(t-{})/{speed}", number(origin))
    }
}

pub fn timed(
    preview: &EdlPreview,
    lut_for_mix: &dyn Fn(&str, i32) -> Option<String>,
) -> (Option<String>, Option<String>) {
    let mut color = Vec::new();
    let mut fades = Vec::new();
    let mut audio = Vec::new();
    for part in preview.parts() {
        let effects = &part.clip.effects;
        if part.is_blend() || effects.is_neutral() {
            continue;
        }
        let start = seconds(part.edl_start);
        let end = seconds(part.edl_end());
        let active = between(start, end);
        let window = |filter: String| format!("{filter}:enable='{active}'");
        color.extend(
            filters::color_parts(effects, lut_for_mix)
                .into_iter()
                .map(window),
        );
        if effects.muted {
            audio.push(window("volume=volume=0".to_owned()));
        } else {
            if effects.denoise {
                audio.push(format!("{NOISE_SUPPRESSION_FILTER}=enable='{active}'"));
            }
            audio.extend(filters::equalizer(effects).map(window));
            if !effects.volume_keys.is_empty() || effects.volume_db != 0.0 {
                audio.push(window(filters::gain(effects, &part_time(part))));
            }
            if effects.limiter {
                audio.push(window(LIMITER_FILTER.to_owned()));
            }
        }
        for fade in part_fades(part, start, end) {
            fades.push(format!("fade{fade}"));
            audio.push(format!("afade{fade}"));
        }
    }
    color.extend(fades);
    (joined(color), joined(audio))
}

fn part_fades(part: &EdlPart, start: f64, end: f64) -> Vec<String> {
    let speed = part.clip.speed().to_f64();
    let (fade_in, fade_out) = part.clip.effects.fades(part.clip.timeline_length());
    let (mut head, mut tail) = (seconds(fade_in) * speed, seconds(fade_out) * speed);
    let (mut before, mut after) = (0.0, 0.0);
    let trimmed = part.head > 0 || part.tail > 0;
    if trimmed {
        before = seconds(part.head_consumed());
        after = seconds(part.clip.source_length() - part.tail_consumed());
    } else {
        head = head.min(end - start);
        tail = tail.min(end - start);
    }
    if part.clip.reversed() {
        (head, tail) = (tail, head);
        (before, after) = (after, before);
    }
    [
        ("in", start - before, head),
        ("out", end + after - tail, tail),
    ]
    .into_iter()
    .filter(|(_, _, length)| *length > 0.0)
    .filter_map(|(kind, from, length)| {
        let (mut a, mut b) = (from, from + length);
        if trimmed {
            a = a.max(start);
            b = b.min(end);
            if b <= a {
                return None;
            }
        }
        Some(format!(
            "=t={kind}:st={}:d={}:enable='{}'",
            number(from),
            number(length),
            between(a, b)
        ))
    })
    .collect()
}

fn between(start: f64, end: f64) -> String {
    format!("gte(t,{})*lt(t,{})", number(start), number(end))
}

fn joined(parts: Vec<String>) -> Option<String> {
    (!parts.is_empty()).then(|| parts.join(","))
}
