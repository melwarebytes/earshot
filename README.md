# budbar

A small Windows tray app for controlling Bluetooth earbuds and headphones (noise control, equalizer, battery) from a popup in the corner of the screen. Written in Rust with egui.

Intended to work with Nothing Ear (2) and Nothing Headphone (1). Status: early skeleton, UI placeholder only; the Bluetooth protocol is not implemented yet.

## Build

    cargo build --release

The executable is `target/release/budbar.exe`.

## Disclaimer

budbar is an independent, clean-room project. It is not affiliated with, endorsed by or sponsored by Nothing Technology Limited. Product names are used only to describe compatibility and belong to their owners.
