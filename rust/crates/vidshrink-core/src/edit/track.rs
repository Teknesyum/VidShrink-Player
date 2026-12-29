#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTrack {
    Video,
    Text,
    Music,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EditTrackState {
    pub muted: bool,
    pub hidden: bool,
    pub locked: bool,
    pub solo: bool,
}

impl EditTrack {
    pub const ALL: [Self; 4] = [Self::Video, Self::Text, Self::Music, Self::Audio];

    pub fn has_sound(self) -> bool {
        self != Self::Text
    }

    pub fn can_hide(self) -> bool {
        self == Self::Text
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Video => "V1",
            Self::Text => "T1",
            Self::Music => "A2",
            Self::Audio => "A3",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }
}

impl EditTrackState {
    pub fn is_default(self) -> bool {
        self == Self::default()
    }

    pub fn normalized(self, track: EditTrack) -> Self {
        Self {
            muted: self.muted && track.has_sound(),
            solo: self.solo && track.has_sound(),
            hidden: self.hidden && track.can_hide(),
            locked: self.locked,
        }
    }
}
