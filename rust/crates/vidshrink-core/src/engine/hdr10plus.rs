use std::fmt::Write;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::sayi::yuvarla_uzak;

pub const SIDE_DATA_TYPE: &str = "HDR Dynamic Metadata SMPTE2094-40 (HDR10+)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extraction {
    pub json: Option<String>,
    pub frames: usize,
    pub hdr10_plus_frames: usize,
}

pub fn ffprobe_arguments(input: &str) -> Vec<String> {
    [
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_frames",
        "-show_entries",
        "frame=key_frame,pts:frame_side_data",
        "-of",
        "json=compact=1",
        input,
    ]
    .map(str::to_owned)
    .into()
}

pub fn from_ffprobe(output: &str) -> Extraction {
    let mut collector = Collector::default();
    output.lines().for_each(|line| collector.add_line(line));
    collector.finish()
}

#[derive(Debug, Default)]
pub struct Collector {
    scenes: String,
    frames: usize,
    hdr10_plus_frames: usize,
    current_has_metadata: bool,
    rejected: bool,
    bezier: bool,
}

impl Collector {
    pub fn frames(&self) -> usize {
        self.frames
    }

    pub fn add_line(&mut self, line: &str) {
        let line = line.trim();
        if line.starts_with("{ \"key_frame\"") {
            self.frames += 1;
            self.current_has_metadata = false;
            return;
        }
        if self.frames == 0
            || !line.starts_with("{ \"side_data_type\"")
            || !line.contains(SIDE_DATA_TYPE)
        {
            return;
        }
        if self.current_has_metadata {
            self.rejected = true;
            return;
        }
        self.current_has_metadata = true;
        let index = self.hdr10_plus_frames;
        self.hdr10_plus_frames += 1;
        if self.rejected {
            return;
        }
        let scene = serde_json::from_str::<Pairs>(line.trim_end_matches(','))
            .ok()
            .and_then(|pairs| Scene::read(&pairs.0));
        let Some(scene) = scene else {
            self.rejected = true;
            return;
        };
        self.bezier |= scene.bezier.is_some();
        if index > 0 {
            self.scenes.push(',');
        }
        scene.write(&mut self.scenes, index);
    }

    pub fn finish(self) -> Extraction {
        let complete = !self.rejected && self.frames > 0 && self.hdr10_plus_frames == self.frames;
        let profile = if self.bezier { "B" } else { "A" };
        Extraction {
            json: complete.then(|| {
                format!(
                    "{{\"JSONInfo\":{{\"HDR10plusProfile\":\"{profile}\",\"Version\":\"1.0\"}},\"SceneInfo\":[{}]}}",
                    self.scenes
                )
            }),
            frames: self.frames,
            hdr10_plus_frames: self.hdr10_plus_frames,
        }
    }
}

struct Pairs(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Pairs {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Repeated;

        impl<'de> Visitor<'de> for Repeated {
            type Value = Pairs;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Pairs, A::Error> {
                let mut pairs = Vec::new();
                while let Some(pair) = map.next_entry()? {
                    pairs.push(pair);
                }
                Ok(Pairs(pairs))
            }
        }

        deserializer.deserialize_map(Repeated)
    }
}

struct Bezier {
    knee: (i32, i32),
    anchors: Vec<i32>,
}

struct Scene {
    luminance: i32,
    average: i32,
    max_scl: Vec<i32>,
    distribution_index: Vec<i32>,
    distribution_values: Vec<i32>,
    bezier: Option<Bezier>,
}

impl Scene {
    fn read(pairs: &[(String, Value)]) -> Option<Self> {
        let (mut windows, mut luminance, mut average) = (None, None, None);
        let (mut knee_x, mut knee_y) = (None, None);
        let (mut bezier_count, mut percentile_count) = (None, None);
        let (mut max_scl, mut anchors) = (Vec::new(), Vec::new());
        let (mut distribution_index, mut distribution_values) = (Vec::new(), Vec::new());
        for (name, value) in pairs {
            match name.as_str() {
                "side_data_type" | "application version" => {}
                "num_windows" => windows = integer(value),
                "targeted_system_display_maximum_luminance" => luminance = scaled(value, 1),
                "maxscl" => max_scl.push(scaled(value, 100_000)?),
                "average_maxrgb" => average = scaled(value, 100_000),
                "num_distribution_maxrgb_percentiles" => percentile_count = integer(value),
                "distribution_maxrgb_percentage" => distribution_index.push(integer(value)?),
                "distribution_maxrgb_percentile" => {
                    distribution_values.push(scaled(value, 100_000)?);
                }
                "fraction_bright_pixels" => {
                    scaled(value, 1000).filter(|v| *v == 0)?;
                }
                "knee_point_x" => knee_x = scaled(value, 4095),
                "knee_point_y" => knee_y = scaled(value, 4095),
                "num_bezier_curve_anchors" => bezier_count = integer(value),
                "bezier_curve_anchors" => anchors.push(scaled(value, 1023)?),
                _ => return None,
            }
        }
        let count = usize::try_from(percentile_count?).ok()?;
        if windows != Some(1)
            || max_scl.len() != 3
            || distribution_index.len() != count
            || distribution_values.len() != count
        {
            return None;
        }
        let bezier = match bezier_count.filter(|c| *c > 0) {
            None => None,
            Some(count) if usize::try_from(count) == Ok(anchors.len()) => Some(Bezier {
                knee: (knee_x?, knee_y?),
                anchors,
            }),
            Some(_) => return None,
        };
        Some(Self {
            luminance: luminance?,
            average: average?,
            max_scl,
            distribution_index,
            distribution_values,
            bezier,
        })
    }

    fn write(&self, out: &mut String, index: usize) {
        out.push('{');
        if let Some(b) = &self.bezier {
            let _ = write!(
                out,
                "\"BezierCurveData\":{{\"Anchors\":[{}],\"KneePointX\":{},\"KneePointY\":{}}},",
                join(&b.anchors),
                b.knee.0,
                b.knee.1
            );
        }
        let _ = write!(
            out,
            "\"LuminanceParameters\":{{\"AverageRGB\":{},\"LuminanceDistributions\":{{\"DistributionIndex\":[{}],\"DistributionValues\":[{}]}},\"MaxScl\":[{}]}},\"NumberOfWindows\":1,\"TargetedSystemDisplayMaximumLuminance\":{},\"SceneFrameIndex\":{index},\"SceneId\":0,\"SequenceFrameIndex\":{index}}}",
            self.average,
            join(&self.distribution_index),
            join(&self.distribution_values),
            join(&self.max_scl),
            self.luminance,
        );
    }
}

fn join(values: &[i32]) -> String {
    values
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn integer(value: &Value) -> Option<i32> {
    value.as_i64().and_then(|v| i32::try_from(v).ok())
}

fn scaled(value: &Value, denominator: i64) -> Option<i32> {
    if value.is_number() {
        return i32::try_from(i64::from(integer(value)?) * denominator).ok();
    }
    let (num, den) = value.as_str()?.split_once('/')?;
    let num: i64 = num.trim().parse().ok()?;
    let den = den.trim().parse::<i64>().ok().filter(|d| *d > 0)?;
    if den == denominator {
        return i32::try_from(num).ok();
    }
    Some(yuvarla_uzak(num as f64 * denominator as f64 / den as f64, 0) as i32)
}
