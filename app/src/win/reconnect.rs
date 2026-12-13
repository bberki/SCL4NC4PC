//! Asks the Bluetooth audio driver to reconnect the earbuds (see README, Task 2 spike).

use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::{
    DEVICE_STATE, DEVICE_STATEMASK_ALL, IDeviceTopology, IMMDevice, IMMDeviceEnumerator, IPart,
    MMDeviceEnumerator, eRender,
};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, KSIDENTIFIER, KSIDENTIFIER_0_0, KSPROPERTY_ONESHOT_RECONNECT, KSPROPERTY_TYPE_GET,
    KSPROPSETID_BtAudio,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::core::{Interface, PCWSTR};

/// Sends a reconnect request to every render endpoint (any state) whose name contains
/// `name_contains`. Returns true if at least one request was accepted.
pub fn request_audio_reconnect(name_contains: &str) -> anyhow::Result<bool> {
    super::com_init();
    let needle = name_contains.to_lowercase();
    let mut sent = false;
    // SAFETY: COM calls on an initialized thread; interfaces are released by their Drop impls.
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let col = en.EnumAudioEndpoints(eRender, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
        for i in 0..col.GetCount()? {
            let dev = col.Item(i)?;
            let Ok(store) = dev.OpenPropertyStore(STGM_READ) else {
                continue;
            };
            let Ok(name) = store.GetValue(&PKEY_Device_FriendlyName) else {
                continue;
            };
            if !name.to_string().to_lowercase().contains(&needle) {
                continue;
            }
            sent |= send_reconnect(&en, &dev).is_ok();
        }
    }
    Ok(sent)
}

/// IKsControl lives on the Bluetooth audio *filter* device the endpoint's connector leads to.
unsafe fn send_reconnect(en: &IMMDeviceEnumerator, dev: &IMMDevice) -> windows::core::Result<()> {
    // SAFETY: caller guarantees COM is initialized; all pointers come from COM.
    unsafe {
        let topo: IDeviceTopology = dev.Activate(CLSCTX_ALL, None)?;
        let part: IPart = topo.GetConnector(0)?.GetConnectedTo()?.cast()?;
        let filter_id = part.GetTopologyObject()?.GetDeviceId()?;
        let ks: IKsControl = en
            .GetDevice(PCWSTR(filter_id.0))?
            .Activate(CLSCTX_ALL, None)?;
        let mut prop = KSIDENTIFIER::default();
        prop.Anonymous.Anonymous = KSIDENTIFIER_0_0 {
            Set: KSPROPSETID_BtAudio,
            Id: KSPROPERTY_ONESHOT_RECONNECT.0 as u32,
            Flags: KSPROPERTY_TYPE_GET,
        };
        let mut returned = 0u32;
        ks.KsProperty(
            &prop,
            size_of::<KSIDENTIFIER>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
        )
    }
}
