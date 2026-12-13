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
