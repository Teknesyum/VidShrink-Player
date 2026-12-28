use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use vidshrink_core::MediaInfo;
use vidshrink_core::engine::conversion::{
    self, ConversionContext, ConversionPlan, sequence_output_name,
};
use vidshrink_core::engine::plan::EncodePriority;
use vidshrink_core::engine::{chapters, gif};
use vidshrink_core::media::ImageSequence;

use crate::attempts::{EncodeError, TempFile};
use crate::capabilities::NULL_SINK;
use crate::command::{Command, OnProgress, run_command};
use crate::runner::{Runner, Scratch};

struct TempFolder(PathBuf);

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Step<'a> {
    stage: &'a str,
    span: (f64, f64),
}

const SINGLE: Step = Step {
    stage: "converting",
    span: (0.0, 1.0),
};
const PASSES: [Step; 2] = [
    Step {
        stage: "converting 1/2",
        span: (0.0, 0.5),
    },
    Step {
        stage: "converting 2/2",
        span: (0.5, 1.0),
    },
];
const GIF_PALETTE: Step = Step {
    stage: "GIF palette 1/2",
    span: (0.0, 0.35),
};
const GIF_ENCODE: Step = Step {
    stage: "GIF encode 2/2",
    span: (0.35, 1.0),
};

pub fn output_seconds(info: &MediaInfo, plan: &ConversionPlan) -> f64 {
    conversion::audio_video_seconds(info, plan).max(0.1)
}

pub fn writes_folder(plan: &ConversionPlan) -> bool {
    plan.image_sequence_output() && !plan.single_frame
}

struct Job<'a, 'p> {
    runner: &'a Runner<'a>,
    info: &'a MediaInfo,
    started: Instant,
    progress: Option<OnProgress<'p>>,
}

impl Job<'_, '_> {
    fn run(
        &mut self,
        plan: &ConversionPlan,
        output: &str,
        step: &Step,
        context: ConversionContext,
    ) -> Result<(), EncodeError> {
        let args = conversion::build(self.info, plan, output, context)?;
        run_command(
            &Command {
                ffmpeg: &self.runner.tools.ffmpeg,
                args: &args,
                duration_seconds: output_seconds(self.info, plan),
                stage: step.stage,
                span: step.span,
                started: self.started,
                priority: EncodePriority::Normal,
            },
            self.runner.cancel,
            self.progress.as_deref_mut().map(|p| p as OnProgress),
        )?;
        Ok(())
    }

    fn context(&self) -> ConversionContext<'static>
    where
        Self: Sized,
    {
        ConversionContext {
            palette: None,
            availability: None,
            pass: 0,
            pass_log: None,
            null_sink: NULL_SINK,
        }
    }

    fn gif(&mut self, plan: &ConversionPlan, output: &str) -> Result<(), EncodeError> {
        let scratch = Scratch::new();
        let palette = scratch.file(".png").to_string_lossy().into_owned();
        let availability = self.runner.capabilities;
        let draw = |job: &mut Self, plan: &ConversionPlan| {
            let base = ConversionContext {
                availability: Some(availability),
                ..job.context()
            };
            job.run(plan, &palette, &GIF_PALETTE, base)?;
            job.run(
                plan,
                output,
                &GIF_ENCODE,
                ConversionContext {
                    palette: Some(&palette),
                    ..base
                },
            )
        };
        let Some(target) = plan.target_bytes.filter(|t| *t > 0) else {
            return draw(self, plan);
        };
        let steps = gif::ladder_for(self.info, plan);
        let mut current = 0;
        loop {
            let step = steps[current];
            let fitted = ConversionPlan {
                fps: Some(step.fps),
                width: Some(step.width),
                height: Some(step.height),
                gif_colors: Some(plan.gif_colors.map_or(step.colors, |c| c.min(step.colors))),
                ..plan.clone()
            };
            draw(self, &fitted)?;
            let bytes = i64::try_from(fs::metadata(output)?.len()).unwrap_or(i64::MAX);
            if bytes <= target || current == steps.len() - 1 {
                return Ok(());
            }
            current = gif::next_step(&steps, current, bytes, target);
        }
    }

    fn file(&mut self, plan: &ConversionPlan, output: &str) -> Result<(), EncodeError> {
        let _chapters = match chapters::metadata(self.info, plan) {
            Some(text) => {
                let path = chapters::metadata_path(output);
                let guard = TempFile::at(PathBuf::from(&path));
                fs::write(&path, text)?;
                Some(guard)
            }
            None => None,
        };
        let context = ConversionContext {
            availability: Some(self.runner.capabilities),
            ..self.context()
        };
        if !conversion::uses_two_pass(self.info, plan) {
            return self.run(plan, output, &SINGLE, context);
        }
        let scratch = Scratch::new();
        let log = scratch.prefix();
        for (pass, step) in (1..).zip(&PASSES) {
            let context = ConversionContext {
                pass,
                pass_log: Some(&log),
                ..context
            };
            self.run(plan, output, step, context)?;
        }
        Ok(())
    }

    fn sequence(&mut self, plan: &ConversionPlan, output: &Path) -> Result<u64, EncodeError> {
        if output.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("{} already exists", output.display()),
            )
            .into());
        }
        let partial = TempFolder(TempFile::beside(output).path().to_path_buf());
        fs::create_dir_all(&partial.0)?;
        let stem = output.file_name().unwrap_or_default().to_string_lossy();
        let folder = ImageSequence::escape(&partial.0.to_string_lossy());
        let pattern = Path::new(&folder).join(sequence_output_name(&stem, &plan.container));
        let context = ConversionContext {
            availability: Some(self.runner.capabilities),
            ..self.context()
        };
        self.run(plan, &pattern.to_string_lossy(), &SINGLE, context)?;
        let mut bytes = 0;
        for entry in fs::read_dir(&partial.0)? {
            bytes += entry?.metadata()?.len();
        }
        fs::rename(&partial.0, output)?;
        Ok(bytes)
    }
}

impl Runner<'_> {
    pub fn convert(
        &self,
        info: &MediaInfo,
        plan: &ConversionPlan,
        output: &Path,
        progress: Option<OnProgress>,
    ) -> Result<u64, EncodeError> {
        let mut job = Job {
            runner: self,
            info,
            started: Instant::now(),
            progress,
        };
        if writes_folder(plan) {
            return job.sequence(plan, output);
        }
        let partial = TempFile::beside(output);
        let target = partial.path().to_string_lossy().into_owned();
        if plan.gif() {
            job.gif(plan, &target)?;
        } else {
            job.file(plan, &target)?;
        }
        let bytes = fs::metadata(partial.path())?.len();
        partial.persist(output)?;
        Ok(bytes)
    }
}
