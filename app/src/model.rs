//! The supported headsets and everything that differs between them.

use openscq30_lib::DeviceModel;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    #[default]
    Liberty4Nc,
    /// Soundcore Q30 / Life Q30: over-ear, one battery.
    Q30,
}

impl Model {
    pub const ALL: [Model; 2] = [Self::Liberty4Nc, Self::Q30];

    /// Name in our own texts.
    pub fn name(self) -> &'static str {
        match self {
            Self::Liberty4Nc => "Liberty 4 NC",
            Self::Q30 => "Q30",
        }
    }

    /// Whether a Windows name (Bluetooth device or audio endpoint) belongs to this model.
    pub fn matches(self, windows_name: &str) -> bool {
        let name = windows_name.to_lowercase();
        match self {
            Self::Liberty4Nc => name.contains("liberty 4 nc"),
            // As a whole word: the Q30i is another product. The brand keeps other makers' "Q30" out.
            Self::Q30 => {
                (name.contains("soundcore") || name.contains("life q30"))
                    && name
                        .split(|c: char| !c.is_alphanumeric())
                        .any(|word| word == "q30")
            }
        }
    }

    pub fn from_name(windows_name: &str) -> Option<Model> {
        Self::ALL.into_iter().find(|m| m.matches(windows_name))
    }

    /// Over-ear headphones with one battery, not two earbuds and a case.
    pub fn over_ear(self) -> bool {
        self == Self::Q30
    }

    pub fn lib_model(self) -> DeviceModel {
        match self {
            Self::Liberty4Nc => DeviceModel::SoundcoreA3947,
            Self::Q30 => DeviceModel::SoundcoreA3028,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liberty_names() {
        for n in [
            "soundcore Liberty 4 NC",
            "LIBERTY 4 NC",
            "Kulaklıklar (soundcore Liberty 4 NC)",
        ] {
            assert_eq!(Model::from_name(n), Some(Model::Liberty4Nc), "{n}");
        }
    }

    #[test]
    fn q30_names() {
        for n in [
            "Soundcore Life Q30",
            "soundcore Q30",
            "Life Q30",
            "Headphones (Soundcore Life Q30)",
        ] {
            assert_eq!(Model::from_name(n), Some(Model::Q30), "{n}");
        }
    }

    #[test]
    fn other_devices_do_not_match() {
        for n in [
            "Liberty 4",
            "soundcore Q30i",
            "Soundcore Life Q35",
            "Acme Q30",
            "Speakers (Realtek(R) Audio)",
            "",
        ] {
            assert_eq!(Model::from_name(n), None, "{n}");
        }
    }
}
