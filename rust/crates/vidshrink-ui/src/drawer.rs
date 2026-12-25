use crate::yay::{Yay, YayAyarlari};

/// Interruptible spring-driven inspector drawer state.
/// Replaces flat WrapPanel stacks that previously pushed the timeline off-screen.
#[derive(Debug, Clone)]
pub struct InspectorDrawer {
    open: bool,
    target_width: f32,
    spring: Yay,
}

impl InspectorDrawer {
    pub fn new(target_width: f32, initially_open: bool) -> Self {
        let initial = if initially_open {
            target_width as f64
        } else {
            0.0
        };
        Self {
            open: initially_open,
            target_width,
            spring: Yay::new(YayAyarlari::HAREKET, initial),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) -> bool {
        self.set_open(!self.open);
        self.open
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.spring
            .hedef_ver(if open { self.target_width as f64 } else { 0.0 });
    }

    pub fn tick(&mut self, dt_secs: f64) -> f32 {
        self.spring.ilerle(dt_secs) as f32
    }

    pub fn width(&self) -> f32 {
        (self.spring.deger() as f32).max(0.0)
    }

    pub fn is_animating(&self) -> bool {
        !self.spring.oturdu_mu()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_and_closes_smoothly_with_spring() {
        let mut drawer = InspectorDrawer::new(340.0, false);
        assert_eq!(drawer.width(), 0.0);
        drawer.set_open(true);
        let mid = drawer.tick(0.05);
        assert!(
            mid > 0.0 && mid < 340.0,
            "expected mid-flight width, got {mid}"
        );
        drawer.set_open(false);
        for _ in 0..100 {
            drawer.tick(0.016);
        }
        assert!(drawer.width() < 1.0);
    }
}
