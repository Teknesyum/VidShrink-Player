use crate::edit::{EditTimeline, number, seconds};
use crate::media::MediaInfo;
use crate::sayi::yuvarla_uzak;

use super::codec::{SmartCutEncoding, SmartCutPoint, copy_seek_nudge, seek_overshoots};
use super::graph::{audio_motion, fps_of, video_motion};
use super::steps::{
    LIST_HEADER, audio_copy, audio_encode, faststart, head, intermediate, is_mp4_family, join,
    list_head, quote, smart_copy, strings,
};
use super::{
    AUDIO_LIST_NAME, ExportList, ExportStep, SEEK_NUDGE_SECONDS, VIDEO_LIST_NAME, needs_reencode,
};

const EPSILON: f64 = 1e-6;

struct Parts<'a> {
    work: &'a str,
    prefix: String,
    extension: &'a str,
    count: usize,
    content: String,
}

impl<'a> Parts<'a> {
    fn new(work: &'a str, prefix: String, extension: &'a str) -> Self {
        Self {
            work,
            prefix,
            extension,
            count: 0,
            content: LIST_HEADER.to_owned(),
        }
    }

    fn add(&mut self, length: f64) -> String {
        let name = format!("{}{:04}{}", self.prefix, self.count, self.extension);
        self.count += 1;
        let path = join(self.work, &name);
        self.content.push_str(&format!(
            "file {}\nduration {}\n",
            quote(&path),
            number(length)
        ));
        path
    }
}

pub(super) struct SmartJob<'a> {
    pub info: &'a MediaInfo,
    pub encoding: &'a SmartCutEncoding,
    pub cuts: &'a [SmartCutPoint],
    pub keyframes: &'a [f64],
    pub tracks: &'a [usize],
    pub output: &'a str,
    pub work: &'a str,
}

impl SmartJob<'_> {
    pub fn steps(&self, timeline: &EditTimeline) -> Vec<ExportStep> {
        let info = self.info;
        let tracks = if info.has_audio() { self.tracks } else { &[] };
        let nudge = copy_seek_nudge(info);
        let mut steps = Vec::new();
        let mut video = Parts::new(self.work, "v".to_owned(), self.encoding.extension);
        let mut audio: Vec<_> = (0..tracks.len())
            .map(|p| {
                let prefix = if p == 0 {
                    "a".to_owned()
                } else {
                    format!("a{p}_")
                };
                Parts::new(self.work, prefix, ".ts")
            })
            .collect();
        let mut expected = 0.0;
        for clip in timeline.clips() {
            let start = seconds(clip.source_start());
            let end = seconds(clip.source_end());
            let span = end - start;
            if needs_reencode(clip) {
                let length = seconds(clip.timeline_length());
                let part = video.add(motion_list_seconds(info, length));
                steps.push(self.encode(start, span, &video_motion(clip, info), &part));
                for (parts, track) in audio.iter_mut().zip(tracks) {
                    let part = parts.add(length);
                    let motion = audio_motion(clip);
                    steps.push(audio_encode(info, start, span, &motion, &part, *track));
                }
                expected += length;
                continue;
            }
            if let Some((a, b)) = body(self.cuts, self.keyframes, (start, end), nudge) {
                if a.time > start + EPSILON {
                    let lead = a.time - start;
                    let listed = head_list_seconds(info, lead);
                    let taken = if seek_overshoots(info.format_name.as_deref()) {
                        lead
                    } else {
                        listed
                    };
                    let part = video.add(listed);
                    steps.push(self.encode(start, taken - 0.5 / fps_of(info), "", &part));
                }
                let length = b.time - a.time;
                let part = video.add(length);
                steps.push(smart_copy(
                    info,
                    self.encoding,
                    a.time + nudge,
                    length,
                    b.packet - a.packet,
                    &part,
                ));
                if end > b.time + EPSILON {
                    let rest = end - b.time;
                    let part = video.add(tail_list_seconds(info, rest));
                    steps.push(self.encode(b.time, rest, "", &part));
                }
            } else {
                let part = video.add(motion_list_seconds(info, span));
                steps.push(self.encode(start, span, "", &part));
            }
            for (parts, track) in audio.iter_mut().zip(tracks) {
                let part = parts.add(span);
                steps.push(audio_copy(info, start, span, &part, *track));
            }
            expected += span;
        }
        steps.push(self.join_step(video, audio, expected));
        steps
    }

    fn join_step(&self, video: Parts<'_>, audio: Vec<Parts<'_>>, expected: f64) -> ExportStep {
        let video_list = join(self.work, VIDEO_LIST_NAME);
        let mut args = list_head(&video_list);
        let mut lists: Vec<_> = audio
            .into_iter()
            .enumerate()
            .map(|(p, parts)| {
                let name = if p == 0 {
                    AUDIO_LIST_NAME.to_owned()
                } else {
                    format!("audio{p}.ffconcat")
                };
                ExportList {
                    path: join(self.work, &name),
                    content: parts.content,
                }
            })
            .collect();
        for list in &lists {
            args.extend(strings(["-f", "concat", "-safe", "0", "-i", &list.path]));
        }
        args.extend(strings(["-map", "0:v:0"]));
        for p in 1..=lists.len() {
            args.extend(["-map".to_owned(), format!("{p}:a:0")]);
        }
        args.extend(strings(["-c", "copy"]));
        if let Some(order @ ("progressive" | "tt" | "bb" | "tb" | "bt")) =
            self.info.field_order.as_deref()
        {
            args.extend(strings(["-field_order:v", order]));
        }
        if let Some(tag) = self.encoding.output_tag
            && is_mp4_family(self.output)
        {
            args.extend(strings(["-tag:v", tag]));
        }
        args.extend(faststart(self.output));
        args.push(self.output.to_owned());
        let extra_lists = lists.split_off(lists.len().min(1));
        ExportStep {
            args,
            duration_seconds: expected,
            list: Some(ExportList {
                path: video_list,
                content: video.content,
            }),
            audio_list: lists.pop(),
            extra_lists,
        }
    }

    fn encode(&self, start: f64, length: f64, motion: &str, target: &str) -> ExportStep {
        let info = self.info;
        let mut args = head();
        let mut trim = String::new();
        if seek_overshoots(info.format_name.as_deref()) {
            let anchor = self
                .keyframes
                .iter()
                .copied()
                .filter(|k| *k <= start + EPSILON)
                .reduce(f64::max)
                .unwrap_or(0.0);
            if anchor - SEEK_NUDGE_SECONDS > 0.0 {
                args.extend(["-ss".to_owned(), number(anchor - SEEK_NUDGE_SECONDS)]);
            }
            let offset = (start - anchor).max(0.0);
            args.extend(strings([
                "-t",
                &number(offset + length + SEEK_NUDGE_SECONDS),
                "-i",
                &info.file_path,
            ]));
            trim = format!(
                ",trim=start={}:duration={},setpts=PTS-STARTPTS",
                number(offset),
                number(length)
            );
        } else {
            if start > 0.0 {
                args.extend(["-ss".to_owned(), number(start)]);
            }
            args.extend(strings(["-t", &number(length), "-i", &info.file_path]));
        }
        args.extend(strings([
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            &format!("setpts=PTS-STARTPTS{trim}{motion}"),
        ]));
        args.extend(self.encoding.video_args.iter().cloned());
        args.extend(intermediate(self.encoding, target));
        ExportStep::new(args, length)
    }
}

fn body(
    cuts: &[SmartCutPoint],
    keyframes: &[f64],
    (start, end): (f64, f64),
    nudge: f64,
) -> Option<(SmartCutPoint, SmartCutPoint)> {
    let mut inside = cuts
        .iter()
        .copied()
        .filter(|c| c.time >= start - EPSILON && c.time <= end + EPSILON);
    let a = inside.next()?;
    let b = inside.next_back()?;
    if b.time <= a.time + EPSILON || b.packet <= a.packet {
        return None;
    }
    let crowded = keyframes
        .iter()
        .any(|k| *k > a.time + EPSILON && *k <= a.time + nudge + SEEK_NUDGE_SECONDS);
    (!crowded).then_some((a, b))
}

fn head_list_seconds(info: &MediaInfo, span: f64) -> f64 {
    whole_frames(info, span, |frames| (frames + 1e-3).floor())
}

fn tail_list_seconds(info: &MediaInfo, span: f64) -> f64 {
    whole_frames(info, span, |frames| (frames - 1e-3).ceil())
}

fn motion_list_seconds(info: &MediaInfo, span: f64) -> f64 {
    whole_frames(info, span, |frames| yuvarla_uzak(frames, 0))
}

fn whole_frames(info: &MediaInfo, span: f64, round: impl Fn(f64) -> f64) -> f64 {
    if info.fps <= 0.0 {
        return span;
    }
    let frames = round(span * info.fps);
    if frames > 0.0 {
        frames / info.fps
    } else {
        span
    }
}

#[cfg(test)]
mod tests {
    use super::{SmartCutPoint, body};

    #[test]
    fn govde_hem_sure_hem_paket_ilerleyince_vardir() {
        let nokta = |time, packet| SmartCutPoint { time, packet };
        let dene = |b| body(&[nokta(1.0, 5), b], &[], (0.0, 9.0), 0.0);
        assert!(dene(nokta(2.0, 6)).is_some());
        for b in [nokta(1.0, 6), nokta(2.0, 5), nokta(2.0, 4)] {
            assert_eq!(dene(b), None);
        }
    }
}
