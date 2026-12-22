//! Shows the low-battery notification the app sends, with sample text.
fn main() -> anyhow::Result<()> {
    use liberty4nc_tray::low_battery::{Alert, Side};
    liberty4nc_tray::win::toast::ensure_registration()?;
    let (title, body) = Alert {
        side: Side::Left,
        percent: 20,
    }
    .text(liberty4nc_tray::model::Model::Liberty4Nc);
    liberty4nc_tray::win::toast::show(&title, &body)?;
    println!("shown: {title} / {body}");
    Ok(())
}
