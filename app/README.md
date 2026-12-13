# Liberty 4 NC tray app

Build: `cargo build --manifest-path app/Cargo.toml` (release: add `--release`).

## Spike results

- **Audio reconnect (Task 2): works.** User disconnected the earbuds in Windows settings; one
  `KSPROPERTY_ONESHOT_RECONNECT` request (property set `KSPROPSETID_BtAudio`, id 0) sent to every
  `Liberty 4 NC` render endpoint brought Bluetooth back in ~2 s and the audio endpoint to ACTIVE in ~8 s.
  `IKsControl` must be activated on the *filter* device (`IPart::GetTopologyObject` → `GetDeviceId` →
  `IMMDeviceEnumerator::GetDevice` → `Activate`), not on the `IPart`.
- `KSPROPERTY_ONESHOT_DISCONNECT` is accepted but does nothing on this PC (Intel BT audio offload driver).
  The app doesn't need it.
- There are two `Liberty 4 NC` render endpoints (Intel offload and `BTHENUM` A2DP); which one is active can change
  after a reconnect. Always send the request to all of them and use whichever is ACTIVE for volume.

## Build and run

```powershell
cargo build --manifest-path app/Cargo.toml --release
Copy-Item app\target\release\liberty4nc-tray.exe bin\
bin\liberty4nc-tray.exe
```

`bin\openscq30-gui.exe` next to it enables "More settings". `--demo` shows the flyout with fake data.

## Acceptance (2026-12-13, real Liberty 4 NC, Windows 11, 2560×1440 at 150%)

All items confirmed by the user on the release build:

- Earbuds connected: footer L/R/Case and tooltip — OK
- Mode clicks change the earbuds' mode — OK
- Volume slider drives the earbuds — OK
- Bud in the case shows `—` — OK
- Windows disconnect → `Not connected` + `Connect`; Connect brings them back — OK
- More settings opens OpenSCQ30 GUI; closing it lets the tray app reconnect — OK
- Start with Windows (on by default, Run value points at `bin\`) — OK
- Light/dark theme and accent followed — OK
- Idle: ~0.5% CPU over 10 s; private memory 51 MB (working set 105 MB incl. shared DLLs)
- Low-battery toast: not reached during the test (needs ≤20%)
