# DESIGN.md: Liberty 4 NC Tray Controller

A small Windows tray flyout for Soundcore Liberty 4 NC earbuds. It should look like it belongs to Windows 11 and sit next to the built-in Quick Settings panel. The reference is a screenshot of that Quick Settings flyout (dark mode, accent-blue active tiles, sliders, darker footer bar).

Colors below were estimated from the screenshot. Where Windows exposes a system value (accent color, light/dark theme, Segoe UI), use the system value instead of the hex.

## 1. Visual Theme

- Native, quiet, utilitarian. No branding, no gradients, no shadows inside the panel.
- Dark by default, follows the system theme (light variant in section 9).
- Flat tiles with a thin border. Corners are only slightly rounded (about 4 px), so the look is squarish, not pill-shaped.
- One accent color carries all state: active tiles, slider fill, slider thumb. Everything else is gray.
- Flyout style: opens from the tray icon, anchored to the bottom-right above the taskbar, closes when it loses focus.

## 2. Color Palette (dark)

| Role | Value | Notes |
|---|---|---|
| Panel background | `#202020` | Main area behind tiles and sliders |
| Footer background | `#1B1B1B` | Slightly darker bottom bar |
| Divider | `#383838` | 1 px line between tile grid and sliders |
| Tile (inactive) fill | `#2D2D2D` | |
| Tile (inactive) border | `#3C3C3C` | 1 px |
| Tile (active) fill | system accent, about `#4CC2FF` | Windows dark-mode accent blue |
| Tile (active) icon | `#000000` at about 90% | Dark icon on light accent |
| Tile (active) split divider | accent darkened about 10% | Thin line between main part and chevron part |
| Primary text | `#FFFFFF` | Labels under tiles, footer text |
| Secondary text | `#C5C5C5` | Hints, units |
| Slider track (unfilled) | `#9A9A9A` | |
| Slider fill | system accent | |
| Slider thumb | system accent, dark ring about 2 px | Circle about 20 px with a darker halo |
| Warning (low battery) | `#FCE100` | Use sparingly, only at 20% or below |
| Critical (very low) | `#FF99A4` | 10% or below |

## 3. Typography

- Font: Segoe UI Variable (fallback Segoe UI).
- Tile labels: 12 px, regular, white, centered under the tile, up to two lines.
- Footer text: 12 px, regular.
- Section or sub-flyout titles: 14 px, semibold.
- No bold text inside tiles. Icons carry the meaning.

## 4. Layout

- Panel width: about 360 px. Inner padding: 16 px. Gap between tiles: 8 px horizontally, about 20 px vertically (room for the label).
- Tile grid: 3 columns. Each tile is about 100 x 48 px with the icon centered. The label sits below the tile, outside it.
- Below the grid: 1 px divider, then 16 px padding, then slider rows.
- Slider row: 24 px icon on the left, slider filling the rest, optional chevron or small icon button on the right.
- Footer bar: 48 px high, darker background, battery summary on the left, settings gear on the right.
- Panel corner radius: 8 px outer (Windows 11 flyout), tiles 4 px.

Layout for this app, top to bottom:

```
+------------------------------------------+
| [L 86%]      [R 84%]       [Case 62%]    |  battery tiles (read-only)
|  Left         Right          Case        |
|                                          |
| [ANC]        [Transparency]  [Normal]    |  mode tiles (one active)
|  Noise        Transparency    Normal     |
|  cancelling                              |
|                                          |
| [EQ  >]                                  |  opens a preset list
|  Equalizer                               |
|------------------------------------------|
| (ANC icon)  ------o-----------           |  strength slider (if the device allows)
| (EQ icon)   ----o-------------    >       |
|==========================================|
| [battery icon] 80%                  [gear]|  footer
+------------------------------------------+
```

## 5. Components

**Tile (toggle).** 48 px high, 1 px border, 4 px radius. Inactive: dark gray fill, light icon. Active: accent fill, dark icon, no border. Hover: lighten fill about 6%. Pressed: lighten about 3%. Focus: 2 px white outline plus 1 px dark inner outline.

**Split tile.** Left part toggles, right part (chevron) opens a sub-view. A thin vertical divider separates them, as on the Wi-Fi and Bluetooth tiles in the reference. Use it for the EQ tile (toggle on/off, chevron for presets).

**Battery tile.** Same size as a toggle tile but not clickable. Shows the part (bud, case or headphones) next to its percentage. Charging shows a small bolt. Disconnected shows the faded part next to a faded "-%". Below 20% the percentage turns warning yellow, below 10% critical.

**Slider.** 4 px track, accent fill, round thumb about 20 px with a darker ring. The thumb grows slightly on hover. Value shown only while dragging (small tooltip).

**Footer.** Darker bar. Left: battery icon and the summary percentage (lowest of the connected parts, or the earbuds average). Right: gear icon button that opens the app settings.

**Sub-view (preset list).** Replaces the tile grid inside the same panel. Back arrow plus title at the top, a flat list of options with a radio indicator, accent-colored for the selected one.

**Notifications.** Use native Windows toast notifications for low battery (20% and 10%). Do not draw custom toasts.

## 6. Depth and Motion

- No drop shadows on tiles or sliders. Only the flyout itself has the standard Windows shadow.
- Panel open: short slide-up and fade, about 150 ms. Tile state change: 100 ms fill transition. Respect the Windows "reduce animations" setting.

## 7. Do

- Use the system accent color and theme so the panel matches the user's Windows.
- Keep exactly one accent color on screen.
- Keep labels short (one or two words) and under the tile.
- Make every control reachable by keyboard (Tab, arrows, Space, Enter, Esc to close).
- Show a clear "Not connected" state with the tiles dimmed when the earbuds are not connected.

## 8. Don't

- No pill-shaped or heavily rounded buttons. Radius stays at 4 px.
- No gradients, glows, or custom illustrations of the earbuds.
- No extra colors for modes (each mode is just active or inactive).
- No text inside active tiles except what the reference shows (icon only).
- Do not add features outside the list in section 4 without asking.

## 9. Light Theme

| Role | Value |
|---|---|
| Panel background | `#F3F3F3` |
| Footer background | `#EBEBEB` |
| Divider | `#D6D6D6` |
| Tile (inactive) fill | `#FBFBFB` |
| Tile (inactive) border | `#E0E0E0` |
| Tile (active) fill | system accent (light-mode, about `#005FB8`) |
| Tile (active) icon | `#FFFFFF` |
| Primary text | `#1A1A1A` |
| Slider track (unfilled) | `#8A8A8A` |

## 10. Agent Prompt Guide

Quick reference:

- Panel `#202020`, footer `#1B1B1B`, tiles `#2D2D2D` with `#3C3C3C` border, accent `#4CC2FF` (use system accent).
- Segoe UI Variable, 12 px labels, 4 px tile radius, 8 px panel radius, 360 px wide.

Example prompts:

- "Build the tray flyout following DESIGN.md: three battery tiles, three mode tiles, one EQ split tile, one slider row, and the footer."
- "Add the Not connected state: dim all tiles, disable the sliders, and show 'Not connected' in the footer."
- "Implement the light theme from section 9 and switch automatically with the Windows theme."

Reference image: the Windows 11 Quick Settings flyout screenshot provided by the user (kept outside this file). If a value here conflicts with the screenshot, the screenshot wins.
