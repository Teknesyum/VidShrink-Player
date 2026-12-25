use crate::system_reduced_motion;
use crate::yay::{Yay, YayAyarlari};

#[derive(Debug, Clone)]
pub struct InspectorDrawer {
    open: bool,
    min_width: f32,
    max_width: f32,
    target_width: f32,
    spring: Yay,
}

impl InspectorDrawer {
    pub fn new(target_width: f32, initially_open: bool) -> Self {
        Self::with_bounds(target_width, 0.0, target_width.max(0.0), initially_open)
    }

    pub fn with_bounds(
        target_width: f32,
        min_width: f32,
        max_width: f32,
        initially_open: bool,
    ) -> Self {
        let initial = if initially_open { 1.0 } else { 0.0 };
        let reduced = system_reduced_motion();
        Self {
            open: initially_open,
            min_width: min_width.max(0.0),
            max_width: max_width.max(min_width.max(0.0)),
            target_width: target_width.clamp(min_width.max(0.0), max_width.max(min_width.max(0.0))),
            spring: Yay::new(YayAyarlari::HAREKET, initial).with_reduced_motion(reduced),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.spring.set_indirgenmis_hareket(reduced);
    }

    pub fn toggle(&mut self) -> bool {
        self.set_open(!self.open);
        self.open
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.spring.hedef_ver(if open { 1.0 } else { 0.0 });
    }

    pub fn tick(&mut self, dt_secs: f64) -> f32 {
        self.spring.ilerle(dt_secs);
        self.width()
    }

    pub fn progress(&self) -> f32 {
        (self.spring.deger() as f32).clamp(0.0, 1.0)
    }

    pub fn width(&self) -> f32 {
        let p = self.progress();
        if p <= 0.0 {
            0.0
        } else {
            (self.target_width * p).clamp(self.min_width, self.max_width)
        }
    }

    pub fn is_animating(&self) -> bool {
        !self.spring.oturdu_mu()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_and_closes_with_normalized_spring() {
        let mut drawer = InspectorDrawer::with_bounds(340.0, 0.0, 420.0, false);
        drawer.set_reduced_motion(false);
        assert_eq!(drawer.progress(), 0.0);
        assert_eq!(drawer.width(), 0.0);
        drawer.set_open(true);
        let mid = drawer.tick(0.05);
        assert!(
            mid > 0.0 && mid < 340.0,
            "expected mid-flight width, got {mid}"
        );
        assert!(drawer.progress() > 0.0 && drawer.progress() < 1.0);
        drawer.set_open(false);
        for _ in 0..100 {
            drawer.tick(0.016);
        }
        assert!(drawer.width() < 1.0);
    }

    #[test]
    fn reduced_motion_snaps_immediately() {
        let mut drawer = InspectorDrawer::new(340.0, false);
        drawer.set_reduced_motion(true);
        drawer.set_open(true);
        assert_eq!(drawer.width(), 340.0);
        assert!(!drawer.is_animating());
    }
}
