# Earshot

A small Windows tray app for Nothing Ear (2) and Nothing Headphone (1). Click the tray icon and a compact popup opens in the corner of the screen with battery, noise control, equaliser and ear detection. Works on Windows 10 and 11. Written in Rust with egui.

<p align="center">
  <img src="docs/screenshots/headphone.png" width="240" alt="Headphone (1), noise cancelling on">
  <img src="docs/screenshots/earbuds.png" width="240" alt="Ear (2), left, right and case battery">
  <img src="docs/screenshots/anc-off.png" width="240" alt="Headphone (1), noise control off">
  <img src="docs/screenshots/transparency.png" width="240" alt="Ear (2), transparency mode">
  <img src="docs/screenshots/settings-headphone.png" width="240" alt="Headphone (1), settings page">
  <img src="docs/screenshots/settings-earbuds.png" width="240" alt="Ear (2), settings page">
</p>

The screenshots use built-in demo data, not a real device.

Earshot is an independent, clean-room project. It is not affiliated with, endorsed by or sponsored by Nothing Technology Limited. "Nothing", "Ear (2)" and "Headphone (1)" are trademarks of their owners and are used only to describe compatibility.

## Features

- Battery level (per bud and case on earbuds, single value on headphones)
- Noise control: off, transparency, noise cancellation, with levels
- Equaliser presets
- In-ear / ear detection toggle
- Settings page (Ear (2) and Headphone (1)): dual connection, audio codec (AAC / LDAC / LHDC), button and gesture remapping, and find my headphones (Headphone (1) only)
- Runs from the tray, no window in the taskbar, no network access

Status by device:

| Device | Status |
|---|---|
| Headphone (1) | Verified on real hardware: battery, noise control and levels, EQ presets, ear detection, settings page (dual connection, codec, controls, find my headphones) |
| Ear (2) | Verified on real hardware: left, right and case battery, noise control and levels, EQ presets, settings page (dual connection, codec, controls) |

### Other models

These models are recognised and should work, but they have not been tested on hardware: Ear (1), Ear (stick), Ear, Ear (a), Ear (3), Ear (3a), Ear (open), Ear Note, Headphone (1) Pro, Headphone (a), CMF Buds, Buds 2, Buds 2 Plus, Buds 2a, Buds Pro, Buds Pro 2, Buds Neo, Clip Pro, Headphone Pro and Neckband Pro. Each one only shows the controls it has. Models with a different equaliser (the CMF Dirac ones) show no equaliser yet.

CMF Speaker S and Speaker M are recognised but not supported yet, so Earshot sends them nothing.

If you own one of these, please tell us how it went by [opening an issue](https://github.com/melwarebytes/earshot/issues) (there is a device report template) and say whether it works. If something is broken, report it there as a bug. If you can fix it, a pull request is welcome.

## Install

1. Pair your device in Windows Settings > Bluetooth & devices first.
2. Download `earshot-<version>-windows-x64.exe` and its `.sha256` file from the [Releases](https://github.com/melwarebytes/earshot/releases) page.
3. Verify the download. In PowerShell, from the download folder:

   ```powershell
   Get-FileHash .\earshot-v1.0.0-windows-x64.exe -Algorithm SHA256
   Get-Content .\earshot-v1.0.0-windows-x64.exe.sha256
   ```

   The two hashes must match.
4. Run the exe. The binary is not code-signed, so Windows SmartScreen may warn you. Choose **More info** then **Run anyway**.

To start Earshot at login, press `Win+R`, run `shell:startup`, and put a shortcut to the exe in the folder that opens.

## Usage

- Click the tray icon to open the popup. Press Escape or click elsewhere to hide it.
- Right-click the tray icon and choose **Quit** to exit.
- `--debug` (or `EARSHOT_DEBUG=1`) writes a protocol log to `%LOCALAPPDATA%\earshot\earshot-debug.log`, capped at about 1 MB and restarted on each run. It contains raw Bluetooth frames and your device's Bluetooth name, which is often your own name. Redact it before sharing.

## Troubleshooting

The popup shows "No device" when Earshot cannot open a control connection. Check that:

- the headphones or earbuds are switched on and in range;
- they are paired in Windows Bluetooth settings;
- they are not currently connected to your phone. The device accepts one control connection at a time, so disconnect it from the phone first.

It retries on its own, so a device that comes back should reappear within about 30 seconds.

## Build from source

Requires a recent stable Rust toolchain on Windows.

```
cargo build --release --locked
```

The executable is `target/release/earshot.exe`. Developer aids: `--show` or `EARSHOT_SHOW=1` keeps the popup open, and `EARSHOT_DEMO=headphone|buds` (or a model id such as `EARSHOT_DEMO=B181`) shows canned data (add `-off`, `-transparency`, `-low`, `-mid` or `-adaptive` to pick a noise mode). Add `EARSHOT_DEMO_VIEW=settings` to open the settings page.

## Project docs

- [Protocol notes](docs/PROTOCOL.md)
- [Threat model](docs/THREAT_MODEL.md)
- [Security policy](SECURITY.md)
- [Hardware test checklist](docs/HARDWARE_TEST.md)

## License

Earshot is free software under the GNU General Public License, version 3 or later. See [LICENSE](LICENSE).
