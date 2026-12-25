use vidshrink_core::MediaInfo;
use vidshrink_core::engine::filters::{
    IdetCounts, VideoFilterOptions, needs_interlace_probe, resolve_interlace,
};
use vidshrink_core::engine::hdr10plus::{Collector, Extraction, ffprobe_arguments};
use vidshrink_core::engine::plan::EncodePriority;
use vidshrink_core::sayi::bicim;

use crate::attempts::EncodeError;
use crate::capabilities::NULL_SINK;
use crate::command::follow;
use crate::tools::{Cancel, Tools, run};

const IDET_FRAMES: &str = "300";
const SEEK_FROM_SECONDS: f64 = 20.0;

pub fn interlace_arguments(info: &MediaInfo) -> Vec<String> {
    let mut a = ["-hide_banner", "-nostdin", "-nostats"]
        .map(str::to_owned)
        .to_vec();
    if info.duration_seconds >= SEEK_FROM_SECONDS {
        a.push("-ss".into());
        a.push(bicim(info.duration_seconds * 0.1, "0.###"));
    }
    a.extend(["-i", &info.file_path].map(str::to_owned));
    a.extend(
        [
            "-map",
            "0:v:0",
            "-frames:v",
            IDET_FRAMES,
            "-vf",
            "idet",
            "-an",
            "-sn",
            "-dn",
            "-f",
            "null",
            NULL_SINK,
        ]
        .map(str::to_owned),
    );
    a
}

pub fn resolve_filters(
    tools: &Tools,
    info: &MediaInfo,
    options: &VideoFilterOptions,
    cancel: &Cancel,
) -> Result<VideoFilterOptions, EncodeError> {
    if !needs_interlace_probe(info, options) {
        return Ok(options.clone());
    }
    let counts = match run(&tools.ffmpeg, &interlace_arguments(info), None, cancel) {
        Ok(captured) if captured.code == 0 => IdetCounts::parse(&captured.err()),
        Ok(_) => None,
        Err(_) if cancel.is_canceled() => return Err(EncodeError::Canceled),
        Err(_) => None,
    };
    Ok(resolve_interlace(options, info, counts))
}

pub fn read_hdr10_plus(
    tools: &Tools,
    path: &str,
    cancel: &Cancel,
    on_frames: &mut dyn FnMut(usize),
) -> Result<Option<Extraction>, EncodeError> {
    let mut collector = Collector::default();
    let mut reported = 0;
    let followed = follow(
        &tools.ffprobe,
        &ffprobe_arguments(path),
        EncodePriority::Normal,
        cancel,
        &mut |line| {
            collector.add_line(line);
            if collector.frames() != reported {
                reported = collector.frames();
                on_frames(reported);
            }
        },
    );
    match followed {
        Err(EncodeError::Canceled) => Err(EncodeError::Canceled),
        Ok((status, _)) if status.success() => Ok(Some(collector.finish())),
        _ => Ok(None),
    }
}
