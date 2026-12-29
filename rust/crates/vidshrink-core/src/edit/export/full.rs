use std::collections::BTreeMap;

use crate::edit::filters::{self, Size};
use crate::edit::{EditClip, EditError, EditTimeline, ass, number, seconds};
use crate::media::MediaInfo;

use super::graph::{
    self, LAYER_BASE, ass_filter, audio_input, audio_label, audio_output, audio_trim, fps_of,
    layer_graph, layer_inputs, link, placed_layers, shape, transition_chain, video_motion,
};
use super::settings::audio_only_codec;
use super::steps::{faststart, head, is_mp4_family, join, strings};
use super::{
    AUDIO_CODEC, EditExportSettings, ExportSource, ExportStep, ExportSubtitle, FONTS_FOLDER_NAME,
    MERGE_AUDIO_FORMAT, MERGE_SILENCE, SUBTITLE_FILE_NAME, paths, source_of,
};

pub type LutForMix<'a> = &'a dyn Fn(&str, i32) -> Option<String>;

pub(super) struct FullJob<'a> {
    pub timeline: &'a EditTimeline,
    pub settings: &'a EditExportSettings,
    pub lut_for_mix: LutForMix<'a>,
    pub output: &'a str,
    pub work: &'a str,
}

struct ClipChain<'a> {
    input: usize,
    canvas: Option<Size>,
    rate: &'a str,
    tail: &'a str,
}

struct Joined {
    graph: String,
    joins: String,
    audio: usize,
    size: Size,
}

impl FullJob<'_> {
    pub fn single(
        &self,
        info: &MediaInfo,
        tracks: &[usize],
    ) -> Result<(ExportStep, Option<ExportSubtitle>), EditError> {
        let settings = self.settings;
        let clips = self.timeline.clips();
        let tracks = if info.has_audio() { tracks } else { &[] };
        let canvas = if settings.has_size() {
            Some((settings.width, settings.height))
        } else {
            filters::canvas(clips, &shape(info), self.timeline.frame())
        };
        let rate = if settings.fps > 0.0 {
            format!(",fps={}", number(settings.fps))
        } else {
            String::new()
        };
        let tail = match (self.timeline.has_transitions(), settings.fps > 0.0) {
            (false, _) => String::new(),
            (true, true) => ",format=yuv420p,settb=AVTB".to_owned(),
            (true, false) => format!(",fps={},format=yuv420p,settb=AVTB", number(fps_of(info))),
        };
        let chain = ClipChain {
            input: 0,
            canvas,
            rate: &rate,
            tail: &tail,
        };
        let mut joined = Joined {
            graph: String::new(),
            joins: String::new(),
            audio: tracks.len(),
            size: canvas.unwrap_or((info.width, info.height)),
        };
        for (i, clip) in clips.iter().enumerate() {
            joined.graph.push_str(&self.video(clip, info, i, &chain));
            joined.joins.push_str(&format!("[v{i}]"));
            for (p, track) in tracks.iter().enumerate() {
                let label = audio_label(i, p);
                let input = audio_input(0, *track);
                joined
                    .graph
                    .push_str(&format!("{input}{}{label};", audio_trim(clip)));
                joined.joins.push_str(&label);
            }
        }
        self.finish(joined, &[&info.file_path])
    }

    pub fn merged(
        &self,
        sources: &BTreeMap<usize, ExportSource>,
        used: &[usize],
        track: usize,
    ) -> Result<(ExportStep, Option<ExportSubtitle>), EditError> {
        let settings = self.settings;
        let target = &match sources.get(&0) {
            Some(first) => first,
            None => source_of(sources, used[0])?,
        }
        .info;
        let display = shape(target).display_width();
        let frame = self.timeline.frame();
        let size = if settings.has_size() {
            (settings.width, settings.height)
        } else if !frame.is_source() {
            frame.size(display, target.height)
        } else {
            ((display / 2 * 2).max(2), (target.height / 2 * 2).max(2))
        };
        let fps = if settings.fps > 0.0 {
            settings.fps
        } else {
            fps_of(target)
        };
        let rate = format!(",fps={},format=yuv420p", number(fps));
        let (audio, inputs) = merged_inputs(sources, used)?;
        let mut joined = Joined {
            graph: String::new(),
            joins: String::new(),
            audio: usize::from(audio),
            size,
        };
        for (i, clip) in self.timeline.clips().iter().enumerate() {
            let info = &source_of(sources, clip.source)?.info;
            let chain = ClipChain {
                input: position(used, clip.source),
                canvas: Some(size),
                rate: &rate,
                tail: if self.timeline.has_transitions() {
                    ",settb=AVTB"
                } else {
                    ""
                },
            };
            joined.graph.push_str(&self.video(clip, info, i, &chain));
            joined.joins.push_str(&format!("[v{i}]"));
            if audio {
                joined
                    .graph
                    .push_str(&merged_audio(clip, info, i, chain.input, track));
                joined.joins.push_str(&format!("[a{i}]"));
            }
        }
        self.finish(joined, &inputs)
    }

    pub fn audio_only(&self, info: &MediaInfo, track: usize) -> Result<ExportStep, EditError> {
        if !info.has_audio() {
            return Err(EditError::NoAudio);
        }
        let input = audio_input(0, track);
        let chains = self
            .timeline
            .clips()
            .iter()
            .enumerate()
            .map(|(i, clip)| format!("{input}{}[a{i}];", audio_trim(clip)))
            .collect();
        Ok(self.audio_step(chains, &[&info.file_path]))
    }

    pub fn merged_audio_only(
        &self,
        sources: &BTreeMap<usize, ExportSource>,
        used: &[usize],
        track: usize,
    ) -> Result<ExportStep, EditError> {
        let (audio, inputs) = merged_inputs(sources, used)?;
        if !audio {
            return Err(EditError::NoAudio);
        }
        let mut chains = String::new();
        for (i, clip) in self.timeline.clips().iter().enumerate() {
            let info = &source_of(sources, clip.source)?.info;
            let input = position(used, clip.source);
            chains.push_str(&merged_audio(clip, info, i, input, track));
        }
        Ok(self.audio_step(chains, &inputs))
    }

    fn video(&self, clip: &EditClip, info: &MediaInfo, i: usize, chain: &ClipChain<'_>) -> String {
        let effects = &clip.effects;
        let size = filters::frame_size(info.width, info.height, chain.canvas);
        format!(
            "[{}:v]{},setpts=PTS-STARTPTS{}{}{}{}{}{}{}[v{i}];",
            chain.input,
            graph::trim(clip),
            video_motion(clip, info),
            link(filters::geometry(effects, &shape(info), chain.canvas, "t")),
            link(filters::blur(effects, size, &format!("b{i}"))),
            link(filters::color_parts(effects, self.lut_for_mix).join(",")),
            chain.rate,
            link(filters::video_fades(effects, clip.timeline_length())),
            chain.tail,
        )
    }

    fn finish(
        &self,
        joined: Joined,
        inputs: &[&str],
    ) -> Result<(ExportStep, Option<ExportSubtitle>), EditError> {
        let timeline = self.timeline;
        let Joined {
            mut graph,
            joins,
            audio,
            size: (width, height),
        } = joined;
        let placed = placed_layers(timeline);
        let has_text = !timeline.texts().is_empty();
        let layers_end = if has_text { "[vcat]" } else { "[vout]" };
        let video_end = if placed.is_empty() {
            layers_end
        } else {
            LAYER_BASE
        };
        if timeline.has_transitions() {
            graph.push_str(&transition_chain(timeline, audio, video_end)?);
        } else {
            let clips = timeline.clips().len();
            graph.push_str(&format!(
                "{joins}concat=n={clips}:v=1:a={audio}{video_end}{}",
                (0..audio).map(audio_output).collect::<String>(),
            ));
        }
        graph.push_str(&layer_graph(
            placed.iter().map(|p| p.layer),
            inputs.len(),
            width,
            layers_end,
            LAYER_BASE,
        ));
        let subtitle = if has_text {
            let subtitle = ExportSubtitle {
                path: join(self.work, SUBTITLE_FILE_NAME),
                content: ass::write(timeline.texts(), width, height)?,
                fonts_directory: join(self.work, FONTS_FOLDER_NAME),
            };
            let filter = ass_filter(&subtitle.path, Some(&subtitle.fonts_directory));
            graph.push_str(&format!(";[vcat]{filter}[vout]"));
            Some(subtitle)
        } else {
            None
        };
        let mut args = with_inputs(inputs);
        args.extend(layer_inputs(&placed));
        args.extend(strings(["-filter_complex", &graph, "-map", "[vout]"]));
        for p in 0..audio {
            args.extend(["-map".to_owned(), audio_output(p)]);
        }
        args.extend(strings([
            "-c:v",
            &self.settings.video_codec,
            "-preset",
            self.settings.preset(),
            "-crf",
            &self.settings.crf.to_string(),
            "-pix_fmt",
            "yuv420p",
        ]));
        if audio > 0 {
            args.extend(strings([
                "-c:a",
                AUDIO_CODEC,
                "-b:a",
                &self.settings.audio_bitrate(),
            ]));
        }
        args.extend(faststart(self.output));
        args.push(self.output.to_owned());
        let length = seconds(timeline.duration() - timeline.transition_overlap());
        Ok((ExportStep::new(args, length), subtitle))
    }

    fn audio_step(&self, chains: String, inputs: &[&str]) -> ExportStep {
        let clips = self.timeline.clips().len();
        let joins: String = (0..clips).map(|i| format!("[a{i}]")).collect();
        let mut args = with_inputs(inputs);
        args.extend(strings([
            "-filter_complex",
            &format!("{chains}{joins}concat=n={clips}:v=0:a=1[aout]"),
            "-map",
            "[aout]",
            "-vn",
            "-c:a",
            audio_only_codec(self.output),
            "-b:a",
            &self.settings.audio_bitrate(),
        ]));
        if is_mp4_family(self.output) || paths::extension(self.output).eq_ignore_ascii_case(".m4a")
        {
            args.extend(strings(["-movflags", "+faststart"]));
        }
        args.push(self.output.to_owned());
        ExportStep::new(args, seconds(self.timeline.duration()))
    }
}

fn with_inputs(inputs: &[&str]) -> Vec<String> {
    let mut args = head();
    args.extend(inputs.iter().flat_map(|path| strings(["-i", *path])));
    args
}

fn merged_inputs<'a>(
    sources: &'a BTreeMap<usize, ExportSource>,
    used: &[usize],
) -> Result<(bool, Vec<&'a str>), EditError> {
    let mut audio = false;
    let mut inputs = Vec::new();
    for index in used {
        let info = &source_of(sources, *index)?.info;
        audio |= info.has_audio();
        inputs.push(info.file_path.as_str());
    }
    Ok((audio, inputs))
}

fn position(used: &[usize], source: usize) -> usize {
    used.iter().position(|s| *s == source).unwrap_or(0)
}

fn merged_audio(clip: &EditClip, info: &MediaInfo, i: usize, input: usize, track: usize) -> String {
    if !info.has_audio() {
        let length = number(seconds(clip.timeline_length()));
        return format!("{MERGE_SILENCE},atrim=duration={length}[a{i}];");
    }
    let track = if clip.source == 0 { track } else { 0 };
    format!(
        "{}{},{MERGE_AUDIO_FORMAT}[a{i}];",
        audio_input(input, track),
        audio_trim(clip)
    )
}
