pub mod otio;
mod read;
mod write;

use super::export::{ExportMode, tracks::AudioSelection};
use super::{EditError, EditMarker, EditState, EditTimeline, EditTrack, EditTrackState};

pub const CURRENT_VERSION: i32 = 2;
pub const EXTENSION: &str = ".vsproj.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceStamp {
    pub path: String,
    pub size: i64,
    pub modified_utc_ticks: i64,
}

impl SourceStamp {
    pub fn matches(&self, other: &Self) -> bool {
        self.size == other.size && self.modified_utc_ticks == other.modified_utc_ticks
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraSource {
    pub stamp: SourceStamp,
    pub duration: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditProject {
    pub source: SourceStamp,
    pub source_duration: i64,
    pub state: EditState,
    pub export_mode: Option<String>,
    pub extra_sources: Vec<ExtraSource>,
    pub markers: Vec<EditMarker>,
    pub audio_track: AudioSelection,
    pub tracks: [EditTrackState; EditTrack::ALL.len()],
    pub missing_luts: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct EditProjectJob {
    pub sources: Vec<String>,
    pub timeline: EditTimeline,
    pub mode: ExportMode,
    pub audio_track: AudioSelection,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProjectJobError {
    #[error("source is missing or has changed: {0}")]
    Stale(String),
    #[error(transparent)]
    Edit(#[from] EditError),
}

impl EditProject {
    pub fn from_timeline(
        source: SourceStamp,
        timeline: &EditTimeline,
        extra_sources: Vec<SourceStamp>,
    ) -> Result<Self, EditError> {
        if extra_sources.len() != timeline.extra_sources().len() {
            return Err(EditError::SourceStamps);
        }
        let state = timeline.state().clone();
        let source_duration = timeline.source_duration().unwrap_or_else(|| {
            let ends = state.clips.iter().filter(|c| c.source == 0);
            ends.map(|c| c.source_end()).max().unwrap_or(1)
        });
        Ok(Self {
            source,
            source_duration,
            state,
            export_mode: None,
            extra_sources: extra_sources
                .into_iter()
                .zip(timeline.extra_sources())
                .map(|(stamp, duration)| ExtraSource {
                    stamp,
                    duration: *duration,
                })
                .collect(),
            markers: Vec::new(),
            audio_track: AudioSelection::default(),
            tracks: EditTrack::ALL.map(|t| timeline.track(t)),
            missing_luts: Vec::new(),
        })
    }

    pub fn with_markers(mut self, mut markers: Vec<EditMarker>) -> Self {
        markers.sort_by_key(EditMarker::time);
        self.markers = markers;
        self
    }

    pub fn mode(&self) -> ExportMode {
        self.export_mode
            .as_deref()
            .and_then(ExportMode::from_name)
            .unwrap_or(ExportMode::Smart)
    }

    pub fn fits_in(&self, source_duration: i64) -> bool {
        self.state.clips.iter().all(|clip| {
            let limit = match clip.source {
                0 => Some(source_duration),
                n => self.extra_sources.get(n - 1).map(|e| e.duration),
            };
            limit.is_some_and(|limit| clip.source_end() <= limit)
        })
    }

    pub fn apply_tracks(&self, timeline: &mut EditTimeline) {
        for track in EditTrack::ALL {
            timeline.set_track(track, self.tracks[track as usize]);
        }
    }

    pub fn to_job(
        &self,
        stamp_of: impl Fn(&str) -> Option<SourceStamp>,
    ) -> Result<EditProjectJob, ProjectJobError> {
        let stamps =
            || std::iter::once(&self.source).chain(self.extra_sources.iter().map(|e| &e.stamp));
        if let Some(stale) =
            stamps().find(|s| !stamp_of(&s.path).is_some_and(|now| s.matches(&now)))
        {
            return Err(ProjectJobError::Stale(stale.path.clone()));
        }
        if self.state.clips.is_empty() {
            return Err(EditError::EmptyTimeline.into());
        }
        let mut timeline = EditTimeline::new(
            EditState::default(),
            Some(self.source_duration),
            self.extra_sources.iter().map(|e| e.duration).collect(),
        )?;
        timeline.restore(self.state.clone())?;
        self.apply_tracks(&mut timeline);
        Ok(EditProjectJob {
            sources: stamps().map(|s| s.path.clone()).collect(),
            timeline,
            mode: self.mode(),
            audio_track: self.audio_track,
        })
    }
}
