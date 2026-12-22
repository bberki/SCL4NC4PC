//! Remembers which headset was used last, for the next start.

use macaddr::MacAddr6;
use windows_registry::CURRENT_USER;

use super::autostart::marker_key;

const VALUE: &str = "LastHeadset";

pub fn load(app_name: &str) -> Option<MacAddr6> {
    CURRENT_USER
        .open(marker_key(app_name))
        .and_then(|k| k.get_string(VALUE))
        .ok()?
        .parse()
        .ok()
}

pub fn save(app_name: &str, mac: MacAddr6) -> anyhow::Result<()> {
    CURRENT_USER
        .create(marker_key(app_name))?
        .set_string(VALUE, mac.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let name = "Liberty4NCTray_TestLastUsed";
        let _ = CURRENT_USER.remove_tree(marker_key(name));
        assert_eq!(load(name), None);
        let mac = MacAddr6::new(0xE8, 0xEE, 0xCC, 0xAB, 0xBB, 0xFC);
        save(name, mac).unwrap();
        assert_eq!(load(name), Some(mac));
        CURRENT_USER.remove_tree(marker_key(name)).unwrap();
    }
}
