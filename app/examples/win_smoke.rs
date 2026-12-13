//! Prints what the Windows services see. Run with the earbuds connected.
use liberty4nc_tray::win::{bluetooth, theme, toast, volume};

fn main() -> anyhow::Result<()> {
    let paired = bluetooth::find_paired_liberty()?;
    println!("paired: {paired:?}");
    if let Some(p) = &paired {
        let rx = bluetooth::watch_connected(p.mac)?;
        println!("connected = {}", *rx.borrow());
    }
    match volume::find_liberty_endpoint()? {
        Some(ep) => {
            let v = ep.get()?;
            println!("volume = {v}");
            ep.set(v)?;
            println!("volume set back to {}", ep.get()?);
        }
        None => println!("no active Liberty 4 NC endpoint"),
    }
    println!("theme: {:?}", theme::current());
    toast::ensure_registration()?;
    toast::show("Liberty 4 NC battery low", "Left 20%")?;
    println!("toast shown");
    Ok(())
}
