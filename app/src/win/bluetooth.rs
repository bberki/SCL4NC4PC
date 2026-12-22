//! Finding the paired headsets and watching their Bluetooth connection.

use std::time::{Duration, Instant};

use macaddr::MacAddr6;
use tokio::sync::watch;
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};

use crate::model::Model;
use crate::select::Headset;

pub(crate) fn mac_from_u64(addr: u64) -> MacAddr6 {
    let b = addr.to_be_bytes();
    MacAddr6::new(b[2], b[3], b[4], b[5], b[6], b[7])
}

/// A paired headset and the Windows object that knows its connection state.
struct Paired {
    model: Model,
    mac: MacAddr6,
    device: BluetoothDevice,
}

impl Paired {
    fn now(&self) -> Headset {
        Headset {
            model: self.model,
            mac: self.mac,
            connected: self
                .device
                .ConnectionStatus()
                .is_ok_and(|s| s == BluetoothConnectionStatus::Connected),
        }
    }
}

/// The Windows-paired Bluetooth devices we support. Blocking (WinRT `join`).
fn find_paired() -> anyhow::Result<Vec<Paired>> {
    let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
    let mut found = Vec::new();
    for info in DeviceInformation::FindAllAsyncAqsFilter(&selector)?.join()? {
        let Some(model) = Model::from_name(&info.Name()?.to_string_lossy()) else {
            continue;
        };
        let device = BluetoothDevice::FromIdAsync(&info.Id()?)?.join()?;
        found.push(Paired {
            model,
            mac: mac_from_u64(device.BluetoothAddress()?),
            device,
        });
    }
    Ok(found)
}

/// How often to look for newly paired headsets: often while there is none.
const SCAN_NONE: Duration = Duration::from_secs(5);
const SCAN_SOME: Duration = Duration::from_secs(30);

/// Reports the paired headsets and whether Windows has them connected. The first scan is done on
/// return (blocking); then a background thread checks once a second and stops when the receiver
/// is dropped. A failed or empty scan keeps the known headsets: Windows lists none while
/// Bluetooth is off.
pub fn watch_headsets() -> anyhow::Result<watch::Receiver<Vec<Headset>>> {
    let scan = || {
        find_paired().unwrap_or_else(|e| {
            eprintln!("find paired: {e}");
            Vec::new()
        })
    };
    let state = |paired: &[Paired]| paired.iter().map(Paired::now).collect::<Vec<_>>();
    let mut paired = scan();
    let (tx, rx) = watch::channel(state(&paired));
    std::thread::Builder::new()
        .name("bt-watch".into())
        .spawn(move || {
            super::com_init();
            let mut scanned = Instant::now();
            while !tx.is_closed() {
                std::thread::sleep(Duration::from_secs(1));
                let every = if paired.is_empty() {
                    SCAN_NONE
                } else {
                    SCAN_SOME
                };
                if scanned.elapsed() >= every {
                    let found = scan();
                    if !found.is_empty() {
                        paired = found;
                    }
                    scanned = Instant::now();
                }
                tx.send_if_modified(|v| {
                    let now = state(&paired);
                    let changed = *v != now;
                    *v = now;
                    changed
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
    fn mac_from_bluetooth_address() {
        assert_eq!(
            mac_from_u64(0xE8EECCABBBFC).to_string(),
            "E8:EE:CC:AB:BB:FC"
        );
    }
}
