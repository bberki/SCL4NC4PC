//! Volume of the headset's audio output (Windows Core Audio).

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};

use crate::model::Model;

pub(crate) fn percent_from_scalar(scalar: f32) -> u8 {
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u8
}

pub(crate) fn scalar_from_percent(percent: u8) -> f32 {
    f32::from(percent.min(100)) / 100.0
}

/// Master volume of the active headset output. Holds a COM pointer: use it on one thread.
pub struct EndpointVolume {
    inner: IAudioEndpointVolume,
}

/// The ACTIVE render endpoint named like `model`, if any.
pub fn find_endpoint(model: Model) -> anyhow::Result<Option<EndpointVolume>> {
    super::com_init();
    // SAFETY: COM calls on an initialized thread; interfaces are released by their Drop impls.
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let col = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..col.GetCount()? {
            let dev = col.Item(i)?;
            let name = dev
                .OpenPropertyStore(STGM_READ)?
                .GetValue(&PKEY_Device_FriendlyName)?
                .to_string();
            if model.matches(&name) {
                return Ok(Some(EndpointVolume {
                    inner: dev.Activate(CLSCTX_ALL, None)?,
                }));
            }
        }
    }
    Ok(None)
}

impl EndpointVolume {
    pub fn get(&self) -> anyhow::Result<u8> {
        // SAFETY: valid interface pointer owned by self.
        Ok(percent_from_scalar(unsafe {
            self.inner.GetMasterVolumeLevelScalar()?
        }))
    }

    pub fn set(&self, percent: u8) -> anyhow::Result<()> {
        // SAFETY: valid interface pointer owned by self; null event context.
        unsafe {
            self.inner
                .SetMasterVolumeLevelScalar(scalar_from_percent(percent), std::ptr::null())?
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_conversion() {
        assert_eq!(percent_from_scalar(0.45), 45);
        assert_eq!(percent_from_scalar(0.999), 100);
        assert_eq!(percent_from_scalar(1.2), 100);
        assert!((scalar_from_percent(45) - 0.45).abs() < 1e-6);
        assert_eq!(scalar_from_percent(150), 1.0);
    }
}
