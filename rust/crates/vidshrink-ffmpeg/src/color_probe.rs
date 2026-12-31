use vidshrink_core::edit::{EditClip, color_match, seconds};

use crate::tools::{self, Cancel, ToolError, Tools};

pub fn run(
    tools: &Tools,
    path: &str,
    start: f64,
    length: f64,
    color_chain: &str,
    cancel: &Cancel,
) -> Result<Option<color_match::ColorStats>, ToolError> {
    run_arguments(
        tools,
        &color_match::probe_arguments(path, start, length, color_chain),
        cancel,
    )
}

pub fn clip_arguments(
    paths: &[impl AsRef<str>],
    clip: &EditClip,
    color_chain: &str,
) -> Option<Vec<String>> {
    Some(color_match::probe_arguments(
        paths.get(clip.source)?.as_ref(),
        seconds(clip.source_start()),
        seconds(clip.source_length()),
        color_chain,
    ))
}

pub fn run_clip(
    tools: &Tools,
    paths: &[impl AsRef<str>],
    clip: &EditClip,
    color_chain: &str,
    cancel: &Cancel,
) -> Result<Option<color_match::ColorStats>, ToolError> {
    let Some(args) = clip_arguments(paths, clip, color_chain) else {
        return Ok(None);
    };
    run_arguments(tools, &args, cancel)
}

fn run_arguments(
    tools: &Tools,
    args: &[String],
    cancel: &Cancel,
) -> Result<Option<color_match::ColorStats>, ToolError> {
    match tools::run(&tools.ffmpeg, args, None, cancel) {
        Ok(run) if run.code == 0 => Ok(color_match::parse(&run.err())),
        Ok(_) | Err(ToolError::Io(_)) | Err(ToolError::NotFound(_)) => Ok(None),
        Err(error) => Err(error),
    }
}
