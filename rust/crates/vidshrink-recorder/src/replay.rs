use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::{
    RecorderContainer, RecorderRequest, RecorderTargetKind, args, arguments,
    session::{
        Cancel, RecordingBackend, RecordingProcess, START, STOP,
        files::{
            Stage, check_cancel, copy_bytes, ffmpeg_error, invalid, publish, run, text, vacant,
        },
    },
};

pub const SECONDS_CHOICES: [u32; 4] = [15, 30, 60, 120];
pub const DEFAULT_SECONDS: u32 = 30;
pub const SEGMENT_SECONDS: u32 = 2;

#[derive(Debug, Clone)]
pub struct ReplayPart {
    pub path: PathBuf,
    pub written: SystemTime,
    pub bytes: u64,
}

#[derive(Debug)]
pub struct ReplayResult {
    pub path: PathBuf,
    pub parts: usize,
}

pub fn parts_for(seconds: u32) -> io::Result<usize> {
    if seconds == 0 || seconds > i32::MAX as u32 {
        return Err(invalid("replay duration must be positive"));
    }
    Ok(seconds.div_ceil(SEGMENT_SECONDS) as usize + 1)
}

pub fn pick(parts: &[ReplayPart], seconds: u32) -> io::Result<Vec<PathBuf>> {
    let mut parts: Vec<_> = parts
        .iter()
        .filter(|part| part.bytes > 0 && part_name(&part.path))
        .collect();
    parts.sort_by_key(|part| std::cmp::Reverse(part.written));
    parts.truncate(parts_for(seconds)?);
    parts.sort_by_key(|part| part.written);
    Ok(parts.into_iter().map(|part| part.path.clone()).collect())
}

pub fn build_capture(
    request: &RecorderRequest,
    folder: &Path,
    seconds: u32,
) -> io::Result<Vec<String>> {
    let mut capture = request.clone();
    capture.container = RecorderContainer::Mkv;
    capture.max_duration_ticks = None;
    capture.max_megabytes = None;
    capture.split = None;
    capture.preview_path = None;
    capture.frame_path = None;
    let placeholder = folder.join("replay.mkv");
    let encoded =
        arguments::build(&capture, text(&placeholder)?).map_err(|e| invalid(e.to_string()))?;
    let mut command = args(["-progress", "pipe:1", "-nostats", "-stats_period", "0.1"]);
    command.extend(encoded[..encoded.len() - 1].iter().cloned());
    let interval = SEGMENT_SECONDS.to_string();
    if capture.target != RecorderTargetKind::AudioOnly {
        command.extend(args([
            "-force_key_frames",
            &format!("expr:gte(t,n_forced*{interval})"),
        ]));
    }
    let pattern = folder.join("replay_%03d.mkv");
    command.extend(args([
        "-f",
        "segment",
        "-segment_time",
        &interval,
        "-segment_wrap",
        &(parts_for(seconds)? + 1).to_string(),
        "-segment_format",
        "matroska",
        "-segment_format_options",
        "cluster_time_limit=80:flush_packets=1",
        "-reset_timestamps",
        "1",
        text(&pattern)?,
    ]));
    Ok(command)
}

pub fn parts(folder: &Path) -> io::Result<Vec<ReplayPart>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type()?.is_file() || !part_name(&path) {
            continue;
        }
        match fs::metadata(&path) {
            Ok(meta) => found.push(ReplayPart {
                path,
                written: meta.modified()?,
                bytes: meta.len(),
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(found)
}

fn part_name(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("replay_"))
                && name.ends_with(".mkv")
        })
}

pub struct ReplayRecorder<B: RecordingBackend> {
    backend: B,
    process: Option<B::Process>,
    stage: Stage,
    seconds: u32,
}

impl<B: RecordingBackend> ReplayRecorder<B> {
    pub fn start(
        mut backend: B,
        request: &RecorderRequest,
        folder: &Path,
        seconds: u32,
    ) -> io::Result<Self> {
        let mut stage = Stage::new(&std::path::absolute(folder)?.join("replay.mkv"))?;
        let process = build_capture(request, &stage.path, seconds)
            .and_then(|command| backend.start(&command, START));
        match process {
            Ok(process) => Ok(Self {
                backend,
                process: Some(process),
                stage,
                seconds,
            }),
            Err(error) => {
                stage.remove()?;
                Err(error)
            }
        }
    }

    pub fn seconds(&self) -> u32 {
        self.seconds
    }

    pub fn running(&mut self) -> io::Result<bool> {
        match self.process.as_mut() {
            Some(process) => Ok(process.status()?.exit.is_none()),
            None => Ok(false),
        }
    }

    pub fn save(&mut self, output: &Path) -> io::Result<ReplayResult> {
        self.save_with_cancel(output, &Cancel::default())
    }

    pub fn save_with_cancel(&mut self, output: &Path, cancel: &Cancel) -> io::Result<ReplayResult> {
        check_cancel(cancel)?;
        if self.process.is_none() {
            return Err(invalid("replay buffer is stopped"));
        }
        let available = parts(&self.stage.path)?;
        let latest = if self.running()? {
            available
                .iter()
                .max_by_key(|part| part.written)
                .map(|part| part.path.as_path())
        } else {
            None
        };
        let selected = pick(&available, self.seconds)?;
        if selected.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "replay has no packets yet",
            ));
        }
        let snapshot: Vec<_> = selected
            .iter()
            .filter_map(|path| {
                available
                    .iter()
                    .find(|part| part.path == *path)
                    .map(|part| (part, latest == Some(part.path.as_path())))
            })
            .collect();
        let target = std::path::absolute(output)?;
        vacant(&target)?;
        let container = arguments::container_of(text(&target)?)
            .filter(|container| *container != RecorderContainer::Gif)
            .ok_or_else(|| invalid("replay output must be MP4, MKV or MOV"))?;
        let mut stage = Stage::new(&target)?;
        let result = self.save_parts(&stage.path, &snapshot, &target, container, cancel);
        let cleanup = stage.remove();
        result.and(cleanup)?;
        Ok(ReplayResult {
            path: target,
            parts: snapshot.len(),
        })
    }

    fn save_parts(
        &mut self,
        staging: &Path,
        snapshot: &[(&ReplayPart, bool)],
        target: &Path,
        container: RecorderContainer,
        cancel: &Cancel,
    ) -> io::Result<()> {
        let mut list = String::new();
        for (index, (part, active)) in snapshot.iter().enumerate() {
            let name = format!("part-{index}.mkv");
            let file = fs::File::open(&part.path)?;
            let mut destination = fs::File::create(staging.join(&name))?;
            let copied = copy_bytes(&mut (&file).take(part.bytes), &mut destination, cancel)?;
            let latest = file.metadata()?;
            if copied != part.bytes
                || (!active && (latest.len() != part.bytes || latest.modified()? != part.written))
            {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "replay rotated during the copy",
                ));
            }
            list.push_str(&format!("file '{name}'\n"));
        }
        let manifest = staging.join("list.txt");
        fs::write(&manifest, list)?;
        let output = staging.join(format!("capture.{}", arguments::extension(container)));
        let mut command = args([
            "-hide_banner",
            "-y",
            "-nostdin",
            "-f",
            "concat",
            "-safe",
            "1",
            "-i",
            text(&manifest)?,
            "-map",
            "0",
            "-c",
            "copy",
        ]);
        if matches!(container, RecorderContainer::Mp4 | RecorderContainer::Mov) {
            command.extend(args(["-movflags", "+faststart"]));
        }
        command.push(text(&output)?.into());
        run(&mut self.backend, &command, &output, cancel)?;
        publish(&output, target, cancel)
    }

    pub fn stop(&mut self) -> io::Result<()> {
        let Some(process) = self.process.as_mut() else {
            return self.stage.remove();
        };
        let status = process.stop(STOP)?;
        let exit = status
            .exit
            .ok_or_else(|| io::Error::other("ffmpeg did not exit"))?;
        self.process = None;
        self.stage.remove()?;
        if exit.code != 0 {
            return Err(ffmpeg_error(&exit));
        }
        Ok(())
    }
}

impl<B: RecordingBackend> Drop for ReplayRecorder<B> {
    fn drop(&mut self) {
        if let Some(process) = self.process.as_mut()
            && process.abort(STOP).is_err()
        {
            return;
        }
        let _ = self.stage.remove();
    }
}
