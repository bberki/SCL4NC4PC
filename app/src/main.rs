#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use openscq30_lib::OpenSCQ30Session;

slint::include_modules!();

fn db_path() -> PathBuf {
    dirs::config_dir()
        .expect("no config dir")
        .join("openscq30")
        .join("database.sqlite")
}

fn main() -> anyhow::Result<()> {
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let session = OpenSCQ30Session::new(db_path()).await?;
        for d in session.paired_devices().await? {
            println!("paired: {} {:?}", d.mac_address, d.model);
        }
        anyhow::Ok(())
    })?;
    Flyout::new()?.run()?;
    Ok(())
}
