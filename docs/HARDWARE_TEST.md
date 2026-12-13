# Hardware test checklist

For the human with the devices. Run once per device (Ear (2), then Headphone (1)).

## Setup

1. Pair the device in Windows Settings -> Bluetooth & devices. Keep it connected as audio, then disconnect it from the phone.
2. Build or download `earshot.exe`. Run from a terminal: `earshot.exe --debug` (or set `EARSHOT_DEBUG=1`).
3. Click the tray icon. Within ~30 s the popup should show the device name instead of "No device".
4. Debug log: `%LOCALAPPDATA%\earshot\earshot-debug.log`. One line per frame, `TX`/`RX` hex bytes, plus connection notes. It restarts on each run and truncates at ~1 MB. Attach it to any bug report. Privacy: the log includes your device's Bluetooth name (often your own name) and raw frames, so redact it before sharing.

## Checks (both devices unless noted)

| # | Action | Expected |
|---|---|---|
| 1 | Open popup | Name and firmware shown; model-correct layout (Ear (2): L / R / Case; Headphone (1): single battery) |
| 2 | Compare battery to the phone app | Percentages within a few points; charging shown when on charger / in case |
| 3 | Change noise control in the popup | Sound changes; popup shows the accepted mode afterwards (it re-reads) |
| 4 | Change mode on the device (button / phone app) | Popup updates within a few seconds (notification) |
| 5 | Change EQ preset | Audible change; popup keeps the chosen preset |
| 6 | Headphone (1): toggle Ear detection | Pause/resume on taking off the headset matches the checkbox. If it is inverted, note it (write polarity unverified) |
| 7 | Ear (2): Low latency checkbox | Only appears if the device answered the read. Note whether it appears and whether it works |
| 8 | Switch the device off / out of range | Popup shows "No device (...)", then reconnects on its own within ~30 s of it returning |
| 9 | Close the app while connected | No crash; device audio unaffected |

## Reporting

Per row: pass / fail, and for failures the debug log from step 4. Rows 3, 6 and 7 settle the open protocol questions in `docs/PROTOCOL.md`.
