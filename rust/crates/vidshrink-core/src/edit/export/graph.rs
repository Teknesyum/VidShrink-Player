use crate::edit::filters::{self, SourceShape};
use crate::edit::{EditClip, EditError, EditTimeline, VideoLayer, number, ramp, seconds};
use crate::engine::filters::filter_path;
use crate::media::MediaInfo;
use crate::sayi::yuvarla;

use super::atempo_filter;

pub const LAYER_BASE: &str = "[vbase]";
pub const GREEN_SCREEN_KEY: &str = "chromakey=color=0x00FF00:similarity=0.15:blend=0.05";

pub struct PlacedLayer<'a> {
    pub layer: &'a VideoLayer,
    pub delay: i64,
    pub length: i64,
}

pub fn placed_layers(timeline: &EditTimeline) -> Vec<PlacedLayer<'_>> {
    let total = timeline.duration() - timeline.transition_overlap();
    timeline
        .layers()
        .iter()
        .map(|layer| {
            let delay = timeline.to_output(layer.start);
            PlacedLayer {
                layer,
                delay,
                length: layer.length().min(total - delay),
            }
        })
        .filter(|placed| placed.length > 0)
        .collect()
}

pub fn layer_inputs(placed: &[PlacedLayer<'_>]) -> Vec<String> {
    placed
        .iter()
        .flat_map(|p| layer_input(p.layer, p.layer.source_start, p.length, seconds(p.delay)))
        .collect()
}

pub fn layer_input(layer: &VideoLayer, from: i64, length: i64, delay_seconds: f64) -> [String; 8] {
    [
        "-ss".to_owned(),
        number(seconds(from)),
        "-t".to_owned(),
        number(seconds(length)),
        "-itsoffset".to_owned(),
        number(delay_seconds.max(0.0)),
        "-i".to_owned(),
        layer.path().to_owned(),
    ]
}

pub fn layer_width(layer: &VideoLayer, canvas_width: i32) -> i32 {
    (yuvarla(f64::from(canvas_width) * layer.scale / 2.0, 0) as i32 * 2).max(2)
}

pub fn layer_graph<'a>(
    layers: impl IntoIterator<Item = &'a VideoLayer>,
    first_input: usize,
    canvas_width: i32,
    output: &str,
    input: &str,
) -> String {
    let layers: Vec<_> = layers.into_iter().collect();
    let mut graph = String::new();
    let mut from = input.to_owned();
    for (j, layer) in layers.iter().enumerate() {
        let to = if j + 1 == layers.len() {
            output.to_owned()
        } else {
            format!("[ovl{j}]")
        };
        let key = if layer.chroma_key {
            format!(",{GREEN_SCREEN_KEY}")
        } else {
            String::new()
        };
        graph.push_str(&format!(
            ";[{}:v]scale=w={}:h=-2,format=yuva420p{key}[lay{j}];{from}[lay{j}]overlay=x=(W-w)*{}\
             :y=(H-h)*{}:eof_action=pass{to}",
            first_input + j,
            layer_width(layer, canvas_width),
            number(layer.x),
            number(layer.y),
        ));
        from = to;
    }
    graph
}

pub(super) fn transition_chain(
    timeline: &EditTimeline,
    audio: usize,
    video_out: &str,
) -> Result<String, EditError> {
    let clips = timeline.clips();
    let last = clips.len() - 1;
    let mut parts = Vec::new();
    let mut video = "[v0]".to_owned();
    let mut sounds: Vec<_> = (0..audio).map(|p| audio_label(0, p)).collect();
    let mut length = clips[0].timeline_length();
    for (k, clip) in clips.iter().enumerate().skip(1) {
        let overlap = timeline.transition_length(k)?;
        let next = if k == last {
            video_out.to_owned()
        } else {
            format!("[x{k}]")
        };
        let blend = match &clip.transition {
            Some(transition) if overlap > 0 => format!(
                "xfade=transition={}:duration={}:offset={}",
                transition.kind().xfade_name(),
                number(seconds(overlap)),
                number(seconds(length - overlap)),
            ),
            _ => "concat=n=2:v=1:a=0".to_owned(),
        };
        parts.push(format!("{video}[v{k}]{blend}{next}"));
        video = next;
        for (p, sound) in sounds.iter_mut().enumerate() {
            let next = if k == last {
                audio_output(p)
            } else {
                format!("[y{k}_{p}]")
            };
            let blend = if overlap > 0 {
                format!("acrossfade=d={}", number(seconds(overlap)))
            } else {
                "concat=n=2:v=0:a=1".to_owned()
            };
            parts.push(format!("{sound}{}{blend}{next}", audio_label(k, p)));
            *sound = next;
        }
        length += clip.timeline_length() - overlap;
    }
    Ok(parts.join(";"))
}

pub fn ass_filter(subtitle_path: &str, fonts_directory: Option<&str>) -> String {
    let mut filter = format!("ass=filename='{}'", filter_path(subtitle_path));
    if let Some(fonts) = fonts_directory {
        filter.push_str(&format!(":fontsdir='{}'", filter_path(fonts)));
    }
    filter
}

pub(super) fn audio_label(clip: usize, position: usize) -> String {
    if position == 0 {
        format!("[a{clip}]")
    } else {
        format!("[a{clip}_{position}]")
    }
}

pub(super) fn audio_output(position: usize) -> String {
    if position == 0 {
        "[aout]".to_owned()
    } else {
        format!("[aout{position}]")
    }
}

pub(super) fn audio_input(input: usize, track: usize) -> String {
    if track > 0 {
        format!("[{input}:a:{track}]")
    } else {
        format!("[{input}:a]")
    }
}

pub(super) fn trim(clip: &EditClip) -> String {
    format!(
        "trim=start={}:end={}",
        number(seconds(clip.source_start())),
        number(seconds(clip.source_end())),
    )
}

pub(super) fn audio_trim(clip: &EditClip) -> String {
    format!(
        "a{},asetpts=PTS-STARTPTS{}{}",
        trim(clip),
        audio_motion(clip),
        link(filters::audio(&clip.effects, clip.timeline_length())),
    )
}

pub(crate) fn shape(info: &MediaInfo) -> SourceShape {
    SourceShape {
        width: info.width,
        height: info.height,
        par_num: info.par_num,
        par_den: info.par_den,
    }
}

pub(crate) fn video_motion(clip: &EditClip, info: &MediaInfo) -> String {
    let mut text = String::new();
    if clip.reversed() {
        text.push_str(",reverse");
    }
    if clip.speed() != crate::edit::ClipSpeed::NORMAL {
        let rate = if ramp::interpolates(clip) {
            ramp::smooth_filter(info.fps, clip)
        } else {
            format!("fps={}", number(fps_of(info)))
        };
        text.push_str(&format!(",setpts=PTS/{},{rate}", clip.speed()));
    }
    text
}

pub(crate) fn audio_motion(clip: &EditClip) -> String {
    let mut text = String::new();
    if clip.reversed() {
        text.push_str(",areverse");
    }
    if clip.speed() != crate::edit::ClipSpeed::NORMAL {
        text.push(',');
        text.push_str(&atempo_filter(clip.speed()));
    }
    text
}

pub(super) fn fps_of(info: &MediaInfo) -> f64 {
    if info.fps > 0.0 { info.fps } else { 30.0 }
}

pub(crate) fn link(chain: String) -> String {
    if chain.is_empty() {
        chain
    } else {
        format!(",{chain}")
    }
}
