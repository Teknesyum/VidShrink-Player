use std::collections::{HashMap, HashSet};

use crate::edit::export::paths::file_name;
use crate::media::{ImageSequence, MediaInfo};
use crate::metin::upper;

pub const DEFAULT_FPS: f64 = 25.0;
const MAX_DIGITS: usize = 18;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceFrame {
    pub width: i32,
    pub height: i32,
    pub codec: String,
    pub pixel_format: Option<String>,
}

struct Entry<'a> {
    number: i64,
    digits: &'a str,
    file: &'a str,
}

struct Group<'a> {
    folder: &'a str,
    prefix: &'a str,
    suffix: &'a str,
    entries: Vec<Entry<'a>>,
}

fn folder_of(path: &str) -> &str {
    let cut = path.len() - file_name(path).len();
    let whole = &path[..cut];
    let trimmed = whole.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        whole
    } else {
        trimmed
    }
}

fn split(name: &str) -> Option<(&str, &str, &str)> {
    let end = name.rfind(|c: char| c.is_ascii_digit())? + 1;
    let start = name[..end]
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |at| {
            at + name[at..].chars().next().map_or(1, char::len_utf8)
        });
    Some((&name[..start], &name[start..end], &name[end..]))
}

impl Group<'_> {
    fn sequence(mut self) -> Option<ImageSequence> {
        let mut seen = HashSet::new();
        self.entries.retain(|e| seen.insert(e.number));
        self.entries.sort_by_key(|e| e.number);
        let first = self.entries.first()?;
        let width = first.digits.len();
        let padded = first.digits != first.number.to_string();
        let shape = |number: i64| {
            if padded {
                format!("{number:0>width$}")
            } else {
                number.to_string()
            }
        };
        let run = 1 + self
            .entries
            .windows(2)
            .take_while(|w| w[1].number == w[0].number + 1 && w[1].digits == shape(w[1].number))
            .count();
        (run >= 2).then(|| ImageSequence {
            folder: self.folder.to_owned(),
            prefix: self.prefix.to_owned(),
            suffix: self.suffix.to_owned(),
            digits: width as i32,
            padded,
            start_number: first.number,
            count: run as i32,
            files: self.entries[..run]
                .iter()
                .map(|e| e.file.to_owned())
                .collect(),
            skipped: (self.entries.len() - run) as i32,
        })
    }
}

impl ImageSequence {
    pub fn detect(files: &[String]) -> Option<Self> {
        let mut groups: Vec<Group> = Vec::new();
        let mut places = HashMap::new();
        for file in files.iter().filter(|f| Self::is_image(f)) {
            let Some((prefix, digits, suffix)) = split(file_name(file)) else {
                continue;
            };
            if digits.len() > MAX_DIGITS {
                continue;
            }
            let Ok(number) = digits.parse() else { continue };
            let folder = folder_of(file);
            let place = *places.entry((folder, prefix, suffix)).or_insert_with(|| {
                groups.push(Group {
                    folder,
                    prefix,
                    suffix,
                    entries: Vec::new(),
                });
                groups.len() - 1
            });
            groups[place].entries.push(Entry {
                number,
                digits,
                file,
            });
        }
        let units = |text: &str| upper(text).encode_utf16().collect::<Vec<_>>();
        groups.sort_by_cached_key(|g| (units(g.folder), units(g.prefix)));
        groups
            .into_iter()
            .filter_map(Group::sequence)
            .reduce(|best, next| if next.count > best.count { next } else { best })
    }

    pub fn display_name(&self) -> &str {
        let name = self.prefix.trim_end_matches(['_', '-', '.', ' ']);
        if name.is_empty() {
            let folder = file_name(self.folder.trim_end_matches(['/', '\\']));
            if folder.ends_with(':') { "" } else { folder }
        } else {
            name
        }
    }

    pub fn to_media_info(self, frame: &SequenceFrame, fps: f64, size: i64) -> MediaInfo {
        let duration = f64::from(self.count) / fps;
        MediaInfo {
            file_path: std::path::Path::new(&self.folder)
                .join(self.display_name())
                .to_string_lossy()
                .into_owned(),
            file_size_bytes: size,
            duration_seconds: duration,
            width: frame.width,
            height: frame.height,
            fps,
            video_codec: frame.codec.clone(),
            pixel_format: frame.pixel_format.clone(),
            total_bitrate_bps: if duration > 0.0 {
                (size.saturating_mul(8) as f64 / duration) as i64
            } else {
                0
            },
            sequence: Some(self),
            ..MediaInfo::default()
        }
    }
}
