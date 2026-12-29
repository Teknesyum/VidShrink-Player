use std::collections::{BTreeSet, HashMap};

use super::clip::Range;
use super::{
    ClipEffects, ClipSpeed, ClipTransition, EditAudioClip, EditAudioKind, EditClip, EditError,
    EditFrame, EditMusic, EditTrack, EditTrackState, TextLayer, VideoLayer, ramp, scene_split,
};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EditState {
    pub clips: Vec<EditClip>,
    pub texts: Vec<TextLayer>,
    pub frame: EditFrame,
    pub music: Option<EditMusic>,
    pub layers: Vec<VideoLayer>,
    pub audio: Vec<EditAudioClip>,
}

#[derive(Debug, Clone, Default)]
pub struct EditTimeline {
    state: EditState,
    source_duration: Option<i64>,
    extra_sources: Vec<i64>,
    tracks: [EditTrackState; 4],
    undo: Vec<EditState>,
    redo: Vec<EditState>,
}

struct Cut {
    boundary: usize,
    split: bool,
}

impl EditState {
    fn checked(mut self) -> Result<Self, EditError> {
        self.frame = self.frame.normalized();
        self.layers.iter().try_for_each(VideoLayer::validate)?;
        self.texts.iter().try_for_each(TextLayer::validate)?;
        Ok(self)
    }
}

impl EditTimeline {
    pub fn new(
        state: EditState,
        source_duration: Option<i64>,
        extra_sources: Vec<i64>,
    ) -> Result<Self, EditError> {
        if source_duration
            .iter()
            .chain(&extra_sources)
            .any(|d| *d <= 0)
        {
            return Err(EditError::Duration);
        }
        Ok(Self {
            state: state.checked()?,
            source_duration,
            extra_sources,
            ..Self::default()
        })
    }

    pub fn from_source(duration: i64) -> Result<Self, EditError> {
        let clip = EditClip::new(0, duration, ClipSpeed::NORMAL, false)?;
        let state = EditState {
            clips: vec![clip],
            ..EditState::default()
        };
        Self::new(state, Some(duration), Vec::new())
    }

    pub fn state(&self) -> &EditState {
        &self.state
    }

    pub fn clips(&self) -> &[EditClip] {
        &self.state.clips
    }

    pub fn texts(&self) -> &[TextLayer] {
        &self.state.texts
    }

    pub fn layers(&self) -> &[VideoLayer] {
        &self.state.layers
    }

    pub fn audio_clips(&self) -> &[EditAudioClip] {
        &self.state.audio
    }

    pub fn music(&self) -> Option<&EditMusic> {
        self.state.music.as_ref()
    }

    pub fn frame(&self) -> EditFrame {
        self.state.frame
    }

    pub fn source_duration(&self) -> Option<i64> {
        self.source_duration
    }

    pub fn extra_sources(&self) -> &[i64] {
        &self.extra_sources
    }

    pub fn duration_of(&self, source: usize) -> Option<i64> {
        match source.checked_sub(1) {
            None => self.source_duration,
            Some(extra) => self.extra_sources.get(extra).copied(),
        }
    }

    pub fn duration(&self) -> i64 {
        length(&self.state.clips)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.state, before));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(after) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.state, after));
        true
    }

    pub fn restore(&mut self, state: EditState) -> Result<bool, EditError> {
        let state = state.checked()?;
        Ok(self.replace(state))
    }

    pub fn add_source(&mut self, duration: i64) -> Result<usize, EditError> {
        let mut clip = source_clip(duration)?;
        self.extra_sources.push(duration);
        clip.source = self.extra_sources.len();
        self.edit(|s| s.clips.push(clip));
        Ok(self.extra_sources.len())
    }

    pub fn insert_source(&mut self, duration: i64, at: i64) -> Result<usize, EditError> {
        if duration <= 0 {
            return Err(EditError::Duration);
        }
        self.check_time(at)?;
        self.extra_sources.push(duration);
        self.place_source(self.extra_sources.len(), at, false)?
            .ok_or(EditError::Duration)
    }

    pub fn append_sources(
        &mut self,
        durations: &[i64],
        transition: Option<ClipTransition>,
        join_previous: bool,
        music: Option<EditMusic>,
    ) -> Result<usize, EditError> {
        if durations.is_empty() {
            return Err(EditError::NoSources);
        }
        let clips = durations
            .iter()
            .map(|d| source_clip(*d))
            .collect::<Result<Vec<_>, _>>()?;
        let first = self.state.clips.len();
        let source = self.extra_sources.len() + 1;
        self.extra_sources.extend(durations);
        self.edit(|s| {
            for (i, mut clip) in clips.into_iter().enumerate() {
                clip.source = source + i;
                clip.transition = transition.filter(|_| i > 0 || (join_previous && first > 0));
                s.clips.push(clip);
            }
            if music.is_some() {
                s.music = music;
            }
        });
        Ok(first)
    }

    pub fn clip_start(&self, index: usize) -> Result<i64, EditError> {
        self.state
            .clips
            .get(..index)
            .map(length)
            .ok_or(EditError::Index)
    }

    pub fn to_source(&self, time: i64) -> Result<i64, EditError> {
        let index = self.clip_index_at(time).ok_or(EditError::Time)?;
        self.state.clips[index].to_source(time - self.clip_start(index)?)
    }

    pub fn to_timeline(&self, source: i64, source_index: usize) -> Option<i64> {
        self.starts()
            .find(|(_, c)| c.source == source_index && c.contains(source))
            .and_then(|(start, c)| Some(start + c.to_offset(source).ok()?))
    }

    pub fn clip_index_at(&self, time: i64) -> Option<usize> {
        if time < 0 {
            return None;
        }
        self.starts()
            .position(|(start, c)| time < start + c.timeline_length())
    }

    pub fn split(&mut self, time: i64) -> Result<bool, EditError> {
        self.check_time(time)?;
        let mut clips = self.state.clips.clone();
        let split = split_clips(&mut clips, time).split;
        if split {
            self.set_clips(clips);
        }
        Ok(split)
    }

    pub fn delete(&mut self, index: usize) -> Result<(), EditError> {
        self.delete_many(&[index]).map(|_| ())
    }

    pub fn delete_many(&mut self, indices: &[usize]) -> Result<bool, EditError> {
        Ok(!self.cut(indices)?.is_empty())
    }

    pub fn move_clip(&mut self, from: usize, to: usize) -> Result<bool, EditError> {
        self.check_index(from)?;
        self.check_index(to)?;
        if from == to {
            return Ok(false);
        }
        let members = self.with_groups(&[from])?;
        let rest: Vec<usize> = (0..self.state.clips.len())
            .filter(|i| members.binary_search(i).is_err())
            .collect();
        let place = members.partition_point(|i| *i < from);
        let at = to.saturating_sub(place).min(rest.len());
        let order: Vec<usize> = rest[..at]
            .iter()
            .chain(&members)
            .chain(&rest[at..])
            .copied()
            .collect();
        if order.is_sorted() {
            return Ok(false);
        }
        let clips = order.iter().map(|i| self.state.clips[*i].clone()).collect();
        self.set_clips(clips);
        Ok(true)
    }

    pub fn with_groups(&self, indices: &[usize]) -> Result<Vec<usize>, EditError> {
        let mut members = self.checked(indices)?;
        let groups: BTreeSet<i32> = members
            .iter()
            .filter_map(|i| self.state.clips[*i].group)
            .collect();
        members.extend(
            self.state
                .clips
                .iter()
                .enumerate()
                .filter(|(_, c)| c.group.is_some_and(|g| groups.contains(&g)))
                .map(|(i, _)| i),
        );
        Ok(members.into_iter().collect())
    }

    pub fn group(&mut self, indices: &[usize]) -> Result<bool, EditError> {
        let members = self.with_groups(indices)?;
        let same = members.first().is_some_and(|first| {
            let group = self.state.clips[*first].group;
            group.is_some() && members.iter().all(|i| self.state.clips[*i].group == group)
        });
        if members.len() < 2 || same {
            return Ok(false);
        }
        let group = self.next_group();
        self.change_clips(&members, |c| c.group = Some(group))
    }

    pub fn ungroup(&mut self, indices: &[usize]) -> Result<bool, EditError> {
        let members = self.with_groups(indices)?;
        self.change_clips(&members, |c| c.group = None)
    }

    pub fn copy(&self, indices: &[usize]) -> Result<Vec<EditClip>, EditError> {
        Ok(self
            .with_groups(indices)?
            .into_iter()
            .map(|i| self.state.clips[i].clone())
            .collect())
    }

    pub fn cut(&mut self, indices: &[usize]) -> Result<Vec<EditClip>, EditError> {
        let members = self.with_groups(indices)?;
        if members.is_empty() {
            return Ok(Vec::new());
        }
        let (mut taken, mut kept) = (Vec::new(), Vec::new());
        for (i, clip) in self.state.clips.iter().enumerate() {
            let side = if members.binary_search(&i).is_ok() {
                &mut taken
            } else {
                &mut kept
            };
            side.push(clip.clone());
        }
        self.set_clips(kept);
        Ok(taken)
    }

    pub fn paste(&mut self, clips: &[EditClip], at: i64) -> Result<Option<usize>, EditError> {
        self.check_time(at)?;
        if clips.is_empty() || !clips.iter().all(|c| self.fits(c)) {
            return Ok(None);
        }
        let mut next = self.next_group();
        let mut groups = HashMap::new();
        let mut pasted = clips.to_vec();
        for clip in &mut pasted {
            if let Some(group) = &mut clip.group {
                *group = *groups.entry(*group).or_insert_with(|| {
                    next += 1;
                    next - 1
                });
            }
        }
        let mut all = self.state.clips.clone();
        let boundary = split_clips(&mut all, at).boundary;
        all.splice(boundary..boundary, pasted);
        self.set_clips(all);
        Ok(Some(boundary))
    }

    pub fn delete_range(&mut self, start: i64, end: i64) -> Result<bool, EditError> {
        if start < 0 || end < start || end > self.duration() {
            return Err(EditError::Range);
        }
        let mut clips = self.state.clips.clone();
        let cut = start < end && cut_range(&mut clips, start, end);
        if cut {
            self.set_clips(clips);
        }
        Ok(cut)
    }

    pub fn place_source(
        &mut self,
        source: usize,
        at: i64,
        overwrite: bool,
    ) -> Result<Option<usize>, EditError> {
        self.check_time(at)?;
        let Some(duration) = self.duration_of(source) else {
            return Ok(None);
        };
        let mut clip = source_clip(duration)?;
        clip.source = source;
        let mut clips = self.state.clips.clone();
        if overwrite {
            let end = (at + duration).min(self.duration());
            if end > at {
                cut_range(&mut clips, at, end);
            }
        }
        let boundary = split_clips(&mut clips, at).boundary;
        clips.insert(boundary, clip);
        self.set_clips(clips);
        Ok(Some(boundary))
    }

    pub fn remove_source(
        &mut self,
        ranges: &[Range],
        source_index: usize,
    ) -> Result<bool, EditError> {
        self.reshape_source(ranges, &[], ClipSpeed::NORMAL, source_index)
    }

    pub fn reshape_source(
        &mut self,
        cuts: &[Range],
        faster: &[Range],
        factor: ClipSpeed,
        source_index: usize,
    ) -> Result<bool, EditError> {
        if cuts
            .iter()
            .chain(faster)
            .any(|(start, end)| *start < 0 || end < start)
        {
            return Err(EditError::Range);
        }
        if factor.hundredths() < ClipSpeed::NORMAL.hundredths() {
            return Err(EditError::Factor);
        }
        let plan: Vec<EditClip> = self
            .state
            .clips
            .iter()
            .flat_map(|c| {
                if c.source == source_index {
                    c.reshape(cuts, faster, factor)
                } else {
                    vec![c.clone()]
                }
            })
            .collect();
        if plan.is_empty() || plan == self.state.clips {
            return Ok(false);
        }
        self.set_clips(plan);
        Ok(true)
    }

    pub fn split_source(
        &mut self,
        boundaries: &[i64],
        min_piece: i64,
        source_index: usize,
    ) -> Result<usize, EditError> {
        let mut plan = Vec::with_capacity(self.state.clips.len());
        for clip in &self.state.clips {
            if clip.source == source_index {
                plan.extend(scene_split::pieces(clip, boundaries, min_piece)?);
            } else {
                plan.push(clip.clone());
            }
        }
        let added = plan.len() - self.state.clips.len();
        if added > 0 {
            self.set_clips(plan);
        }
        Ok(added)
    }

    pub fn source_to_timeline(&self, ranges: &[Range], source_index: usize) -> Vec<Range> {
        let mut found: Vec<Range> = self
            .starts()
            .filter(|(_, c)| c.source == source_index)
            .flat_map(|(start, c)| {
                ranges
                    .iter()
                    .filter_map(move |(from, to)| c.offsets_of(*from, *to))
                    .map(move |(from, to)| (start + from, start + to))
            })
            .filter(|(from, to)| to > from)
            .collect();
        found.sort_unstable();
        let mut merged: Vec<Range> = Vec::with_capacity(found.len());
        for (start, end) in found {
            match merged.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => merged.push((start, end)),
            }
        }
        merged
    }

    pub fn ripple_trim_head(&mut self, time: i64) -> Result<bool, EditError> {
        match self.clip_span(time)? {
            Some((start, _)) if start < time => self.delete_range(start, time),
            _ => Ok(false),
        }
    }

    pub fn ripple_trim_tail(&mut self, time: i64) -> Result<bool, EditError> {
        match self.clip_span(time)? {
            Some((start, end)) if start < time => self.delete_range(time, end),
            _ => Ok(false),
        }
    }

    pub fn trim_edge_range(&self, index: usize, head: bool) -> Result<Range, EditError> {
        self.check_index(index)?;
        let clips = &self.state.clips;
        let clip = &clips[index];
        let neighbor = if head {
            index.checked_sub(1)
        } else {
            Some(index + 1)
        };
        let other = neighbor
            .and_then(|i| clips.get(i))
            .filter(|c| c.source == clip.source);
        let (start, end) = (clip.source_start(), clip.source_end());
        if head != clip.reversed() {
            let min = match other {
                Some(o) if o.source_end() <= start => o.source_end(),
                Some(o) if o.source_start() < end => start,
                _ => 0,
            };
            Ok((min, end - 1))
        } else {
            let limit = self.duration_of(clip.source).unwrap_or(i64::MAX);
            let max = match other {
                Some(o) if o.source_start() >= end => limit.min(o.source_start()),
                Some(o) if o.source_end() > start => end,
                _ => limit,
            };
            Ok((start + 1, max.max(start + 1)))
        }
    }

    pub fn trim_edge(
        &mut self,
        index: usize,
        head: bool,
        source_edge: i64,
    ) -> Result<bool, EditError> {
        let (min, max) = self.trim_edge_range(index, head)?;
        if !(min..=max).contains(&source_edge) {
            return Err(EditError::SourceRange);
        }
        let clip = &self.state.clips[index];
        let after = if head != clip.reversed() {
            clip.with_range(source_edge, clip.source_end())?
        } else {
            clip.with_range(clip.source_start(), source_edge)?
        };
        self.change_clips(&[index], |c| *c = after.clone())
    }

    pub fn edit_points(&self) -> Vec<i64> {
        std::iter::once(0)
            .chain(self.starts().map(|(start, c)| start + c.timeline_length()))
            .collect()
    }

    pub fn set_speed(
        &mut self,
        index: usize,
        speed: ClipSpeed,
        reversed: bool,
    ) -> Result<bool, EditError> {
        self.change_clips(&[index], |c| *c = c.with_motion(speed, reversed))
    }

    pub fn set_speed_all(&mut self, speed: ClipSpeed, reversed: bool) -> bool {
        let mut next = self.state.clone();
        for clip in &mut next.clips {
            *clip = clip.with_motion(speed, reversed);
        }
        self.replace(next)
    }

    pub fn ramp_speed(
        &mut self,
        index: usize,
        from: ClipSpeed,
        to: ClipSpeed,
        slices: usize,
    ) -> Result<bool, EditError> {
        self.check_index(index)?;
        let pieces = ramp::pieces(&self.state.clips[index], from, to, slices);
        if pieces.len() < 2 {
            return Ok(false);
        }
        self.edit(|s| {
            s.clips.splice(index..=index, pieces);
        });
        Ok(true)
    }

    pub fn set_smooth(&mut self, indices: &[usize], smooth: bool) -> Result<bool, EditError> {
        self.change_clips(indices, |c| c.smooth = smooth)
    }

    pub fn set_effects(
        &mut self,
        indices: &[usize],
        change: impl Fn(&ClipEffects) -> ClipEffects,
    ) -> Result<bool, EditError> {
        self.change_clips(indices, |c| {
            let effects = change(&c.effects).normalized();
            c.effects = if effects.is_neutral() {
                ClipEffects::default()
            } else {
                effects
            };
        })
    }

    pub fn set_label(&mut self, indices: &[usize], label: Option<&str>) -> Result<bool, EditError> {
        self.change_clips(indices, |c| c.set_label(label))
    }

    pub fn set_transition(
        &mut self,
        indices: &[usize],
        transition: Option<ClipTransition>,
    ) -> Result<bool, EditError> {
        self.change_clips(indices, |c| c.transition = transition)
    }

    pub fn has_effects(&self) -> bool {
        !self.state.frame.is_source() || self.state.clips.iter().any(|c| !c.effects.is_neutral())
    }

    pub fn has_transitions(&self) -> bool {
        self.state
            .clips
            .iter()
            .skip(1)
            .any(|c| c.transition.is_some())
    }

    pub fn transition_length(&self, index: usize) -> Result<i64, EditError> {
        self.check_index(index)?;
        Ok(self.overlap(index))
    }

    pub fn transition_overlap(&self) -> i64 {
        (0..self.state.clips.len()).map(|i| self.overlap(i)).sum()
    }

    pub fn to_output(&self, time: i64) -> i64 {
        let mut output = time.max(0);
        for (i, (start, _)) in self.starts().enumerate() {
            let overlap = self.overlap(i);
            let into = time - (start - overlap);
            if overlap > 0 && into > 0 {
                output -= if time >= start + overlap {
                    overlap
                } else {
                    into - into / 2
                };
            }
        }
        output.max(0)
    }

    pub fn set_frame(&mut self, frame: EditFrame) -> bool {
        self.change(|s| s.frame = frame.normalized())
    }

    pub fn set_music(&mut self, music: Option<EditMusic>) -> bool {
        self.change(|s| s.music = music)
    }

    pub fn set_layers(&mut self, layers: Vec<VideoLayer>) -> Result<bool, EditError> {
        layers.iter().try_for_each(VideoLayer::validate)?;
        Ok(self.change(|s| s.layers = layers))
    }

    pub fn add_layer(&mut self, layer: VideoLayer) -> Result<usize, EditError> {
        layer.validate()?;
        self.edit(|s| s.layers.push(layer));
        Ok(self.state.layers.len() - 1)
    }

    pub fn update_layer(&mut self, index: usize, layer: VideoLayer) -> Result<bool, EditError> {
        check(&self.state.layers, index)?;
        layer.validate()?;
        Ok(self.change(|s| s.layers[index] = layer))
    }

    pub fn move_layer(&mut self, index: usize, start: i64) -> Result<bool, EditError> {
        let mut layer = check(&self.state.layers, index)?.clone();
        layer.start = start;
        self.update_layer(index, layer)
    }

    pub fn delete_layer(&mut self, index: usize) -> Result<(), EditError> {
        check(&self.state.layers, index)?;
        self.edit(|s| {
            s.layers.remove(index);
        });
        Ok(())
    }

    pub fn add_text(&mut self, text: TextLayer) -> Result<usize, EditError> {
        text.validate()?;
        self.edit(|s| s.texts.push(text));
        Ok(self.state.texts.len() - 1)
    }

    pub fn update_text(&mut self, index: usize, text: TextLayer) -> Result<bool, EditError> {
        check(&self.state.texts, index)?;
        text.validate()?;
        Ok(self.change(|s| s.texts[index] = text))
    }

    pub fn move_text(&mut self, index: usize, start: i64) -> Result<bool, EditError> {
        let text = check(&self.state.texts, index)?.moved_to(start);
        self.update_text(index, text)
    }

    pub fn trim_text(&mut self, index: usize, head: bool, edge: i64) -> Result<bool, EditError> {
        let text = check(&self.state.texts, index)?;
        let text = if head {
            text.trimmed_to(edge, text.end)?
        } else {
            text.trimmed_to(text.start, edge)?
        };
        self.update_text(index, text)
    }

    pub fn delete_text(&mut self, index: usize) -> Result<(), EditError> {
        check(&self.state.texts, index)?;
        self.edit(|s| {
            s.texts.remove(index);
        });
        Ok(())
    }

    pub fn add_audio(&mut self, clip: EditAudioClip) -> usize {
        self.edit(|s| s.audio.push(clip));
        self.state.audio.len() - 1
    }

    pub fn move_audio(&mut self, index: usize, start: i64) -> Result<bool, EditError> {
        let clip = check(&self.state.audio, index)?.moved_to(start)?;
        Ok(self.change(|s| s.audio[index] = clip))
    }

    pub fn trim_audio(&mut self, index: usize, head: bool, edge: i64) -> Result<bool, EditError> {
        let clip = check(&self.state.audio, index)?.trimmed_to(head, edge);
        Ok(self.change(|s| s.audio[index] = clip))
    }

    pub fn set_audio_level(&mut self, index: usize, level_db: f64) -> Result<bool, EditError> {
        let clip = check(&self.state.audio, index)?.with_level(level_db);
        Ok(self.change(|s| s.audio[index] = clip))
    }

    pub fn delete_audio(&mut self, index: usize) -> Result<(), EditError> {
        check(&self.state.audio, index)?;
        self.edit(|s| {
            s.audio.remove(index);
        });
        Ok(())
    }

    pub fn detach_audio(&mut self, index: usize, path: &str) -> Result<bool, EditError> {
        let clip = check(&self.state.clips, index)?;
        if path.trim().is_empty() {
            return Err(EditError::Path);
        }
        if clip.effects.muted || clip.speed() != ClipSpeed::NORMAL || clip.reversed() {
            return Ok(false);
        }
        let duration = self
            .duration_of(clip.source)
            .map_or(clip.source_end(), |d| d.max(clip.source_end()));
        let piece = EditAudioClip::new(
            path,
            duration,
            (clip.source_start(), clip.source_end()),
            self.clip_start(index)?,
            EditAudioClip::clamp_level(clip.effects.volume_db),
            EditAudioKind::Detached,
        )?;
        self.edit(|s| {
            s.clips[index].effects.muted = true;
            s.audio.push(piece);
        });
        Ok(true)
    }

    pub fn track(&self, track: EditTrack) -> EditTrackState {
        self.tracks[track as usize]
    }

    pub fn set_track(&mut self, track: EditTrack, state: EditTrackState) -> bool {
        let next = state.normalized(track);
        let changed = next != self.track(track);
        self.tracks[track as usize] = next;
        changed
    }

    pub fn is_visible(&self, track: EditTrack) -> bool {
        !self.track(track).hidden
    }

    pub fn is_audible(&self, track: EditTrack) -> bool {
        let state = self.track(track);
        track.has_sound() && !state.muted && (state.solo || !self.tracks.iter().any(|t| t.solo))
    }

    pub fn for_export(&self) -> Self {
        let mut state = self.state.clone();
        if !self.is_audible(EditTrack::Video) {
            for clip in &mut state.clips {
                clip.effects.muted = true;
            }
        }
        if !self.is_visible(EditTrack::Text) {
            state.texts.clear();
        }
        if !self.is_audible(EditTrack::Music) {
            state.music = None;
        }
        if !self.is_audible(EditTrack::Audio) {
            state.audio.clear();
        }
        Self {
            state,
            ..Self::default()
        }
    }

    fn starts(&self) -> impl Iterator<Item = (i64, &EditClip)> {
        self.state.clips.iter().scan(0, |at, clip| {
            let start = *at;
            *at += clip.timeline_length();
            Some((start, clip))
        })
    }

    fn overlap(&self, index: usize) -> i64 {
        let clips = &self.state.clips;
        match (index.checked_sub(1), clips[index].transition) {
            (Some(previous), Some(transition)) => {
                let shorter = clips[previous]
                    .timeline_length()
                    .min(clips[index].timeline_length());
                transition.duration().min(shorter / 2)
            }
            _ => 0,
        }
    }

    fn clip_span(&self, time: i64) -> Result<Option<Range>, EditError> {
        self.check_time(time)?;
        Ok(self
            .starts()
            .map(|(start, c)| (start, start + c.timeline_length()))
            .find(|(_, end)| time < *end))
    }

    fn fits(&self, clip: &EditClip) -> bool {
        self.duration_of(clip.source)
            .map_or(clip.source == 0, |d| clip.source_end() <= d)
    }

    fn next_group(&self) -> i32 {
        self.state
            .clips
            .iter()
            .filter_map(|c| c.group)
            .fold(0, i32::max)
            + 1
    }

    fn check_time(&self, time: i64) -> Result<(), EditError> {
        if (0..=self.duration()).contains(&time) {
            Ok(())
        } else {
            Err(EditError::Time)
        }
    }

    fn check_index(&self, index: usize) -> Result<(), EditError> {
        check(&self.state.clips, index).map(|_| ())
    }

    fn checked(&self, indices: &[usize]) -> Result<BTreeSet<usize>, EditError> {
        indices
            .iter()
            .map(|i| self.check_index(*i).map(|()| *i))
            .collect()
    }

    fn change_clips(
        &mut self,
        indices: &[usize],
        change: impl Fn(&mut EditClip),
    ) -> Result<bool, EditError> {
        let order = self.checked(indices)?;
        Ok(self.change(|s| {
            for index in order {
                change(&mut s.clips[index]);
            }
        }))
    }

    fn set_clips(&mut self, clips: Vec<EditClip>) {
        self.edit(|s| s.clips = clips);
    }

    fn change(&mut self, edit: impl FnOnce(&mut EditState)) -> bool {
        let mut next = self.state.clone();
        edit(&mut next);
        self.replace(next)
    }

    fn replace(&mut self, next: EditState) -> bool {
        let changed = next != self.state;
        if changed {
            self.edit(|s| *s = next);
        }
        changed
    }

    fn edit(&mut self, edit: impl FnOnce(&mut EditState)) {
        self.undo.push(self.state.clone());
        self.redo.clear();
        edit(&mut self.state);
    }
}

fn length(clips: &[EditClip]) -> i64 {
    clips.iter().map(EditClip::timeline_length).sum()
}

fn source_clip(duration: i64) -> Result<EditClip, EditError> {
    EditClip::new(0, duration, ClipSpeed::NORMAL, false).map_err(|_| EditError::Duration)
}

fn check<T>(list: &[T], index: usize) -> Result<&T, EditError> {
    list.get(index).ok_or(EditError::Index)
}

fn split_clips(clips: &mut Vec<EditClip>, time: i64) -> Cut {
    let mut start = 0;
    for i in 0..clips.len() {
        let end = start + clips[i].timeline_length();
        if time < end {
            let pieces = (time > start)
                .then(|| clips[i].split_at(time - start))
                .flatten();
            let split = pieces.is_some();
            if let Some((head, tail)) = pieces {
                clips.splice(i..=i, [head, tail]);
            }
            return Cut {
                boundary: i + usize::from(split),
                split,
            };
        }
        start = end;
    }
    Cut {
        boundary: clips.len(),
        split: false,
    }
}

fn cut_range(clips: &mut Vec<EditClip>, start: i64, end: i64) -> bool {
    let before = clips.clone();
    let mut last = split_clips(clips, end).boundary;
    let first = split_clips(clips, start);
    if first.split && first.boundary <= last {
        last += 1;
    }
    if first.boundary >= last {
        *clips = before;
        return false;
    }
    clips.drain(first.boundary..last);
    true
}
