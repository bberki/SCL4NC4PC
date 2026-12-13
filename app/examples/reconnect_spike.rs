//! Throwaway spike: ask the Bluetooth audio driver to reconnect Liberty 4 NC.
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::*;

fn main() -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let col = en.EnumAudioEndpoints(eRender, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
        for i in 0..col.GetCount()? {
            let dev = col.Item(i)?;
            let Ok(store) = dev.OpenPropertyStore(STGM_READ) else {
                continue;
            };
            let Ok(name) = store
                .GetValue(&PKEY_Device_FriendlyName)
                .map(|v| v.to_string())
            else {
                continue;
            };
            let state = dev.GetState()?;
            println!("endpoint {i}: {name:?} state={state:?}");
            if !name.to_lowercase().contains("liberty 4 nc") {
                continue;
            }
            let r = (|| -> windows::core::Result<()> {
                let topo: IDeviceTopology = dev.Activate(CLSCTX_ALL, None)?;
                let conn = topo.GetConnector(0)?;
                let other = conn.GetConnectedTo()?;
                let part: IPart = windows::core::Interface::cast(&other)?;
                println!("  got IPart");
                let filter_topo = part.GetTopologyObject()?;
                let filter_id = filter_topo.GetDeviceId()?;
                println!(
                    "  filter device id: {}",
                    filter_id.to_string().unwrap_or_default()
                );
                let filter_dev = en.GetDevice(windows::core::PCWSTR(filter_id.0))?;
                let ks: IKsControl = filter_dev.Activate(CLSCTX_ALL, None)?;
                println!("  got IKsControl");
                let mut prop = KSIDENTIFIER::default();
                prop.Anonymous.Anonymous = KSIDENTIFIER_0_0 {
                    Set: KSPROPSETID_BtAudio,
                    Id: if std::env::args().any(|a| a == "disconnect") {
                        KSPROPERTY_ONESHOT_DISCONNECT.0 as u32
                    } else {
                        KSPROPERTY_ONESHOT_RECONNECT.0 as u32
                    },
                    Flags: KSPROPERTY_TYPE_GET,
                };
                let mut ret = 0u32;
                ks.KsProperty(
                    &prop,
                    std::mem::size_of::<KSIDENTIFIER>() as u32,
                    std::ptr::null_mut(),
                    0,
                    &mut ret,
                )?;
                Ok(())
            })();
            println!("  reconnect request: {r:?}");
        }
    }
    Ok(())
}
