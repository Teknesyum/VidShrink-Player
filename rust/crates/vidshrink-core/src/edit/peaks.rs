use super::{EditError, TICKS_PER_SECOND};

pub const SAMPLE_RATE: i64 = 8000;
pub const BUCKETS_PER_SECOND: i64 = 100;
pub const SAMPLES_PER_BUCKET: i64 = SAMPLE_RATE / BUCKETS_PER_SECOND;
pub const TICKS_PER_BUCKET: i64 = TICKS_PER_SECOND / BUCKETS_PER_SECOND;
pub const TICKS_PER_SAMPLE: i64 = TICKS_PER_SECOND / SAMPLE_RATE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PeakBucket {
    pub min: i16,
    pub max: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioPeaks {
    buckets: Vec<PeakBucket>,
    sample_count: i64,
}

impl AudioPeaks {
    pub fn from_pcm(samples: &[i16]) -> Self {
        let mut builder = PeakBuilder::default();
        for sample in samples {
            builder.push(*sample);
        }
        builder.build()
    }

    pub fn buckets(&self) -> &[PeakBucket] {
        &self.buckets
    }

    pub fn is_empty(&self) -> bool {
        self.buckets.is_empty()
    }

    pub fn sample_count(&self) -> i64 {
        self.sample_count
    }

    pub fn duration(&self) -> i64 {
        self.sample_count * TICKS_PER_SAMPLE
    }

    pub fn loudest(&self) -> i32 {
        self.buckets
            .iter()
            .flat_map(|b| [b.min, b.max])
            .map(|v| i32::from(v).abs())
            .max()
            .unwrap_or(0)
    }

    pub fn slice(
        &self,
        start: i64,
        end: i64,
        reversed: bool,
        buckets: usize,
    ) -> Result<Vec<PeakBucket>, EditError> {
        if start < 0 {
            return Err(EditError::Start);
        }
        if end <= start || buckets == 0 {
            return Err(EditError::Range);
        }
        let edge = |j: usize| {
            let part = i128::from(end - start) * j as i128 / buckets as i128;
            start + part as i64
        };
        let mut result = vec![PeakBucket::default(); buckets];
        for j in 0..buckets {
            let first = (edge(j) / TICKS_PER_BUCKET) as usize;
            if first >= self.buckets.len() {
                break;
            }
            let last = first
                .max(((edge(j + 1) - 1) / TICKS_PER_BUCKET) as usize)
                .min(self.buckets.len() - 1);
            let merged = self.buckets[first..=last]
                .iter()
                .fold(self.buckets[first], |a, b| PeakBucket {
                    min: a.min.min(b.min),
                    max: a.max.max(b.max),
                });
            result[if reversed { buckets - 1 - j } else { j }] = merged;
        }
        Ok(result)
    }
}

#[derive(Debug, Default)]
pub struct PeakBuilder {
    buckets: Vec<PeakBucket>,
    pending: Option<u8>,
    in_bucket: i64,
    sample_count: i64,
}

impl PeakBuilder {
    pub fn sample_count(&self) -> i64 {
        self.sample_count
    }

    pub fn add_bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            match self.pending.take() {
                Some(low) => self.push(i16::from_le_bytes([low, *byte])),
                None => self.pending = Some(*byte),
            }
        }
    }

    pub fn push(&mut self, sample: i16) {
        match self.buckets.last_mut() {
            Some(bucket) if self.in_bucket > 0 => {
                bucket.min = bucket.min.min(sample);
                bucket.max = bucket.max.max(sample);
            }
            _ => self.buckets.push(PeakBucket {
                min: sample,
                max: sample,
            }),
        }
        self.sample_count += 1;
        self.in_bucket = (self.in_bucket + 1) % SAMPLES_PER_BUCKET;
    }

    pub fn build(self) -> AudioPeaks {
        AudioPeaks {
            buckets: self.buckets,
            sample_count: self.sample_count,
        }
    }
}

pub fn arguments(source: &str) -> [&str; 22] {
    [
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-threads",
        "1",
        "-i",
        source,
        "-map",
        "0:a:0?",
        "-vn",
        "-sn",
        "-dn",
        "-ac",
        "1",
        "-ar",
        "8000",
        "-threads",
        "1",
        "-f",
        "s16le",
        "pipe:1",
    ]
}

pub fn reports_no_audio(standard_error: &str) -> bool {
    let text = standard_error.to_ascii_lowercase();
    text.contains("does not contain any stream") || text.contains("matches no streams")
}
