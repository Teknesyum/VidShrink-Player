use crate::{
    HostPlatform, RecorderRegion, RecorderRequest, RecorderTargetKind, ScreenBounds,
    WebcamPlacement, WebcamShape,
};
use vidshrink_core::sayi::yuvarla;

pub const WEBCAM_MARGIN: i32 = 16;
pub const MIN_WEBCAM_SIZE: f64 = 0.05;
pub const MAX_WEBCAM_SIZE: f64 = 0.5;
pub const MIN_MASK_SIZE: i32 = 8;

impl ScreenBounds {
    pub fn region(self) -> RecorderRegion {
        RecorderRegion {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }
}

impl RecorderRegion {
    pub(crate) fn even(self) -> Self {
        Self {
            width: self.width - self.width % 2,
            height: self.height - self.height % 2,
            ..self
        }
    }

    pub(crate) fn intersection(self, other: Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self
            .x
            .wrapping_add(self.width)
            .min(other.x.wrapping_add(other.width));
        let bottom = self
            .y
            .wrapping_add(self.height)
            .min(other.y.wrapping_add(other.height));
        (right > x && bottom > y).then(|| Self {
            x,
            y,
            width: right.wrapping_sub(x),
            height: bottom.wrapping_sub(y),
        })
    }

    pub(crate) fn size(self) -> String {
        format!("{}x{}", self.width, self.height)
    }

    pub(crate) fn crop(self) -> String {
        format!("crop={}:{}:{}:{}", self.width, self.height, self.x, self.y)
    }

    pub(crate) fn area(self) -> i64 {
        i64::from(self.width) * i64::from(self.height)
    }
}

pub fn region_for_screen(screens: &[ScreenBounds], index: i32) -> Option<RecorderRegion> {
    screens
        .iter()
        .find(|s| s.index == index)
        .filter(|s| s.width > 1 && s.height > 1)
        .map(|s| s.region().even())
}

pub fn screen_of(screens: &[ScreenBounds], region: RecorderRegion) -> i32 {
    let mut best = (0, 0);
    for s in screens {
        if let Some(overlap) = region.intersection(s.region())
            && overlap.area() > best.0
        {
            best = (overlap.area(), s.index);
        }
    }
    best.1
}

pub fn union(screens: &[ScreenBounds]) -> Option<RecorderRegion> {
    let usable = screens.iter().filter(|s| s.width > 0 && s.height > 0);
    let x = usable.clone().map(|s| s.x).min()?;
    let y = usable.clone().map(|s| s.y).min()?;
    let right = usable.clone().map(|s| s.x.wrapping_add(s.width)).max()?;
    let bottom = usable.map(|s| s.y.wrapping_add(s.height)).max()?;
    (right > x && bottom > y).then(|| RecorderRegion {
        x,
        y,
        width: right.wrapping_sub(x),
        height: bottom.wrapping_sub(y),
    })
}

pub fn screen_capture(screens: &[ScreenBounds], index: i32) -> Option<RecorderRegion> {
    region_for_screen(screens, index).filter(|r| Some(*r) != union(screens))
}

pub fn covered(screens: &[ScreenBounds], region: RecorderRegion) -> bool {
    if region.width <= 0 || region.height <= 0 {
        return false;
    }
    let axis = |start: i32, size: i32, bounds: Vec<(i32, i32)>| {
        let end = start.wrapping_add(size);
        let mut cuts = vec![start, end];
        cuts.extend(
            bounds
                .into_iter()
                .flat_map(|(s, size)| [s, s.wrapping_add(size)])
                .filter(|&v| v > start && v < end),
        );
        cuts.sort_unstable();
        cuts.dedup();
        cuts
    };
    let xs = axis(
        region.x,
        region.width,
        screens.iter().map(|s| (s.x, s.width)).collect(),
    );
    let ys = axis(
        region.y,
        region.height,
        screens.iter().map(|s| (s.y, s.height)).collect(),
    );
    xs.windows(2).all(|x| {
        ys.windows(2).all(|y| {
            let cx = x[0].wrapping_add(x[1].wrapping_sub(x[0]) / 2);
            let cy = y[0].wrapping_add(y[1].wrapping_sub(y[0]) / 2);
            screens.iter().any(|s| {
                cx >= s.x
                    && cx < s.x.wrapping_add(s.width)
                    && cy >= s.y
                    && cy < s.y.wrapping_add(s.height)
            })
        })
    })
}

pub fn capture_area(r: &RecorderRequest) -> Option<RecorderRegion> {
    match r.target {
        RecorderTargetKind::Region => r.region,
        RecorderTargetKind::Window => r.window_region,
        RecorderTargetKind::AudioOnly | RecorderTargetKind::Device => None,
        RecorderTargetKind::Screen if !r.screens.is_empty() => {
            region_for_screen(&r.screens, r.screen_index)
        }
        RecorderTargetKind::Screen if r.screen_index == 0 => r
            .dda_outputs
            .iter()
            .find(|o| o.x == 0 && o.y == 0)
            .map(|o| {
                RecorderRegion {
                    x: o.x,
                    y: o.y,
                    width: o.width,
                    height: o.height,
                }
                .even()
            }),
        RecorderTargetKind::Screen => None,
    }
}

pub fn mac_crop(r: &RecorderRequest) -> Option<RecorderRegion> {
    if r.platform != HostPlatform::MacOs {
        return None;
    }
    match r.target {
        RecorderTargetKind::Window => r.window_region,
        RecorderTargetKind::Region => r.region.map(|mut area| {
            if let Some(screen) = r.screens.iter().find(|s| s.index == r.screen_index) {
                area.x = area.x.wrapping_sub(screen.x);
                area.y = area.y.wrapping_sub(screen.y);
            }
            area
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LogicalRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn window_crop(window: LogicalRect, screen: LogicalRect, scale: f64) -> Option<RecorderRegion> {
    if scale.is_nan() || scale <= 0.0 {
        return None;
    }
    let left = window.x.max(screen.x);
    let top = window.y.max(screen.y);
    let right = (window.x + window.width).min(screen.x + screen.width);
    let bottom = (window.y + window.height).min(screen.y + screen.height);
    if [
        window.x,
        window.y,
        window.width,
        window.height,
        screen.x,
        screen.y,
        screen.width,
        screen.height,
    ]
    .iter()
    .any(|v| v.is_nan())
        || right <= left
        || bottom <= top
    {
        return None;
    }
    let x = yuvarla((left - screen.x) * scale, 0) as i32;
    let y = yuvarla((top - screen.y) * scale, 0) as i32;
    let width = (((right - left) * scale).floor() as i32)
        .min(((screen.width * scale).floor() as i32).wrapping_sub(x));
    let height = (((bottom - top) * scale).floor() as i32)
        .min(((screen.height * scale).floor() as i32).wrapping_sub(y));
    let rect = RecorderRegion {
        x,
        y,
        width,
        height,
    }
    .even();
    (rect.width >= 2 && rect.height >= 2).then_some(rect)
}

pub fn mask_boxes(r: &RecorderRequest) -> Vec<RecorderRegion> {
    if r.target == RecorderTargetKind::Window || r.privacy_masks.is_empty() {
        return Vec::new();
    }
    let Some(area) = capture_area(r).map(RecorderRegion::even) else {
        return Vec::new();
    };
    r.privacy_masks
        .iter()
        .filter_map(|mask| {
            if mask.width <= 0 || mask.height <= 0 {
                return None;
            }
            let (x, width) = mask_span(mask.x.wrapping_sub(area.x), mask.width, area.width)?;
            let (y, height) = mask_span(mask.y.wrapping_sub(area.y), mask.height, area.height)?;
            Some(RecorderRegion {
                x,
                y,
                width,
                height,
            })
        })
        .collect()
}

fn mask_span(start: i32, length: i32, frame: i32) -> Option<(i32, i32)> {
    let mut from = start.max(0);
    let mut to = frame.min(start.wrapping_add(length));
    if frame < 2 || to <= from {
        return None;
    }
    from -= from % 2;
    to = frame.min(to + to % 2);
    let size = frame.min(MIN_MASK_SIZE);
    if to - from < size {
        to = frame.min(from + size);
        from = to - size;
    }
    Some((from, to - from))
}

pub fn webcam_aspect(shape: WebcamShape) -> f64 {
    if shape == WebcamShape::Circle {
        1.0
    } else {
        4.0 / 3.0
    }
}

pub fn webcam_rect(
    area: RecorderRegion,
    place: WebcamPlacement,
    shape: WebcamShape,
) -> RecorderRegion {
    let width = yuvarla(f64::from(area.width) * place.size, 0) as i32;
    let height = yuvarla(f64::from(width) / webcam_aspect(shape), 0) as i32;
    let offset = |dim: i32, size: i32, ratio: f64| {
        WEBCAM_MARGIN
            + yuvarla(
                f64::from((dim - size - 2 * WEBCAM_MARGIN).max(0)) * ratio,
                0,
            ) as i32
    };
    RecorderRegion {
        x: area.x + offset(area.width, width, place.x),
        y: area.y + offset(area.height, height, place.y),
        width,
        height,
    }
}

fn webcam_at(area: RecorderRegion, rect: RecorderRegion, size: f64) -> WebcamPlacement {
    let ratio = |offset: i32, room: i32| {
        if room <= 0 {
            0.0
        } else {
            (f64::from(offset) / f64::from(room)).clamp(0.0, 1.0)
        }
    };
    WebcamPlacement {
        x: ratio(
            rect.x - area.x - WEBCAM_MARGIN,
            area.width - rect.width - 2 * WEBCAM_MARGIN,
        ),
        y: ratio(
            rect.y - area.y - WEBCAM_MARGIN,
            area.height - rect.height - 2 * WEBCAM_MARGIN,
        ),
        size,
    }
}

pub fn webcam_move(
    area: RecorderRegion,
    place: WebcamPlacement,
    shape: WebcamShape,
    dx: i32,
    dy: i32,
) -> WebcamPlacement {
    let mut rect = webcam_rect(area, place, shape);
    rect.x += dx;
    rect.y += dy;
    webcam_at(area, rect, place.size)
}

pub fn webcam_resize(
    area: RecorderRegion,
    place: WebcamPlacement,
    shape: WebcamShape,
    dx: i32,
) -> WebcamPlacement {
    let mut rect = webcam_rect(area, place, shape);
    let size = (f64::from(rect.width + dx) / f64::from(area.width))
        .clamp(MIN_WEBCAM_SIZE, MAX_WEBCAM_SIZE);
    rect.width = yuvarla(f64::from(area.width) * size, 0) as i32;
    rect.height = yuvarla(f64::from(rect.width) / webcam_aspect(shape), 0) as i32;
    webcam_at(area, rect, size)
}
