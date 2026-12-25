use serde_json::Value;
use std::path::Path;
use std::process::Command;
use thiserror::Error;
use vidshrink_core::MediaInfo;

#[derive(Debug, Error)]
pub enum ProbeError {
    #[error("ffprobe not found or failed to launch: {0}")]
    Io(#[from] std::io::Error),
    #[error("ffprobe exited with status {0}")]
    Exit(i32),
    #[error("invalid ffprobe json output: {0}")]
    Json(#[from] serde_json::Error),
}

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn probe_media(path: impl AsRef<Path>) -> Result<MediaInfo, ProbeError> {
    let p = path.as_ref();
    let mut command = Command::new("ffprobe");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(p)
        .output()?;

    if !output.status.success() {
        return Err(ProbeError::Exit(output.status.code().unwrap_or(-1)));
    }

    let root: Value = serde_json::from_slice(&output.stdout)?;
    let format = root.get("format");
    let streams = root
        .get("streams")
        .and_then(|v| v.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let video = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("video"));
    let audio = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("audio"));

    let duration_seconds = format
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let file_size_bytes = format
        .and_then(|f| f.get("size"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let total_bitrate_bps = format
        .and_then(|f| f.get("bit_rate"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let width = video
        .and_then(|v| v.get("width"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as i32;
    let height = video
        .and_then(|v| v.get("height"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as i32;
    let fps = video
        .and_then(|v| v.get("avg_frame_rate").or_else(|| v.get("r_frame_rate")))
        .and_then(Value::as_str)
        .map(parse_fraction)
        .unwrap_or(0.0);

    Ok(MediaInfo {
        file_path: p.to_string_lossy().into_owned(),
        file_size_bytes,
        duration_seconds,
        width,
        height,
        fps,
        video_codec: video
            .and_then(|v| v.get("codec_name"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_default(),
        audio_codec: audio
            .and_then(|a| a.get("codec_name"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        total_bitrate_bps,
        ..MediaInfo::default()
    })
}

fn parse_fraction(raw: &str) -> f64 {
    if let Some((n, d)) = raw.split_once('/') {
        let num = n.parse::<f64>().unwrap_or(0.0);
        let den = d.parse::<f64>().unwrap_or(0.0);
        if den > 0.0 {
            return num / den;
        }
    }
    raw.parse::<f64>().unwrap_or(0.0)
}
