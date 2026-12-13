//! Listening modes in the order the flyout shows them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListeningMode {
    NoiseCanceling,
    Normal,
    Transparency,
}

impl ListeningMode {
    const ORDER: [ListeningMode; 3] = [Self::NoiseCanceling, Self::Normal, Self::Transparency];

    /// From the library's `AmbientSoundMode` variant name.
    pub fn from_lib(value: &str) -> Option<Self> {
        Self::ORDER.into_iter().find(|m| m.as_lib() == value)
    }

    pub fn as_lib(self) -> &'static str {
        match self {
            Self::NoiseCanceling => "NoiseCanceling",
            Self::Normal => "Normal",
            Self::Transparency => "Transparency",
        }
    }

    /// Position in the flyout's mode selector.
    pub fn index(self) -> i32 {
        Self::ORDER.iter().position(|m| *m == self).unwrap() as i32
    }

    pub fn from_index(index: i32) -> Option<Self> {
        usize::try_from(index)
            .ok()
            .and_then(|i| Self::ORDER.get(i).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_round_trips() {
        for m in [
            ListeningMode::NoiseCanceling,
            ListeningMode::Normal,
            ListeningMode::Transparency,
        ] {
            assert_eq!(ListeningMode::from_lib(m.as_lib()), Some(m));
            assert_eq!(ListeningMode::from_index(m.index()), Some(m));
        }
        assert_eq!(ListeningMode::Normal.index(), 1);
    }

    #[test]
    fn mode_rejects_unknown() {
        assert_eq!(ListeningMode::from_lib("Adaptive"), None);
        assert_eq!(ListeningMode::from_index(3), None);
    }
}
