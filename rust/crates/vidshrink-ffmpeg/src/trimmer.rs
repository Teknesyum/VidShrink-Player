use std::fs;
use std::path::Path;

use vidshrink_core::engine::retry::{MediaPacket, TrimPlan, TrimSide, plan_trim};
use vidshrink_core::sayi::bicim;

use crate::attempts::EncodeError;
use crate::tools::{Cancel, Tools, run};

const MAX_ROUNDS: u32 = 6;
const SEEK_NUDGE_SECONDS: f64 = 0.001;

#[derive(Debug, Clone, PartialEq)]
pub struct PacketMap {
    pub packets: Vec<MediaPacket>,
    pub duration_seconds: f64,
    pub file_bytes: u64,
}

pub fn parse_packets(text: &str) -> (Vec<MediaPacket>, f64) {
    let mut packets = Vec::new();
    let (mut first, mut last) = (f64::MAX, f64::MIN);
    for line in text.lines() {
        let field = |name: &str| {
            line.trim()
                .split('|')
                .filter_map(|f| f.split_once('='))
                .filter(|(key, _)| *key == name)
                .map(|(_, value)| value)
                .next_back()
        };
        let number = |name: &str| field(name).and_then(|v| v.trim().parse::<f64>().ok());
        let is_video = match field("codec_type") {
            Some("video") => true,
            Some("audio") => false,
            _ => continue,
        };
        let Some(pts) = number("pts_time").filter(|p| p.is_finite()) else {
            continue;
        };
        let Some(size) = field("size").and_then(|v| v.trim().parse().ok()) else {
            continue;
        };
        let length = number("duration_time")
            .filter(|l| l.is_finite())
            .map_or(0.0, |l| l.max(0.0));
        packets.push(MediaPacket {
            is_video,
            pts,
            size,
            keyframe: field("flags").is_some_and(|f| f.contains('K')),
        });
        first = first.min(pts);
        last = last.max(pts + length);
    }
    let duration = if packets.is_empty() {
        0.0
    } else {
        last - first
    };
    (packets, duration)
}

pub fn read_packets(
    tools: &Tools,
    path: &Path,
    cancel: &Cancel,
) -> Result<Option<PacketMap>, EncodeError> {
    let mut args = [
        "-hide_banner",
        "-v",
        "error",
        "-show_entries",
        "packet=codec_type,pts_time,duration_time,size,flags",
        "-of",
        "compact=p=0",
    ]
    .map(str::to_owned)
    .to_vec();
    args.push(path.to_string_lossy().into_owned());
    let captured = run(&tools.ffprobe, &args, None, cancel)?;
    if captured.code != 0 {
        return Ok(None);
    }
    let (packets, duration_seconds) = parse_packets(&captured.out());
    if packets.is_empty() || duration_seconds <= 0.0 {
        return Ok(None);
    }
    Ok(Some(PacketMap {
        packets,
        duration_seconds,
        file_bytes: fs::metadata(path)?.len(),
    }))
}

impl PacketMap {
    pub fn plan(&self, target_bytes: u64, side: TrimSide, extra_bytes: u64) -> Option<TrimPlan> {
        plan_trim(
            &self.packets,
            self.file_bytes,
            target_bytes,
            self.duration_seconds,
            side,
            extra_bytes,
        )
    }

    pub fn plan_all(&self, target_bytes: u64) -> Vec<TrimPlan> {
        [TrimSide::End, TrimSide::Start, TrimSide::Both]
            .into_iter()
            .filter_map(|side| self.plan(target_bytes, side, 0))
            .collect()
    }
}

pub fn trim_arguments(input: &Path, output: &Path, plan: &TrimPlan) -> Vec<String> {
    let seconds = |value: f64| bicim(value.max(0.0), "0.######");
    let mut a: Vec<String> = ["-hide_banner", "-v", "error", "-y"]
        .map(str::to_owned)
        .into();
    if plan.start_seconds > 0.0 {
        a.push("-ss".into());
        a.push(seconds(plan.start_seconds + SEEK_NUDGE_SECONDS));
    }
    a.extend(["-i".to_owned(), input.to_string_lossy().into_owned()]);
    a.extend(["-map", "0:v?", "-map", "0:a?", "-c", "copy"].map(str::to_owned));
    if plan.end_seconds < plan.duration_seconds {
        a.push("-t".into());
        a.push(seconds(plan.kept_seconds()));
    }
    a.extend(["-avoid_negative_ts", "make_zero", "-movflags", "+faststart"].map(str::to_owned));
    a.push(output.to_string_lossy().into_owned());
    a
}

pub fn trim(
    tools: &Tools,
    input: &Path,
    output: &Path,
    target_bytes: u64,
    side: TrimSide,
    cancel: &Cancel,
) -> Result<Option<(TrimPlan, u64)>, EncodeError> {
    let Some(map) = read_packets(tools, input, cancel)? else {
        return Ok(None);
    };
    let mut extra = 0;
    for _ in 0..MAX_ROUNDS {
        let Some(plan) = map.plan(target_bytes, side, extra) else {
            break;
        };
        let captured = run(
            &tools.ffmpeg,
            &trim_arguments(input, output, &plan),
            None,
            cancel,
        )?;
        if captured.code != 0 {
            break;
        }
        let bytes = fs::metadata(output)?.len();
        if bytes <= target_bytes {
            return Ok(Some((plan, bytes)));
        }
        extra += bytes - target_bytes + (target_bytes / 1000).max(1);
    }
    let _ = fs::remove_file(output);
    Ok(None)
}
