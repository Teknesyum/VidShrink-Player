use serde::{Deserialize, Serialize};
use vidshrink_core::sayi::yuvarla;

use crate::{RecorderRegion as Rect, RecorderScale as Size, input::Point};

pub mod snap;

pub const MIN_SIDE: i32 = 32;
pub const ASPECTS: [&str; 5] = ["free", "16:9", "4:3", "1:1", "9:16"];
pub const SIZES: [(i32, i32); 5] = [
    (1920, 1080),
    (1280, 720),
    (854, 480),
    (1080, 1080),
    (1080, 1920),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Grip {
    None,
    Move,
    Left,
    Top,
    Right,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub const HANDLES: [Grip; 8] = [
    Grip::TopLeft,
    Grip::Top,
    Grip::TopRight,
    Grip::Right,
    Grip::BottomRight,
    Grip::Bottom,
    Grip::BottomLeft,
    Grip::Left,
];

impl Grip {
    fn edges(self) -> (bool, bool, bool, bool) {
        use Grip::*;
        (
            matches!(self, Move | Left | TopLeft | BottomLeft),
            matches!(self, Move | Top | TopLeft | TopRight),
            matches!(self, Move | Right | TopRight | BottomRight),
            matches!(self, Move | Bottom | BottomLeft | BottomRight),
        )
    }
}

fn right(r: Rect) -> i32 {
    r.x.wrapping_add(r.width)
}
fn bottom(r: Rect) -> i32 {
    r.y.wrapping_add(r.height)
}
fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}
fn between(value: i32, low: i32, high: i32) -> i32 {
    value.min(high).max(low)
}
fn even(value: i32) -> i32 {
    value - value % 2
}
fn rounded(value: f64) -> i32 {
    yuvarla(value, 0) as i32
}

pub fn drag(start: Rect, grip: Grip, delta: Point, ratio: Option<f64>, bounds: Rect) -> Rect {
    if grip == Grip::None {
        return start;
    }
    if grip == Grip::Move {
        return fit(
            rect(
                start.x.wrapping_add(delta.x),
                start.y.wrapping_add(delta.y),
                start.width,
                start.height,
            ),
            bounds,
        );
    }

    let (left_moves, top_moves, right_moves, bottom_moves) = grip.edges();
    let (mut left, mut top, mut right, mut bottom) =
        (start.x, start.y, right(start), bottom(start));
    let max_x = self::right(bounds);
    let max_y = self::bottom(bounds);
    if left_moves {
        left = between(
            left.wrapping_add(delta.x),
            bounds.x,
            right.wrapping_sub(MIN_SIDE),
        );
    }
    if right_moves {
        right = between(
            right.wrapping_add(delta.x),
            left.wrapping_add(MIN_SIDE),
            max_x,
        );
    }
    if top_moves {
        top = between(
            top.wrapping_add(delta.y),
            bounds.y,
            bottom.wrapping_sub(MIN_SIDE),
        );
    }
    if bottom_moves {
        bottom = between(
            bottom.wrapping_add(delta.y),
            top.wrapping_add(MIN_SIDE),
            max_y,
        );
    }

    let horizontal = left_moves || right_moves;
    let vertical = top_moves || bottom_moves;
    let mut width = right.wrapping_sub(left);
    let mut height = bottom.wrapping_sub(top);
    if let Some(ratio) = ratio.filter(|&ratio| ratio > 0.0) {
        let (mut w, mut h) = (f64::from(width), f64::from(height));
        let width_drives = if horizontal && vertical {
            h == 0.0 || w / h > ratio
        } else {
            horizontal
        };
        if width_drives {
            h = w / ratio;
        } else {
            w = h * ratio;
        }

        let room_x = f64::from(if left_moves {
            right.wrapping_sub(bounds.x)
        } else if right_moves {
            max_x.wrapping_sub(left)
        } else {
            bounds.width
        });
        let room_y = f64::from(if top_moves {
            bottom.wrapping_sub(bounds.y)
        } else if bottom_moves {
            max_y.wrapping_sub(top)
        } else {
            bounds.height
        });
        if h > room_y {
            h = room_y;
            w = h * ratio;
        }
        if w > room_x {
            w = room_x;
            h = w / ratio;
        }
        width = rounded(w);
        height = rounded(h);
    }

    let (width, height) = (even(width), even(height));
    let x = if left_moves {
        right.wrapping_sub(width)
    } else if right_moves {
        left
    } else if width == start.width {
        start.x
    } else {
        between(
            rounded(f64::from(start.x) + f64::from(start.width) / 2.0 - f64::from(width) / 2.0),
            bounds.x,
            max_x.wrapping_sub(width),
        )
    };
    let y = if top_moves {
        bottom.wrapping_sub(height)
    } else if bottom_moves {
        top
    } else if height == start.height {
        start.y
    } else {
        between(
            rounded(f64::from(start.y) + f64::from(start.height) / 2.0 - f64::from(height) / 2.0),
            bounds.y,
            max_y.wrapping_sub(height),
        )
    };
    fit(rect(x, y, width, height), bounds)
}

pub fn fit(region: Rect, bounds: Rect) -> Rect {
    if bounds.width <= 0 || bounds.height <= 0 {
        return region;
    }
    let width = region.width.min(even(bounds.width));
    let height = region.height.min(even(bounds.height));
    rect(
        between(region.x, bounds.x, right(bounds).wrapping_sub(width)),
        between(region.y, bounds.y, bottom(bounds).wrapping_sub(height)),
        width,
        height,
    )
}

fn inside(r: Rect, point: Point) -> bool {
    point.x >= r.x && point.x < right(r) && point.y >= r.y && point.y < bottom(r)
}

fn inflate(r: Rect, by: i32) -> Rect {
    let twice = by.wrapping_mul(2);
    rect(
        r.x.wrapping_sub(by),
        r.y.wrapping_sub(by),
        r.width.wrapping_add(twice).max(0),
        r.height.wrapping_add(twice).max(0),
    )
}

pub fn handle_center(r: Rect, grip: Grip) -> Point {
    let (left, top, right_moves, bottom_moves) = grip.edges();
    let x = match (left, right_moves) {
        (true, false) => r.x,
        (false, true) => right(r),
        _ => r.x.wrapping_add(r.width / 2),
    };
    let y = match (top, bottom_moves) {
        (true, false) => r.y,
        (false, true) => bottom(r),
        _ => r.y.wrapping_add(r.height / 2),
    };
    Point { x, y }
}

pub fn handle_rect(r: Rect, grip: Grip, size: i32) -> Rect {
    let c = handle_center(r, grip);
    rect(
        c.x.wrapping_sub(size / 2),
        c.y.wrapping_sub(size / 2),
        size,
        size,
    )
}

pub fn hit(point: Point, region: Rect, band: i32, handle: i32) -> Grip {
    let size = handle.max(band.wrapping_mul(2));
    if let Some(grip) = HANDLES
        .into_iter()
        .find(|&grip| inside(handle_rect(region, grip, size), point))
    {
        return grip;
    }
    let inner = inflate(region, band.wrapping_neg());
    if !inside(inflate(region, band), point) || inside(inner, point) {
        Grip::None
    } else {
        Grip::Move
    }
}

pub fn ring(r: Rect, band: i32) -> Vec<Rect> {
    let width = r.width.wrapping_add(band.wrapping_mul(2));
    let side = r.height.wrapping_sub(band.wrapping_mul(2));
    let x = r.x.wrapping_sub(band);
    let mut parts = vec![
        rect(x, r.y.wrapping_sub(band), width, band.wrapping_mul(2)),
        rect(x, bottom(r).wrapping_sub(band), width, band.wrapping_mul(2)),
    ];
    if side > 0 {
        let y = r.y.wrapping_add(band);
        parts.push(rect(x, y, band.wrapping_mul(2), side));
        parts.push(rect(
            right(r).wrapping_sub(band),
            y,
            band.wrapping_mul(2),
            side,
        ));
    }
    parts
}

pub fn toolbar(r: Rect, bar: Size, gap: i32, screen: Rect) -> Point {
    let above = r.y.wrapping_sub(gap).wrapping_sub(bar.height);
    let below = bottom(r).wrapping_add(gap);
    let y = if above >= screen.y {
        above
    } else if below.wrapping_add(bar.height) <= bottom(screen) {
        below
    } else {
        r.y.wrapping_add(gap)
    };
    Point {
        x: between(r.x, screen.x, right(screen).wrapping_sub(bar.width)),
        y,
    }
}

pub fn screen_of(region: Rect, screens: &[Rect], desktop: Rect) -> Rect {
    let center = handle_center(region, Grip::None);
    if let Some(&screen) = screens.iter().find(|&&screen| inside(screen, center)) {
        return screen;
    }
    let mut best = (0, desktop);
    for &screen in screens {
        let area = region.intersection(screen).map_or(0, Rect::area);
        if area > best.0 {
            best = (area, screen);
        }
    }
    best.1
}

pub fn shape(
    region: Rect,
    band: i32,
    handle: i32,
    toolbar: Rect,
    origin: Point,
    editable: bool,
) -> Vec<Rect> {
    let mut parts = Vec::new();
    if editable {
        parts.extend(ring(region, band));
        parts.extend(
            HANDLES
                .into_iter()
                .map(|grip| handle_rect(region, grip, handle.max(band.wrapping_mul(2)))),
        );
    }
    parts.push(toolbar);
    parts
        .into_iter()
        .filter(|r| r.width > 0 && r.height > 0)
        .map(|r| {
            rect(
                r.x.wrapping_sub(origin.x),
                r.y.wrapping_sub(origin.y),
                r.width,
                r.height,
            )
        })
        .collect()
}

pub fn ratio(aspect: &str) -> Option<f64> {
    let (width, height) = aspect.split_once(':')?;
    let width: i32 = width.trim().parse().ok()?;
    let height: i32 = height.trim().parse().ok()?;
    (width > 0 && height > 0).then(|| f64::from(width) / f64::from(height))
}

pub fn desktop(screens: &[Rect]) -> Rect {
    let Some(&first) = screens.first() else {
        return rect(0, 0, 0, 0);
    };
    let (left, top, right, bottom) = screens.iter().fold(
        (first.x, first.y, right(first), bottom(first)),
        |(l, t, r, b), &screen| {
            (
                l.min(screen.x),
                t.min(screen.y),
                r.max(right(screen)),
                b.max(bottom(screen)),
            )
        },
    );
    rect(
        left,
        top,
        right.wrapping_sub(left),
        bottom.wrapping_sub(top),
    )
}

pub fn from_drag(start: Point, end: Point, ratio: Option<f64>, bounds: Rect) -> Rect {
    let max_x = right(bounds);
    let max_y = bottom(bounds);
    let x0 = between(start.x, bounds.x, max_x);
    let y0 = between(start.y, bounds.y, max_y);
    let x1 = between(end.x, bounds.x, max_x);
    let y1 = between(end.y, bounds.y, max_y);
    let mut width = x1.abs_diff(x0).min(i32::MAX as u32) as i32;
    let mut height = y1.abs_diff(y0).min(i32::MAX as u32) as i32;

    if let Some(ratio) = ratio {
        let room_x = if x1 >= x0 {
            max_x.wrapping_sub(x0)
        } else {
            x0.wrapping_sub(bounds.x)
        };
        let room_y = if y1 >= y0 {
            max_y.wrapping_sub(y0)
        } else {
            y0.wrapping_sub(bounds.y)
        };
        if height == 0 || f64::from(width) / f64::from(height) > ratio {
            height = rounded(f64::from(width) / ratio);
        } else {
            width = rounded(f64::from(height) * ratio);
        }
        if height > room_y {
            height = room_y;
            width = rounded(f64::from(height) * ratio);
        }
        if width > room_x {
            width = room_x;
            height = rounded(f64::from(width) / ratio);
        }
    }

    let (width, height) = (even(width), even(height));
    rect(
        if x1 >= x0 { x0 } else { x0.wrapping_sub(width) },
        if y1 >= y0 {
            y0
        } else {
            y0.wrapping_sub(height)
        },
        width,
        height,
    )
}

pub fn usable(rect: Rect) -> bool {
    rect.width >= 2 && rect.height >= 2
}
