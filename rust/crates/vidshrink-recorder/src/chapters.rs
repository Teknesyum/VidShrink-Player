use crate::{RecorderContainer, TICKS_PER_SECOND, args, arguments};
use vidshrink_core::{
    engine::{
        chapters::{OutputChapter, metadata_text},
        ticks::Ticks,
    },
    locale::format_text,
};

pub const MIN_GAP_TICKS: i64 = TICKS_PER_SECOND;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub part: usize,
    pub at_ticks: i64,
}

pub fn carries(container: RecorderContainer) -> bool {
    vidshrink_core::engine::chapters::carries(arguments::extension(container))
}

pub fn position(split: bool, segment: usize, before: i64, current: i64) -> Mark {
    if split {
        Mark {
            part: segment,
            at_ticks: current,
        }
    } else {
        Mark {
            part: 0,
            at_ticks: before.saturating_add(current),
        }
    }
}

pub fn accepts(marks: &[Mark], mark: Mark) -> bool {
    mark.at_ticks >= MIN_GAP_TICKS
        && marks
            .iter()
            .rev()
            .find(|old| old.part == mark.part)
            .is_none_or(|old| mark.at_ticks.saturating_sub(old.at_ticks) >= MIN_GAP_TICKS)
}

pub fn for_part(
    marks: &[Mark],
    part: usize,
    duration_ticks: i64,
    format: &str,
) -> Vec<OutputChapter> {
    let mut times: Vec<_> = marks
        .iter()
        .filter(|mark| mark.part == part)
        .map(|mark| mark.at_ticks)
        .filter(|at| *at < duration_ticks)
        .collect();
    times.sort_unstable();
    let mut starts = vec![0];
    for at in times {
        if at.saturating_sub(*starts.last().unwrap_or(&0)) >= MIN_GAP_TICKS {
            starts.push(at);
        }
    }
    if starts.len() <= 1 {
        return Vec::new();
    }
    starts.push(duration_ticks);
    starts
        .windows(2)
        .enumerate()
        .map(|(index, pair)| OutputChapter {
            start: Ticks(pair[0]),
            end: Ticks(pair[1]),
            title: format_text(format, &[&(index + 1).to_string()]),
        })
        .collect()
}

pub fn metadata(chapters: &[OutputChapter]) -> String {
    metadata_text(chapters)
}

pub fn build_remux(source: &str, metadata: &str, target: &str) -> Vec<String> {
    let mut command = args([
        "-hide_banner",
        "-y",
        "-nostdin",
        "-i",
        source,
        "-f",
        "ffmetadata",
        "-i",
        metadata,
        "-map",
        "0",
        "-map_metadata",
        "0",
        "-map_chapters",
        "1",
        "-c",
        "copy",
    ]);
    if matches!(
        arguments::container_of(target),
        Some(RecorderContainer::Mp4 | RecorderContainer::Mov)
    ) {
        command.extend(args(["-movflags", "+faststart"]));
    }
    command.push(target.into());
    command
}
