# budbar

A small Windows tray app for controlling Bluetooth earbuds and headphones (noise control, equalizer, battery) from a popup in the corner of the screen. Written in Rust with egui.

Intended to work with Nothing Ear (2) and Nothing Headphone (1). Status: working on real hardware (battery, noise control, equalizer, toggles).

Click the tray icon to open the popup; Escape or clicking elsewhere hides it. Quit from the tray icon's right-click menu. Segoe UI and Georgia are used from Windows when present; nothing is bundled.

![popup](docs/screenshot.png)

Dev aids: `--show` / `BUDBAR_SHOW=1` keeps the popup open, `BUDBAR_DEMO=headphone|buds` shows canned data, `--debug` writes a protocol log.

## Build

    cargo build --release

The executable is `target/release/budbar.exe`.

## Disclaimer

budbar is an independent, clean-room project. It is not affiliated with, endorsed by or sponsored by Nothing Technology Limited. Product names are used only to describe compatibility and belong to their owners.
