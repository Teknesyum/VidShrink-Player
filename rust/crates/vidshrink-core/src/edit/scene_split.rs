use std::collections::BTreeSet;

use super::{EditClip, EditError, TICKS_PER_SECOND};

pub const MIN_PIECE_SECONDS: f64 = 0.5;
pub const MIN_PIECE_TICKS: i64 = TICKS_PER_SECOND / 2;

pub fn to_ticks(seconds: &[f64]) -> Vec<i64> {
    seconds
        .iter()
        .filter(|s| s.is_finite() && **s > 0.0)
        .map(|s| super::ticks(*s))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub fn accepted(
    clip: &EditClip,
    boundaries: &[i64],
    min_piece: i64,
) -> Result<Vec<i64>, EditError> {
    if min_piece < 1 {
        return Err(EditError::MinPiece);
    }
    let inside: BTreeSet<i64> = boundaries
        .iter()
        .copied()
        .filter(|b| *b > clip.source_start() && *b < clip.source_end())
        .collect();
    let mut last = clip.source_start();
    let mut accepted = Vec::new();
    for boundary in inside {
        if boundary - last < min_piece || clip.source_end() - boundary < min_piece {
            continue;
        }
        accepted.push(boundary);
        last = boundary;
    }
    Ok(accepted)
}

pub fn pieces(
    clip: &EditClip,
    boundaries: &[i64],
    min_piece: i64,
) -> Result<Vec<EditClip>, EditError> {
    let accepted = accepted(clip, boundaries, min_piece)?;
    let mut edges = vec![clip.source_start()];
    edges.extend(&accepted);
    edges.push(clip.source_end());
    let mut ranges: Vec<(i64, i64)> = edges.windows(2).map(|e| (e[0], e[1])).collect();
    if clip.reversed() {
        ranges.reverse();
    }
    let last = ranges.len() - 1;
    Ok(ranges
        .into_iter()
        .enumerate()
        .map(|(i, (start, end))| {
            let mut piece = clip.cut(start, end);
            if i > 0 {
                piece.effects.fade_in = 0;
                piece.transition = None;
            }
            if i < last {
                piece.effects.fade_out = 0;
            }
            piece
        })
        .collect())
}

pub fn plan(
    clips: &[EditClip],
    boundaries: &[i64],
    min_piece: i64,
) -> Result<Vec<EditClip>, EditError> {
    let mut plan = Vec::with_capacity(clips.len());
    for clip in clips {
        plan.extend(pieces(clip, boundaries, min_piece)?);
    }
    Ok(plan)
}
