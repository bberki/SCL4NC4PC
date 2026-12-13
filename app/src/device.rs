//! Talking to the earbuds through openscq30-lib.

use std::path::PathBuf;
use std::sync::Arc;

pub use macaddr::MacAddr6;
use openscq30_lib::{
    DeviceModel, OpenSCQ30Session,
    device::OpenSCQ30Device,
    settings::{Setting, SettingId, Value},
    storage::PairedDevice,
};

use crate::battery::{Batteries, drop_detached_side, parse_charging, parse_level};
use crate::mode::ListeningMode;

pub type Device = Arc<dyn OpenSCQ30Device + Send + Sync>;

/// What the flyout shows about a connected device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub batteries: Batteries,
    pub mode: Option<ListeningMode>,
}

/// The database the OpenSCQ30 GUI and CLI also use.
pub fn db_path() -> PathBuf {
    dirs::config_dir()
        .expect("no config dir")
        .join("openscq30")
        .join("database.sqlite")
}

/// Registers the earbuds with OpenSCQ30 as a Liberty 4 NC, unless already registered.
pub async fn ensure_paired(session: &OpenSCQ30Session, mac: MacAddr6) -> anyhow::Result<()> {
    if session
        .paired_devices()
        .await?
        .iter()
        .any(|d| d.mac_address == mac)
    {
        return Ok(());
    }
    session
        .pair(PairedDevice {
            mac_address: mac,
            model: DeviceModel::SoundcoreA3947,
            is_demo: false,
        })
        .await?;
    Ok(())
}

fn info(dev: &Device, id: SettingId) -> Option<String> {
    match dev.setting(&id)? {
        Setting::Information { value, .. } => Some(value),
        _ => None,
    }
}

pub fn snapshot(dev: &Device) -> Snapshot {
    let level = |id| info(dev, id).as_deref().and_then(parse_level);
    let charging = |id| info(dev, id).as_deref().is_some_and(parse_charging);
    let mode = match dev.setting(&SettingId::AmbientSoundMode) {
        Some(Setting::Select { value, .. }) => ListeningMode::from_lib(&value),
        _ => None,
    };
    let batteries = Batteries {
        left: level(SettingId::BatteryLevelLeft),
        right: level(SettingId::BatteryLevelRight),
        case: level(SettingId::CaseBatteryLevel),
        left_charging: charging(SettingId::IsChargingLeft),
        right_charging: charging(SettingId::IsChargingRight),
    };
    let tws = info(dev, SettingId::TwsStatus);
    let host = info(dev, SettingId::HostDevice);
    Snapshot {
        batteries: drop_detached_side(batteries, tws.as_deref(), host.as_deref()),
        mode,
    }
}

pub async fn set_mode(dev: &Device, mode: ListeningMode) -> anyhow::Result<()> {
    dev.set_setting_values(vec![(
        SettingId::AmbientSoundMode,
        Value::String(mode.as_lib().into()),
    )])
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn demo() -> Device {
        let session = OpenSCQ30Session::new_with_in_memory_db().await.unwrap();
        let mac: MacAddr6 = "00:00:00:00:00:01".parse().unwrap();
        session
            .pair(PairedDevice {
                mac_address: mac,
                model: DeviceModel::SoundcoreA3947,
                is_demo: true,
            })
            .await
            .unwrap();
        session.connect(mac).await.unwrap()
    }

    #[tokio::test]
    async fn snapshot_reads_demo_device() {
        let dev = demo().await;
        let s = snapshot(&dev);
        assert!(s.mode.is_some());
        assert!(s.batteries.left.is_some());
    }

    #[tokio::test]
    async fn set_mode_changes_snapshot() {
        let dev = demo().await;
        for m in [
            ListeningMode::Transparency,
            ListeningMode::Normal,
            ListeningMode::NoiseCanceling,
        ] {
            set_mode(&dev, m).await.unwrap();
            assert_eq!(snapshot(&dev).mode, Some(m));
        }
    }

    #[tokio::test]
    async fn ensure_paired_is_idempotent() {
        let s = OpenSCQ30Session::new_with_in_memory_db().await.unwrap();
        let mac: MacAddr6 = "E8:EE:CC:AB:BB:FC".parse().unwrap();
        ensure_paired(&s, mac).await.unwrap();
        ensure_paired(&s, mac).await.unwrap();
        let paired = s.paired_devices().await.unwrap();
        assert_eq!(paired.len(), 1);
        assert_eq!(paired[0].model, DeviceModel::SoundcoreA3947);
        assert!(!paired[0].is_demo);
    }

    #[test]
    fn db_path_is_shared_with_openscq30() {
        assert!(db_path().ends_with("openscq30/database.sqlite"));
    }
}
