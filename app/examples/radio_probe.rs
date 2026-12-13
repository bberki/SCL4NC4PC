//! Prints the Bluetooth radio state for 20 s (toggle Bluetooth while it runs).
fn main() -> anyhow::Result<()> {
    let mut rx = liberty4nc_tray::win::bluetooth::watch_radio()?;
    println!("radio on: {}", *rx.borrow_and_update());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            while rx.changed().await.is_ok() {
                println!("radio on: {}", *rx.borrow_and_update());
            }
        })
        .await;
    });
    Ok(())
}
