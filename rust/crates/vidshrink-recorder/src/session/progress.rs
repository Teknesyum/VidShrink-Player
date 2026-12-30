use super::{Progress, TICKS_PER_SECOND};

pub fn read_progress_line(stats: &mut Progress, line: &str) -> bool {
    let Some((key, value)) = line.trim().split_once('=') else {
        return false;
    };
    let value = value.trim();
    match key {
        "frame" => stats.frames = value.parse().unwrap_or(stats.frames),
        "drop_frames" => stats.dropped = value.parse().unwrap_or(stats.dropped),
        "total_size" => stats.bytes = value.parse().unwrap_or(stats.bytes),
        "out_time_us" | "out_time_ms" if key == "out_time_us" || stats.captured_ticks == 0 => {
            if let Ok(micros) = value.parse::<i64>() {
                stats.captured_ticks = micros.max(0).saturating_mul(TICKS_PER_SECOND / 1_000_000);
            }
        }
        "progress" => return matches!(value, "continue" | "end"),
        _ => {}
    }
    false
}
