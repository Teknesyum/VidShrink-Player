use super::{ClipSpeed, EditClip, EditError, TICKS_PER_SECOND, number, seconds};

pub const DEFAULT_SLICES: usize = 5;
pub const DEFAULT_FACTOR: i64 = 4;
pub const MIN_SLICE: i64 = TICKS_PER_SECOND / 10;

pub fn speeds(from: ClipSpeed, to: ClipSpeed, count: usize) -> Result<Vec<ClipSpeed>, EditError> {
    if count < 2 {
        return Err(EditError::RampSlices);
    }
    let steps = count as i64 - 1;
    let (from, to) = (from.hundredths(), to.hundredths());
    (0..=steps)
        .map(|i| {
            let scaled = from * steps + (to - from) * i;
            ClipSpeed::from_hundredths((2 * scaled + steps) / (2 * steps)).ok_or(EditError::Speed)
        })
        .collect()
}

pub fn pieces(clip: &EditClip, from: ClipSpeed, to: ClipSpeed, slices: usize) -> Vec<EditClip> {
    let count = slices.min((clip.source_length() / MIN_SLICE) as usize);
    let Ok(speeds) = speeds(from, to, count) else {
        return vec![clip.clone()];
    };
    let edge = |k: usize| clip.source_start() + clip.source_length() * k as i64 / count as i64;
    speeds
        .into_iter()
        .enumerate()
        .map(|(i, speed)| {
            let k = if clip.reversed() { count - 1 - i } else { i };
            let mut piece = clip.cut(edge(k), edge(k + 1)).with_speed(speed);
            if i > 0 {
                piece.effects.fade_in = 0;
                piece.transition = None;
            }
            if i < count - 1 {
                piece.effects.fade_out = 0;
            }
            piece
        })
        .collect()
}

pub fn interpolates(clip: &EditClip) -> bool {
    clip.smooth && clip.speed() < ClipSpeed::NORMAL
}

pub fn smooth_filter(fps: f64, clip: &EditClip) -> String {
    format!(
        "tpad=stop_mode=clone:stop=2,minterpolate=fps={}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1,trim=duration={}",
        number(if fps > 0.0 { fps } else { 30.0 }),
        number(seconds(clip.timeline_length()))
    )
}
