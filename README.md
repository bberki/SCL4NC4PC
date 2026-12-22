# Liberty 4 NC Tray

A small Windows 11 tray app for the **Soundcore Liberty 4 NC** earbuds, with early support for the
**Q30 / Life Q30** headphones (not yet tested on the real device). One click on the
notification-area icon opens a Quick Settings–style flyout with the things you change every day:
listening mode, volume and battery.

<p align="center">
  <img src="docs/images/flyout-dark.png" alt="Flyout: listening mode, volume and battery" width="400">
</p>

Built on [OpenSCQ30](https://github.com/Oppzippy/OpenSCQ30)'s Rust library, which speaks the
earbuds' protocol.

## Features

- **Listening mode**: Noise Cancelling, Normal and Transparency in one segmented control.
- **Volume**: drives the earbuds' own Windows audio endpoint, even when another device is the
  default output.
- **Battery**: left, right and case levels in the footer, with charging state; the earbuds' levels in
  the tray tooltip too.
- **Low-battery notifications** at 20% and 0%.
- **Two headsets**: with both paired, the app follows the one Windows has connected. The Q30 shows a
  single battery.
- **Connect button**: when the earbuds are paired but not connected, one click asks Windows to
  reconnect them.
- **Follows Windows**: light/dark theme, accent color, rounded corners and the "animation effects"
  setting.
- **More settings**: hands the connection to the OpenSCQ30 GUI for the full set of options (EQ,
  touch controls, …) and takes it back when that window closes.
- **Pause connection**: lets go of the earbuds so the phone app can connect, then Resume.
- **Clear status**: shows when Bluetooth is off, when a bud is in the closed case, and when the
  connection is paused.
- **Icons that match the headset**: headphones for the Q30; for the Liberty 4 NC, two earbuds above
  their case in the tray and next to the volume slider. A bud that is not connected is
  faded; the whole icon is faded when there is no connection.
- **Start with Windows**: on by default, toggle it from the tray menu. Only one copy runs; starting
  it again opens the flyout.
- **Copilot key opens Claude**: the Copilot key launches Claude instead of Copilot (toggle in the
  tray menu; needs the Claude app). Not caught while an app running as administrator is focused.

## Screenshots

| Light theme | One bud in the closed case |
| :---: | :---: |
| <img src="docs/images/flyout-light.png" alt="Flyout in the light theme" width="360"> | <img src="docs/images/state-in-case.png" alt="Left bud shown as disconnected" width="360"> |
| **Not connected** | **Bluetooth is off** |
| <img src="docs/images/state-not-connected.png" alt="Not connected with a Connect button" width="360"> | <img src="docs/images/state-bluetooth-off.png" alt="Bluetooth is off" width="360"> |
| **Connection paused** | |
| <img src="docs/images/state-paused.png" alt="Connection paused with a Resume button" width="360"> | |

## Requirements

- Windows 10 or 11 (64-bit)
- Liberty 4 NC (A3947) or Q30 / Life Q30 (A3028) paired in **Settings → Bluetooth & devices**

## Install

Download `liberty4nc-tray.exe` from the releases page and run it, or build it yourself (below).
`liberty4nc-tray-no-copilot-key.exe` is the same app without the "Copilot key opens Claude" option.
To use **More settings**, put `openscq30-gui.exe` from
[OpenSCQ30's releases](https://github.com/Oppzippy/OpenSCQ30/releases) in the same folder.

## Build

Needs [Rust](https://rustup.rs) (stable, 2024 edition) and the MSVC build tools.

```powershell
git clone --recurse-submodules https://github.com/bberki/SCL4NC4PC.git
cd SCL4NC4PC
cargo build --manifest-path app/Cargo.toml --release
```

The exe is at `app\target\release\liberty4nc-tray.exe`. Run it with `--demo` to see the flyout with
sample data and no earbuds (`--light`, `--state <n>`, `--in-case`, `--charging` and `--q30` pick what it shows).
Add `--no-default-features` to build without the Copilot key option.

```powershell
cargo test --manifest-path app/Cargo.toml
```

## How it works

| Part | Where |
| --- | --- |
| Earbud protocol (battery, listening mode) | `openscq30-lib` (git submodule, unmodified) |
| Connection state machine | `app/src/controller.rs`, `app/src/state.rs` |
| Supported models, choosing between them | `app/src/model.rs`, `app/src/select.rs` |
| Flyout UI ([Slint](https://slint.dev)) | `app/ui/flyout.slint`, `app/src/flyout_window.rs` |
| Tray icon and menu | `app/src/tray.rs` |
| Windows services: Bluetooth, volume, theme, toast, autostart | `app/src/win/` |

The Connect button sends the Bluetooth audio driver's one-shot reconnect request
(`KSPROPERTY_ONESHOT_RECONNECT`) to the earbuds' audio endpoint, the same thing the Windows
Bluetooth settings page does. See `app/README.md` for the notes behind it.

Only one program can hold the earbuds' data connection at a time (this includes the Soundcore phone
app). Use **Pause connection** before connecting from your phone, and **More settings** to open the
OpenSCQ30 GUI, which does the handover for you.

## Credits

- [OpenSCQ30](https://github.com/Oppzippy/OpenSCQ30) by Oppzippy: the protocol library this app is
  built on.
- [Slint](https://slint.dev), [tray-icon](https://github.com/tauri-apps/tray-icon) and
  [windows-rs](https://github.com/microsoft/windows-rs).

## Disclaimer

This is an unofficial project. It is not affiliated with, endorsed by or supported by Anker or
Soundcore. "Soundcore" and "Liberty" are trademarks of their owners.

## License

[GPL-3.0](LICENSE), the same license as OpenSCQ30.
