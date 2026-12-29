use crate::media::MediaInfo;

use super::export::graph::{audio_motion, layer_graph, layer_input, link, shape, video_motion};
use super::export::{LutForMix, MERGE_AUDIO_FORMAT, MERGE_SILENCE};
use super::filters::{self, Size};
use super::preview::EdlPart;
use super::{EditClip, EditError, EditTimeline, TICKS_PER_SECOND, number, seconds};

pub const EXTENSION: &str = ".mkv";
pub const MIN_LAYER_SPAN: i64 = TICKS_PER_SECOND / 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerSpan {
    pub clip: usize,
    pub from: i64,
    pub to: i64,
}

impl LayerSpan {
    pub fn length(&self) -> i64 {
        self.to - self.from
    }
}

pub struct PreviewJob<'a> {
    pub timeline: &'a EditTimeline,
    pub source_paths: &'a [String],
    pub sources: &'a [MediaInfo],
    pub canvas: Size,
    pub fps: f64,
    pub audio: bool,
    pub track: usize,
    pub lut_for_mix: LutForMix<'a>,
    pub output: &'a str,
}

struct Side<'a> {
    clip: &'a EditClip,
    head: i64,
    tail: i64,
    offset: Option<&'a str>,
}

struct Command {
    args: Vec<String>,
    graph: String,
    rate: String,
    length: String,
}

fn push(args: &mut Vec<String>, more: &[&str]) {
    args.extend(more.iter().map(|s| (*s).to_owned()));
}

pub fn pending_transitions(timeline: &EditTimeline) -> Vec<usize> {
    (1..timeline.clips().len())
        .filter(|k| timeline.transition_length(*k).is_ok_and(|l| l > 0))
        .collect()
}

pub fn pending_layers(timeline: &EditTimeline) -> Vec<LayerSpan> {
    let covered = merged_layers(timeline);
    let overlap = |k: usize| timeline.transition_length(k).unwrap_or(0);
    let count = timeline.clips().len();
    let mut spans = Vec::new();
    let mut start = 0;
    for (i, clip) in timeline.clips().iter().enumerate() {
        let length = clip.timeline_length();
        let from = start + overlap(i);
        let to = start + length - if i + 1 < count { overlap(i + 1) } else { 0 };
        spans.extend(
            covered
                .iter()
                .map(|(a, b)| (from.max(*a), to.min(*b)))
                .filter(|(low, high)| high - low >= MIN_LAYER_SPAN)
                .map(|(low, high)| LayerSpan {
                    clip: i,
                    from: low - start,
                    to: high - start,
                }),
        );
        start += length;
    }
    spans
}

fn merged_layers(timeline: &EditTimeline) -> Vec<(i64, i64)> {
    let mut ranges: Vec<_> = timeline
        .layers()
        .iter()
        .map(|layer| (layer.start, layer.end()))
        .filter(|(start, end)| end > start)
        .collect();
    ranges.sort_by_key(|(start, _)| *start);
    let mut merged: Vec<(i64, i64)> = Vec::new();
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

impl PreviewJob<'_> {
    pub fn transition(&self, index: usize) -> Result<Vec<String>, EditError> {
        self.check()?;
        let clips = self.timeline.clips();
        if index < 1 || index >= clips.len() {
            return Err(EditError::Index);
        }
        let overlap = self.timeline.transition_length(index)?;
        let (outgoing, incoming) = (&clips[index - 1], &clips[index]);
        let Some(transition) = incoming.transition.as_ref().filter(|_| overlap > 0) else {
            return Err(EditError::NoTransition);
        };
        let mut position = self.timeline.clip_start(index)? - overlap;
        for k in 1..index {
            position -= self.timeline.transition_length(k)?;
        }
        let offset = number(seconds(position));
        let mut command = self.command(overlap);
        self.side(
            &mut command,
            0,
            &Side {
                clip: outgoing,
                head: outgoing.timeline_length() - overlap,
                tail: 0,
                offset: Some(&offset),
            },
        )?;
        self.side(
            &mut command,
            1,
            &Side {
                clip: incoming,
                head: 0,
                tail: incoming.timeline_length() - overlap,
                offset: None,
            },
        )?;
        let length = command.length.clone();
        command.graph.push_str(&format!(
            "[v0][v1]xfade=transition={}:duration={length}:offset=0,setpts=PTS-STARTPTS,\
             trim=duration={length}[vout]",
            transition.kind().xfade_name()
        ));
        if self.audio {
            command
                .graph
                .push_str(&format!(";[a0][a1]acrossfade=d={length}[aout]"));
        }
        Ok(self.finish(command))
    }

    pub fn layers(&self, span: LayerSpan) -> Result<Vec<String>, EditError> {
        self.check()?;
        let clip = self
            .timeline
            .clips()
            .get(span.clip)
            .ok_or(EditError::Index)?;
        if span.from < 0 || span.to > clip.timeline_length() || span.to <= span.from {
            return Err(EditError::Range);
        }
        let mut command = self.command(span.length());
        self.side(
            &mut command,
            0,
            &Side {
                clip,
                head: span.from,
                tail: clip.timeline_length() - span.to,
                offset: None,
            },
        )?;
        command.graph.pop();
        let at = self.timeline.clip_start(span.clip)? + span.from;
        let end = at + span.length();
        let mut shown = Vec::new();
        for layer in self.timeline.layers() {
            let low = layer.start.max(at);
            let high = layer.end().min(end);
            if high <= low {
                continue;
            }
            push(&mut command.args, &["-threads", "2"]);
            command.args.extend(layer_input(
                layer,
                layer.source_start + (low - layer.start),
                high - low,
                seconds(low - at),
            ));
            shown.push(layer);
        }
        if shown.is_empty() {
            command.graph.push_str(";[v0]null[vout]");
        } else {
            command
                .graph
                .push_str(&layer_graph(shown, 1, self.canvas.0, "[vout]", "[v0]"));
        }
        if self.audio {
            command.graph.push_str(";[a0]anull[aout]");
        }
        Ok(self.finish(command))
    }

    fn check(&self) -> Result<(), EditError> {
        if self.output.is_empty() {
            Err(EditError::Path)
        } else {
            Ok(())
        }
    }

    fn command(&self, length: i64) -> Command {
        let mut args = Vec::new();
        push(
            &mut args,
            &[
                "-hide_banner",
                "-nostdin",
                "-y",
                "-threads",
                "2",
                "-filter_complex_threads",
                "2",
            ],
        );
        Command {
            args,
            graph: String::new(),
            rate: number(if self.fps > 0.0 { self.fps } else { 30.0 }),
            length: number(seconds(length)),
        }
    }

    fn side(&self, command: &mut Command, n: usize, side: &Side<'_>) -> Result<(), EditError> {
        let clip = side.clip;
        let (Some(info), Some(path)) = (
            self.sources.get(clip.source),
            self.source_paths.get(clip.source),
        ) else {
            return Err(EditError::MissingSource);
        };
        let part = EdlPart {
            clip: clip.clone(),
            timeline_start: 0,
            edl_start: 0,
            head: side.head,
            tail: side.tail,
            blend: None,
            ratio: 1,
        };
        push(
            &mut command.args,
            &[
                "-threads",
                "2",
                "-ss",
                &number(seconds(part.source_from())),
                "-t",
                &number(seconds(part.edl_length())),
                "-i",
                path,
            ],
        );
        let effects = &clip.effects;
        let (rate, length) = (&command.rate, &command.length);
        let shift = number(seconds(part.head_consumed()) / clip.speed().to_f64());
        let start = number(seconds(side.head));
        let canvas = Some(self.canvas);
        let size = filters::frame_size(info.width, info.height, canvas);
        let offset = side.offset.map(|o| format!("+{o}/TB")).unwrap_or_default();
        let mut chain = format!(
            "[{n}:v]setpts=PTS-STARTPTS{},setpts=PTS+{shift}/TB{}{}{},fps={rate},format=yuv420p{}\
             ,trim=start={start},setpts=PTS-STARTPTS{offset}\
             ,tpad=stop_mode=clone:stop_duration={length},trim=duration={length},settb=AVTB[v{n}];",
            video_motion(clip, info),
            link(filters::geometry(effects, &shape(info), canvas, "t")),
            link(filters::blur(effects, size, &format!("b{n}"))),
            link(filters::color_parts(effects, self.lut_for_mix).join(",")),
            link(filters::video_fades(effects, clip.timeline_length())),
        );
        if self.audio {
            if info.has_audio() {
                let track = if clip.source == 0 { self.track } else { 0 };
                chain.push_str(&format!(
                    "[{n}:a:{track}]asetpts=PTS-STARTPTS{},asetpts=PTS+{shift}/TB{}\
                     ,atrim=start={start},asetpts=PTS-STARTPTS,{MERGE_AUDIO_FORMAT}",
                    audio_motion(clip),
                    link(filters::audio(effects, clip.timeline_length())),
                ));
            } else {
                chain.push_str(MERGE_SILENCE);
            }
            chain.push_str(&format!(",apad,atrim=duration={length}[a{n}];"));
        }
        command.graph.push_str(&chain);
        Ok(())
    }

    fn finish(&self, command: Command) -> Vec<String> {
        let Command {
            mut args,
            graph,
            rate,
            ..
        } = command;
        push(&mut args, &["-filter_complex", &graph, "-map", "[vout]"]);
        if self.audio {
            push(&mut args, &["-map", "[aout]", "-c:a", "pcm_s16le"]);
        } else {
            push(&mut args, &["-an"]);
        }
        let gop = rate.split('.').next().unwrap_or(&rate);
        push(
            &mut args,
            &[
                "-fps_mode",
                "cfr",
                "-r",
                &rate,
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "12",
                "-g",
                gop,
                "-pix_fmt",
                "yuv420p",
                "-threads",
                "2",
                "-sn",
                "-dn",
                "-map_metadata",
                "-1",
                self.output,
            ],
        );
        args
    }
}
