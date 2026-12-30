use super::{Grip, Rect, bottom, rect, right};
use crate::input::Point;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Guide {
    pub vertical: bool,
    pub at: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snap {
    pub point: Point,
    pub x: Option<Guide>,
    pub y: Option<Guide>,
}

pub fn nearest(
    value: i32,
    from: i32,
    to: i32,
    vertical: bool,
    targets: &[Rect],
    threshold: i32,
) -> Option<i32> {
    if threshold <= 0 {
        return None;
    }
    let mut best = None;
    let mut distance = u32::MAX;
    for &target in targets {
        if target.width <= 0 || target.height <= 0 {
            continue;
        }
        let (span_from, span_to, first, second) = if vertical {
            (target.y, bottom(target), target.x, right(target))
        } else {
            (target.x, right(target), target.y, bottom(target))
        };
        if i64::from(to) + i64::from(threshold) < i64::from(span_from)
            || i64::from(from) - i64::from(threshold) > i64::from(span_to)
        {
            continue;
        }
        for line in [first, second] {
            let next_distance = line.abs_diff(value);
            if next_distance <= threshold as u32 && next_distance < distance {
                distance = next_distance;
                best = Some(line);
            }
        }
    }
    best
}

fn axis(
    vertical: bool,
    low: Option<i32>,
    high: Option<i32>,
    span: (i32, i32),
    targets: &[Rect],
    threshold: i32,
) -> (i32, Option<Guide>) {
    let (from, to) = span;
    [low, high]
        .into_iter()
        .flatten()
        .filter_map(|edge| {
            nearest(edge, from, to, vertical, targets, threshold).map(|line| (edge, line))
        })
        .min_by_key(|&(edge, line)| edge.abs_diff(line))
        .map_or((0, None), |(edge, at)| {
            (at.wrapping_sub(edge), Some(Guide { vertical, at }))
        })
}

pub fn drag(
    start: Rect,
    grip: Grip,
    delta: Point,
    targets: &[Rect],
    threshold: i32,
    off: bool,
) -> Snap {
    if off || grip == Grip::None || threshold <= 0 {
        return Snap {
            point: delta,
            x: None,
            y: None,
        };
    }
    let (moves_left, moves_top, moves_right, moves_bottom) = grip.edges();
    let left = start.x.wrapping_add(if moves_left { delta.x } else { 0 });
    let right = right(start).wrapping_add(if moves_right { delta.x } else { 0 });
    let top = start.y.wrapping_add(if moves_top { delta.y } else { 0 });
    let bottom = bottom(start).wrapping_add(if moves_bottom { delta.y } else { 0 });

    let (dx, x) = axis(
        true,
        moves_left.then_some(left),
        moves_right.then_some(right),
        (top.min(bottom), top.max(bottom)),
        targets,
        threshold,
    );
    let (dy, y) = axis(
        false,
        moves_top.then_some(top),
        moves_bottom.then_some(bottom),
        (left.min(right), left.max(right)),
        targets,
        threshold,
    );
    Snap {
        point: Point {
            x: delta.x.wrapping_add(dx),
            y: delta.y.wrapping_add(dy),
        },
        x,
        y,
    }
}

pub fn point(p: Point, targets: &[Rect], threshold: i32, off: bool) -> Snap {
    if off || threshold <= 0 {
        return Snap {
            point: p,
            x: None,
            y: None,
        };
    }
    let x = nearest(p.x, p.y, p.y, true, targets, threshold);
    let y = nearest(p.y, p.x, p.x, false, targets, threshold);
    Snap {
        point: Point {
            x: x.unwrap_or(p.x),
            y: y.unwrap_or(p.y),
        },
        x: x.map(|at| Guide { vertical: true, at }),
        y: y.map(|at| Guide {
            vertical: false,
            at,
        }),
    }
}

pub fn lines(region: Rect, x: Option<Guide>, y: Option<Guide>, thickness: i32) -> Vec<Rect> {
    let size = thickness.max(1);
    let edge =
        |low: i32, high: i32, at: i32| [low, high].into_iter().find(|&side| side.abs_diff(at) <= 1);
    let mut lines = Vec::new();
    if let Some(at) = x.and_then(|guide| edge(region.x, right(region), guide.at)) {
        lines.push(rect(
            at.wrapping_sub(size / 2),
            region.y,
            size,
            region.height,
        ));
    }
    if let Some(at) = y.and_then(|guide| edge(region.y, bottom(region), guide.at)) {
        lines.push(rect(
            region.x,
            at.wrapping_sub(size / 2),
            region.width,
            size,
        ));
    }
    lines
}

pub fn targets(screens: &[Rect], windows: &[Rect]) -> Vec<Rect> {
    screens
        .iter()
        .chain(windows)
        .copied()
        .filter(|r| r.width > 0 && r.height > 0)
        .collect()
}
