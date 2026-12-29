use crate::edit::{EditClip, EditError, EditTimeline, number, seconds};
use crate::engine::streams::{is_image_subtitle, is_text_subtitle};
use crate::media::{MediaInfo, SourceStream, StreamKind};

use super::graph::{audio_motion, video_motion};
use super::mixing::{after_last_input, input_count};
use super::steps::{
    LIST_HEADER, copy, encode, faststart, head, is_mp4_family, join, keyframe_at_or_before,
    list_head, quote, segment, strings,
};
use super::{
    ExportList, ExportPlan, ExportSource, ExportStep, SUBTITLE_LIST_NAME, VIDEO_LIST_NAME,
    needs_reencode, paths,
};

pub(super) struct Copied {
    pub steps: Vec<ExportStep>,
    pub leads: Vec<f64>,
}

pub(super) fn direct<'a>(
    timeline: &EditTimeline,
    source_of: impl Fn(&EditClip) -> Result<&'a ExportSource, EditError>,
    audio_maps: Vec<String>,
    output: &str,
    work: &str,
) -> Result<Copied, EditError> {
    let mut content = LIST_HEADER.to_owned();
    let mut leads = Vec::new();
    let mut expected = 0.0;
    for clip in timeline.clips() {
        let source = source_of(clip)?;
        let start = seconds(clip.source_start());
        let end = seconds(clip.source_end());
        let inpoint = keyframe_at_or_before(&source.keyframes, start);
        leads.push(start - inpoint);
        expected += end - inpoint;
        content.push_str(&format!("file {}\n", quote(&source.info.file_path)));
        if inpoint > 0.0 {
            content.push_str(&format!(
                "inpoint {}\n",
                number(inpoint + source.start_time)
            ));
        }
        content.push_str(&format!("outpoint {}\n", number(end + source.start_time)));
    }
    let step = join_step(content, audio_maps, expected, output, work);
    Ok(Copied {
        steps: vec![step],
        leads,
    })
}

pub(super) fn segmented(
    timeline: &EditTimeline,
    info: &MediaInfo,
    keyframes: &[f64],
    tracks: &[usize],
    output: &str,
    work: &str,
) -> Copied {
    let mut steps = Vec::new();
    let mut segments = Vec::new();
    let mut leads = Vec::new();
    let mut expected = 0.0;
    for clip in timeline.clips() {
        let start = seconds(clip.source_start());
        let end = seconds(clip.source_end());
        let target = segment(work, &mut segments);
        if needs_reencode(clip) {
            let motion = (&*video_motion(clip, info), &*audio_motion(clip));
            steps.push(encode(info, start, end - start, motion, &target, tracks));
            expected += seconds(clip.timeline_length());
            leads.push(0.0);
            continue;
        }
        let inpoint = keyframe_at_or_before(keyframes, start);
        leads.push(start - inpoint);
        steps.push(copy(info, inpoint, end - inpoint, &target, tracks));
        expected += end - inpoint;
    }
    let mut content = LIST_HEADER.to_owned();
    for path in &segments {
        content.push_str(&format!("file {}\n", quote(path)));
    }
    let count = if info.has_audio() { tracks.len() } else { 0 };
    let maps = (0..count)
        .flat_map(|p| ["-map".to_owned(), format!("0:a:{p}")])
        .collect();
    steps.push(join_step(content, maps, expected, output, work));
    Copied { steps, leads }
}

fn join_step(
    content: String,
    audio_maps: Vec<String>,
    expected: f64,
    output: &str,
    work: &str,
) -> ExportStep {
    let path = join(work, VIDEO_LIST_NAME);
    let mut args = list_head(&path);
    args.extend(strings(["-map", "0:v:0"]));
    args.extend(audio_maps);
    args.extend(strings(["-c", "copy"]));
    args.extend(faststart(output));
    args.push(output.to_owned());
    ExportStep {
        list: Some(ExportList { path, content }),
        ..ExportStep::new(args, expected)
    }
}

pub(super) fn carried_subtitles<'a>(
    info: &'a MediaInfo,
    output: &str,
) -> Vec<(usize, &'a SourceStream)> {
    let mkv = paths::extension(output).eq_ignore_ascii_case(".mkv");
    let mp4 = is_mp4_family(output);
    info.streams
        .iter()
        .filter(|s| s.kind == StreamKind::Subtitle)
        .enumerate()
        .filter(|(_, s)| {
            if is_text_subtitle(&s.codec) {
                mkv || mp4
            } else {
                mkv && is_image_subtitle(&s.codec)
            }
        })
        .collect()
}

pub(super) fn add_subtitles(
    plan: &mut ExportPlan,
    timeline: &EditTimeline,
    info: &MediaInfo,
    subtitles: &[(usize, &SourceStream)],
) {
    let Some(mut last) = plan.steps.pop() else {
        return;
    };
    let mut content = LIST_HEADER.to_owned();
    for (i, clip) in timeline.clips().iter().enumerate() {
        let lead = plan.keyframe_leads.get(i).copied().unwrap_or(0.0);
        let start = (seconds(clip.source_start()) - lead).max(0.0);
        let length = number(seconds(clip.source_end()) - start);
        let part = join(&plan.work_directory, &format!("s{i:04}.mkv"));
        let mut args = head();
        if start > 0.0 {
            args.extend(["-ss".to_owned(), number(start)]);
        }
        args.extend(strings(["-t", &length, "-i", &info.file_path]));
        for (position, _) in subtitles {
            args.extend(["-map".to_owned(), format!("0:s:{position}")]);
        }
        args.extend(strings(["-c:s", "copy"]));
        for (k, (_, stream)) in subtitles.iter().enumerate() {
            if stream.codec.eq_ignore_ascii_case("mov_text") {
                args.extend([format!("-c:s:{k}"), "srt".to_owned()]);
            }
        }
        args.extend(strings(["-copypriorss", "0", "-f", "matroska", &part]));
        plan.steps.push(ExportStep::new(args, 0.0));
        content.push_str(&format!("file {}\nduration {length}\n", quote(&part)));
    }
    let path = join(&plan.work_directory, SUBTITLE_LIST_NAME);
    let index = input_count(&last.args);
    let at = after_last_input(&last.args);
    last.args
        .splice(at..at, strings(["-f", "concat", "-safe", "0", "-i", &path]));
    let end = last.args.len() - 1;
    let codec = if is_mp4_family(&plan.output_path) {
        "mov_text"
    } else {
        "copy"
    };
    last.args.splice(
        end..end,
        strings(["-map", &format!("{index}:s"), "-c:s", codec]),
    );
    last.extra_lists.push(ExportList { path, content });
    plan.steps.push(last);
}
