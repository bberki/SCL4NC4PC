//! Prints what the Windows services see. Run with a headset connected.
use liberty4nc_tray::model::Model;
use liberty4nc_tray::win::{bluetooth, theme, toast, volume};

fn main() -> anyhow::Result<()> {
    println!("paired: {:?}", *bluetooth::watch_headsets()?.borrow());
    for model in Model::ALL {
        match volume::find_endpoint(model)? {
            Some(ep) => {
                let v = ep.get()?;
                println!("{} volume = {v}", model.name());
                ep.set(v)?;
                println!("volume set back to {}", ep.get()?);
            }
            None => println!("no active {} endpoint", model.name()),
        }
    }
    println!("theme: {:?}", theme::current());
    toast::ensure_registration()?;
    toast::show("Liberty 4 NC battery low", "Left 20%")?;
    println!("toast shown");
    Ok(())
}
