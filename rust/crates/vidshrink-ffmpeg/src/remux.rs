use std::path::Path;
use std::time::Instant;

use vidshrink_core::edit::remux::{
    RemuxError, RemuxRequest, RemuxTrack, arguments, extract_arguments,
};
use vidshrink_core::engine::plan::EncodePriority;

use crate::attempts::{EncodeError, TempFile};
use crate::command::{Command, OnProgress, run_command};
use crate::edit_projects::same_path;
use crate::tools::{Cancel, Tools};

pub const STAGE: &str = "remux";

#[derive(Debug, thiserror::Error)]
pub enum RemuxRunError {
    #[error("The output must differ from the source.")]
    SameAsSource,
    #[error(transparent)]
    Request(#[from] RemuxError),
    #[error(transparent)]
    Encode(#[from] EncodeError),
}

pub fn run(
    tools: &Tools,
    request: &RemuxRequest,
    duration_seconds: f64,
    cancel: &Cancel,
    progress: Option<OnProgress>,
) -> Result<(), RemuxRunError> {
    let inputs = request
        .tracks
        .iter()
        .filter_map(|track| track.source.as_deref())
        .chain([request.source.as_str()])
        .chain(request.cover.as_deref());
    let build = |partial: &str| {
        let request = RemuxRequest {
            output: partial.to_owned(),
            ..request.clone()
        };
        arguments(&request, &same_path)
    };
    write(
        tools,
        inputs,
        &request.output,
        build,
        duration_seconds,
        cancel,
        progress,
    )
}

pub fn extract(
    tools: &Tools,
    source: &str,
    track: &RemuxTrack,
    output: &str,
    duration_seconds: f64,
    cancel: &Cancel,
    progress: Option<OnProgress>,
) -> Result<(), RemuxRunError> {
    write(
        tools,
        [track.source.as_deref().unwrap_or(source)],
        output,
        |partial| Ok(extract_arguments(source, track, partial)),
        duration_seconds,
        cancel,
        progress,
    )
}

fn write<'a>(
    tools: &Tools,
    inputs: impl IntoIterator<Item = &'a str>,
    output: &str,
    build: impl FnOnce(&str) -> Result<Vec<String>, RemuxError>,
    duration_seconds: f64,
    cancel: &Cancel,
    progress: Option<OnProgress>,
) -> Result<(), RemuxRunError> {
    if inputs.into_iter().any(|input| same_path(input, output)) {
        return Err(RemuxRunError::SameAsSource);
    }
    let output = Path::new(output);
    let partial = TempFile::beside(output);
    let args = build(&partial.path().to_string_lossy())?;
    let command = Command {
        ffmpeg: &tools.ffmpeg,
        args: &args,
        duration_seconds: duration_seconds.max(0.001),
        stage: STAGE,
        span: (0.0, 1.0),
        started: Instant::now(),
        priority: EncodePriority::Normal,
    };
    run_command(&command, cancel, progress)?;
    if cancel.is_canceled() {
        return Err(EncodeError::Canceled.into());
    }
    partial.persist(output).map_err(EncodeError::from)?;
    Ok(())
}
