use super::moment::Moment;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeState {
    Checking,
    UpToDate,
    NewVersion,
    Offline,
    Installing,
    Downloading,
    Ready,
}

impl BadgeState {
    pub const fn carries_time(self) -> bool {
        matches!(self, Self::UpToDate | Self::Offline)
    }

    pub fn compose(self, body: &str, now: Moment) -> String {
        if self.carries_time() {
            format!("{body} · {}", now.hour_minute())
        } else {
            body.to_owned()
        }
    }
}
