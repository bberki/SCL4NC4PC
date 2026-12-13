//! Finding the paired Liberty 4 NC and watching its Bluetooth connection.

use std::time::Duration;

use macaddr::MacAddr6;
use tokio::sync::watch;
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedEarbuds {
    pub name: String,
    pub mac: MacAddr6,
}

pub fn is_liberty_name(name: &str) -> bool {
    super::names_liberty(name)
}

pub(crate) fn mac_from_u64(addr: u64) -> MacAddr6 {
    let b = addr.to_be_bytes();
    MacAddr6::new(b[2], b[3], b[4], b[5], b[6], b[7])
}

pub(crate) fn mac_to_u64(mac: MacAddr6) -> u64 {
    let mut b = [0u8; 8];
    b[2..].copy_from_slice(mac.as_bytes());
    u64::from_be_bytes(b)
}

/// The first Windows-paired Bluetooth device whose name contains "Liberty 4 NC".
/// Blocking (WinRT `join`): call from a blocking context.
pub fn find_paired_liberty() -> anyhow::Result<Option<PairedEarbuds>> {
    let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
    let devices = DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()?;
    for info in devices {
        let name = info.Name()?.to_string_lossy();
        if !is_liberty_name(&name) {
            continue;
        }
        let device = BluetoothDevice::FromIdAsync(&info.Id()?)?.join()?;
        return Ok(Some(PairedEarbuds {
            name,
            mac: mac_from_u64(device.BluetoothAddress()?),
        }));
    }
    Ok(None)
}

/// Reports whether Windows has the earbuds connected. A background thread checks once a second
/// and stops when the receiver is dropped.
pub fn watch_connected(mac: MacAddr6) -> anyhow::Result<watch::Receiver<bool>> {
    let device = BluetoothDevice::FromBluetoothAddressAsync(mac_to_u64(mac))?.join()?;
    let connected = |d: &BluetoothDevice| {
        d.ConnectionStatus()
            .is_ok_and(|s| s == BluetoothConnectionStatus::Connected)
    };
    let (tx, rx) = watch::channel(connected(&device));
    std::thread::Builder::new()
        .name("bt-watch".into())
        .spawn(move || {
            while !tx.is_closed() {
                std::thread::sleep(Duration::from_secs(1));
                tx.send_if_modified(|v| {
                    let now = connected(&device);
                    std::mem::replace(v, now) != now
                });
            }
        })?;
    Ok(rx)
}

fn bluetooth_radio() -> Option<Radio> {
    let radios = Radio::GetRadiosAsync().ok()?.join().ok()?;
    radios
        .into_iter()
        .find(|r| r.Kind().is_ok_and(|k| k == RadioKind::Bluetooth))
}

/// Reports whether the Bluetooth radio is on. A background thread checks once a second and
/// stops when the receiver is dropped. No Bluetooth radio at all (adapter disabled) reads as off;
/// a failing query reads as on, so a broken API never blocks connecting.
pub fn watch_radio() -> anyhow::Result<watch::Receiver<bool>> {
    let check = |radio: &mut Option<Radio>| -> bool {
        if radio.is_none() {
            *radio = bluetooth_radio();
        }
        match radio {
            Some(r) => r.State().map_or(true, |s| s == RadioState::On),
            None => false,
        }
    };
    let mut radio = bluetooth_radio();
    let (tx, rx) = watch::channel(check(&mut radio));
    std::thread::Builder::new()
        .name("bt-radio".into())
        .spawn(move || {
            while !tx.is_closed() {
                std::thread::sleep(Duration::from_secs(1));
                tx.send_if_modified(|v| {
                    let now = check(&mut radio);
                    std::mem::replace(v, now) != now
                });
            }
        })?;
    Ok(rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liberty_name_matching() {
        assert!(is_liberty_name("soundcore Liberty 4 NC"));
        assert!(is_liberty_name("LIBERTY 4 NC"));
        assert!(!is_liberty_name("Soundcore Life Q30"));
        assert!(!is_liberty_name("Liberty 4"));
    }

    #[test]
    fn mac_from_bluetooth_address() {
        assert_eq!(
            mac_from_u64(0xE8EECCABBBFC).to_string(),
            "E8:EE:CC:AB:BB:FC"
        );
        assert_eq!(
            mac_to_u64("E8:EE:CC:AB:BB:FC".parse().unwrap()),
            0xE8EECCABBBFC
        );
    }
}
