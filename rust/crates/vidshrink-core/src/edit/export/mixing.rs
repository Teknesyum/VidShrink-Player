use crate::edit::{EditAudioClip, EditError, EditMusic, number, seconds};
use crate::sayi::{bicim, us, yuvarla};

use super::settings::audio_only_codec;
use super::{AUDIO_CODEC, EditExportSettings, ExportStep, MERGE_AUDIO_FORMAT};

const DUCK_THRESHOLD: &str = "0.01";
const DUCK_RATIO: &str = "20";
const DUCK_ATTACK_MS: &str = "20";
const DUCK_SIDECHAIN_LEVEL: &str = "4";
const MIX_TAIL: &str = "duration=first:dropout_transition=0:normalize=0";

struct Graph {
    first_input: usize,
    at: usize,
}

pub fn audio_clip_chain(clip: &EditAudioClip, input: usize, duration: &str) -> String {
    format!(
        "[{input}:a:0]atrim=start={}:end={},asetpts=PTS-STARTPTS,volume={}dB,{MERGE_AUDIO_FORMAT},\
         adelay={}:all=1,apad,atrim=duration={duration},asetpts=PTS-STARTPTS",
        number(seconds(clip.source_start())),
        number(seconds(clip.source_end())),
        bicim(clip.level_db(), "0.0"),
        milliseconds(clip.start()),
    )
}

pub fn duck_mix(duck_db: f64) -> f64 {
    1.0 - us(10.0, -duck_db / 20.0)
}

pub fn duck_filter(music: &EditMusic) -> String {
    format!(
        "sidechaincompress=threshold={DUCK_THRESHOLD}:ratio={DUCK_RATIO}:attack={DUCK_ATTACK_MS}\
         :release={}:level_sc={DUCK_SIDECHAIN_LEVEL}:mix={}",
        music.duck_release_ms(),
        bicim(duck_mix(music.duck_db()), "0.000"),
    )
}

pub(super) fn add_music(
    step: &mut ExportStep,
    music: &EditMusic,
    settings: &EditExportSettings,
    output: &str,
) -> Result<(), EditError> {
    let args = &mut step.args;
    let graph = add_inputs(args, [music.path()])?;
    let mut chain = format!(
        ";[{}:a:0]volume={}dB,{MERGE_AUDIO_FORMAT},adelay={}:all=1,apad,atrim=duration={},\
         asetpts=PTS-STARTPTS[mus]",
        graph.first_input,
        bicim(music.level_db(), "0.0"),
        milliseconds(music.start()),
        number(step.duration_seconds),
    );
    if let Some(mapped) = map_index(args, "[aout]") {
        chain.push_str(&if music.duck() {
            format!(
                ";[aout]{MERGE_AUDIO_FORMAT}[asrcin];[asrcin]asplit=2[asrc][duckkey];\
                 [mus][duckkey]{}[musduck];[asrc][musduck]amix=inputs=2:{MIX_TAIL}[amix]",
                duck_filter(music),
            )
        } else {
            format!(";[aout]{MERGE_AUDIO_FORMAT}[asrc];[asrc][mus]amix=inputs=2:{MIX_TAIL}[amix]")
        });
        args[mapped] = "[amix]".to_owned();
    } else {
        map_new_audio(args, graph.at, "[mus]", settings, output);
    }
    args[graph.at].push_str(&chain);
    Ok(())
}

pub(super) fn add_audio_clips(
    step: &mut ExportStep,
    clips: &[EditAudioClip],
    settings: &EditExportSettings,
    output: &str,
) -> Result<(), EditError> {
    let args = &mut step.args;
    let graph = add_inputs(args, clips.iter().map(EditAudioClip::path))?;
    let duration = number(step.duration_seconds);
    let mut chain = String::new();
    let mut labels = String::new();
    for (i, clip) in clips.iter().enumerate() {
        let label = format!("[ac{i}]");
        chain.push(';');
        chain.push_str(&audio_clip_chain(clip, graph.first_input + i, &duration));
        chain.push_str(&label);
        labels.push_str(&label);
    }
    if map_index(args, "[aout]").is_some() {
        args[graph.at] = args[graph.at].replace("[aout]", "[abed]");
        chain.push_str(&format!(
            ";[abed]{MERGE_AUDIO_FORMAT}[abase];[abase]{labels}amix=inputs={}:{MIX_TAIL}[aout]",
            clips.len() + 1,
        ));
    } else {
        chain.push_str(&format!(
            ";{labels}amix=inputs={}:{MIX_TAIL}[aout]",
            clips.len()
        ));
        map_new_audio(args, graph.at, "[aout]", settings, output);
    }
    args[graph.at].push_str(&chain);
    Ok(())
}

pub(super) fn input_count(args: &[String]) -> usize {
    args.iter().filter(|a| *a == "-i").count()
}

pub(super) fn after_last_input(args: &[String]) -> usize {
    args.iter().rposition(|a| a == "-i").map_or(0, |i| i + 2)
}

pub(super) fn map_index(args: &[String], label: &str) -> Option<usize> {
    args.windows(2)
        .position(|pair| pair[0] == "-map" && pair[1] == label)
        .map(|i| i + 1)
}

fn add_inputs<'a>(
    args: &mut Vec<String>,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<Graph, EditError> {
    let first_input = input_count(args);
    let at = after_last_input(args);
    let inputs: Vec<_> = paths
        .into_iter()
        .flat_map(|path| ["-i".to_owned(), path.to_owned()])
        .collect();
    args.splice(at..at, inputs);
    let graph = args
        .iter()
        .position(|a| a == "-filter_complex")
        .ok_or(EditError::MissingGraph)?;
    Ok(Graph {
        first_input,
        at: graph + 1,
    })
}

fn map_new_audio(
    args: &mut Vec<String>,
    graph_at: usize,
    label: &str,
    settings: &EditExportSettings,
    output: &str,
) {
    let at = map_index(args, "[vout]").unwrap_or(graph_at) + 1;
    args.splice(at..at, ["-map".to_owned(), label.to_owned()]);
    let codec = if settings.audio_only {
        audio_only_codec(output)
    } else {
        AUDIO_CODEC
    };
    let end = args.len() - 1;
    args.splice(
        end..end,
        [
            "-c:a".to_owned(),
            codec.to_owned(),
            "-b:a".to_owned(),
            settings.audio_bitrate(),
        ],
    );
}

fn milliseconds(at: i64) -> String {
    bicim(yuvarla(seconds(at) * 1000.0, 0), "0")
}
