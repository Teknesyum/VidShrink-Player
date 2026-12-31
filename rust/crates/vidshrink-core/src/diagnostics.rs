use std::fmt::Write;
use std::sync::LazyLock;

use regex::Regex;

use crate::sayi::bicim;

pub const LOG_FOLDER: &str = "gunluk";
pub const LOG_FILE: &str = "vidshrink.log";
pub const LOG_BACKUP: &str = "vidshrink.1.log";
pub const RECORDER_LOG: &str = "recorder-last.log";
pub const ROTATE_AT: u64 = 1024 * 1024;
pub const TAIL_LINES: usize = 15;

const ROOT: &str = r"(?:[A-Za-z]:[\\/]|\\\\[^\\/\s\x22\x27]+[\\/]|/)";
static QUOTED_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r#""({ROOT}[^"\r\n]+)"|'({ROOT}[^'\r\n]+)'"#))
        .expect("valid path expression")
});
static PRIVATE_HOME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:[a-z]:[\\/](?:users|documents and settings)[\\/]|/(?:home|users)/)[^/\\\r\n\x22\x27:]+[/\\]").expect("valid home expression")
});
static PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:[A-Za-z]:[\\/]|\\\\[^\\/\s"']+[\\/])[^\s"']*|/(?:[^/\s"':]+/)+[^/\s"':]*"#)
        .expect("valid path expression")
});

fn basename(path: &str) -> &str {
    let name = path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("");
    if name.is_empty() || name.ends_with(':') {
        "[path]"
    } else {
        name
    }
}

pub fn reduce_paths(text: &str) -> String {
    let quoted = QUOTED_PATH.replace_all(text, |captures: &regex::Captures<'_>| {
        let (quote, path) = if let Some(path) = captures.get(1) {
            ('"', path.as_str())
        } else {
            ('\'', captures.get(2).expect("second path branch").as_str())
        };
        format!("{quote}{}{quote}", basename(path))
    });
    let homes = PRIVATE_HOME.replace_all(&quoted, "/[home]/");
    PATH.replace_all(&homes, |captures: &regex::Captures<'_>| {
        basename(&captures[0]).to_owned()
    })
    .into_owned()
}

pub fn command_line(program: &str, arguments: &[String]) -> String {
    let mut result = program.to_owned();
    for argument in arguments {
        result.push(' ');
        let cleaned = reduce_paths(&if argument.contains(' ') {
            format!("\"{argument}\"")
        } else {
            argument.clone()
        });
        result.push_str(&cleaned);
    }
    result
}

pub fn block(
    timestamp: &str,
    command: &str,
    app_version: &str,
    ffmpeg_version: &str,
    exit_code: i32,
    elapsed_seconds: f64,
    stderr: &[String],
) -> String {
    let elapsed = bicim(elapsed_seconds, "0.##");
    let mut text = format!(
        "=== {timestamp} ===\nvidshrink: {}\nffmpeg: {}\nkomut: {}\ncikis: {exit_code}  sure: {elapsed} sn\n",
        reduce_paths(app_version),
        reduce_paths(ffmpeg_version),
        reduce_paths(command)
    );
    if !stderr.is_empty() {
        text.push_str("stderr:\n");
        for line in &stderr[stderr.len().saturating_sub(TAIL_LINES)..] {
            let _ = writeln!(text, "  {}", reduce_paths(line));
        }
    }
    text.push('\n');
    text
}

#[derive(Debug, Clone, Copy)]
pub struct DiagnosticDisplay {
    pub index: i32,
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub hdr: bool,
    pub nits: Option<[f64; 3]>,
    pub sdr_white_nits: Option<f64>,
}

pub struct RecordingDiagnostic<'a> {
    pub timestamp: &'a str,
    pub app_version: &'a str,
    pub platform: &'a str,
    pub target: &'a str,
    pub capture: &'a str,
    pub fallback: &'a str,
    pub outputs: &'a [DiagnosticDisplay],
    pub target_output: Option<i32>,
    pub window_clipped: bool,
    pub hdr_capture: bool,
    pub hdr_static: Option<(&'a str, &'a str)>,
    pub hdr_to_sdr: bool,
    pub tonemap: Option<(f64, bool, f64)>,
    pub tonemap_missing: bool,
    pub hdr_lost: bool,
    pub hdr_on_gdigrab: bool,
    pub container: &'a str,
    pub encoder: &'a str,
    pub pixel_format: &'a str,
    pub color_space: Option<&'a str>,
    pub color_range: Option<&'a str>,
    pub fps: i32,
    pub args: Option<&'a [String]>,
    pub error: Option<&'a str>,
}

fn yes(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn blank(value: Option<&str>) -> &str {
    value
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("-")
}

pub fn recording_text(d: &RecordingDiagnostic<'_>) -> String {
    let mut text = format!(
        "time: {}\napp: {}\nplatform: {}\ntarget: {}\ncapture: {}\nfallback: {}\noutputs: {}\n",
        d.timestamp,
        d.app_version,
        d.platform,
        d.target,
        d.capture.to_ascii_lowercase(),
        d.fallback,
        d.outputs.len()
    );
    for o in d.outputs {
        let _ = write!(
            text,
            "  [{}] {}x{} at {},{} hdr={}",
            o.index,
            o.width,
            o.height,
            o.x,
            o.y,
            yes(o.hdr)
        );
        if let Some([min, max, full]) = o.nits {
            let _ = write!(
                text,
                " nits={}/{}/{}",
                bicim(min, "0.####"),
                bicim(max, "0.#"),
                bicim(full, "0.#")
            );
        }
        if let Some(white) = o.sdr_white_nits {
            let _ = write!(text, " sdr-white={}", bicim(white, "0.#"));
        }
        text.push('\n');
    }
    let output = d.target_output.map_or("-".into(), |n| n.to_string());
    let metadata = d.hdr_static.map_or("-".into(), |(display, light)| {
        format!("{display} cll={light}")
    });
    let _ = write!(
        text,
        "target-output: {output}\nwindow-clipped: {}\nhdr-capture: {}\nhdr-static: {metadata}\nhdr-to-sdr: {}\nhdr-tonemap: {}\n",
        yes(d.window_clipped),
        yes(d.hdr_capture),
        yes(d.hdr_to_sdr),
        yes(d.tonemap.is_some())
    );
    if let Some((white, assumed, peak)) = d.tonemap {
        let source = if assumed {
            "assumed, Windows value unreadable"
        } else {
            "Windows"
        };
        let _ = write!(
            text,
            "sdr-white: {} nits ({source})\npeak: {} nits\n",
            bicim(white, "0.#"),
            bicim(peak, "0.#")
        );
    }
    let _ = write!(
        text,
        "hdr-tonemap-missing: {}\nhdr-lost: {}\nhdr-on-gdigrab: {}\ncontainer: {}\nencoder: {}\npixel-format: {}\ncolor-space: {}\ncolor-range: {}\nfps: {}\n",
        yes(d.tonemap_missing),
        yes(d.hdr_lost),
        yes(d.hdr_on_gdigrab),
        d.container.to_ascii_lowercase(),
        d.encoder,
        d.pixel_format,
        blank(d.color_space),
        blank(d.color_range),
        d.fps
    );
    let args = d.args.map_or("-".into(), |args| {
        args.iter()
            .map(|arg| {
                if arg.is_empty() || arg.chars().any(char::is_whitespace) {
                    format!("\"{arg}\"")
                } else {
                    arg.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    });
    let _ = writeln!(text, "args: {args}");
    if let Some(error) = d.error.filter(|error| !error.trim().is_empty()) {
        let _ = writeln!(text, "error: {error}");
    }
    reduce_paths(&text)
}
