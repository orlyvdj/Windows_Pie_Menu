# Windows Pie Menu

Windows Pie Menu is a native Windows app switcher. Hold a shortcut, point toward an app or window, and release to switch. The Desktop is always at six o’clock.

[Download WindowsPie.exe](https://github.com/orlyvdj/Windows_Pie_Menu/releases/latest)

![Windows Pie Menu settings with a live preview of the radial switcher](docs/images/appearance.png)

## Quick start

1. Download `WindowsPie.exe` from the latest release and run it from a location you intend to keep.
2. Hold **Ctrl + Space**, move the pointer toward a target, and release. Move farther outward to see the windows in a group. Press **Esc** or return to the center to cancel.
3. Press **Ctrl + Shift + F10** to open Settings. You can also double-click the tray icon or run the executable again. **Ctrl + Shift + F11** exits Windows Pie.

Windows Pie starts at sign-in by default. To change this, right-click the tray icon and toggle **Start with Windows**. If you move the executable, toggle startup off and on from the new location to update its path.

## Windows and tabs

- Switch between real window thumbnails, with up to eight items per page in each fan. Use the scroll wheel inside a fan to change pages.
- Browser and File Explorer tabs can appear under their window or alongside the windows. The available tabs and favicons depend on what each application exposes.
- Middle-click a tab card to close it and keep the wheel open for more edits. The last tab is protected. Middle-clicking a window thumbnail requests closure of that window.
- Point straight down to show or restore the desktop, like **Win + D**.
- Optionally set **Win + E** to add a tab to an open File Explorer window. Windows Pie opens Explorer normally when it cannot reuse a compatible window.

## Shortcuts and themes

Use **Shortcuts, media and tabs** to record a shortcut directly or pick its modifier and key. The two mouse side buttons are supported. You can also add per-app priority rules and configure two alternative shortcuts for the wheel.

![Shortcut recording, application priority rules and media settings](docs/images/shortcuts.png)

The **Appearance**, **Geometry**, and **Connectors** tabs share a live preview. Adjust transparency, blur, colors, sizes, and the width and opacity of active and inactive connections. Connectors also support an angled gradient. Save named themes and manage them from **Theme → My themes**. The interface uses Spanish or English according to the Windows display language, with English as the fallback.

## Media and volume

Choose a radial fan or a compact media bar. Compatible Windows media sessions expose playback controls, artwork, and a seek bar. Scroll over an app icon to adjust its own volume.

![Radial media controls and playback position in the settings preview](docs/images/radial-player.png)

## System requirements

The release is a portable **x64** executable tested on **Windows 11**. **Windows 10 22H2** has yet to be verified on a running installation. File Explorer tab features require a tab-enabled version of Explorer. Media controls require the player to expose a compatible Windows media session.

## Build from source

Use Rust with the Windows MSVC toolchain and the Windows SDK.

```powershell
cargo build --release --locked
cargo test --release --locked
```

The executable is built at `target/release/windows-pie.exe`. With Windows Pie closed, run `cargo run --release -- --smoke` to check shortcut registration, window composition, and window interactions.

## License

Windows Pie Menu is free and open source under the [GNU General Public License version 3](LICENSE) (GPL-3.0-only).
