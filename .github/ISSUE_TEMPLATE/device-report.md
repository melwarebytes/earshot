---
name: Device report
about: Tell us whether Earshot works with your Nothing or CMF device
title: "Device report: <model>"
labels: device-report
---

**Device model** (for example Ear (1), CMF Buds Pro 2):

**Firmware version** (if you know it):

**Earshot version:**

**Windows version:**

**Which features work?** Tick what works, leave the rest blank.

- [ ] Battery
- [ ] Noise control
- [ ] Equaliser presets
- [ ] Ear detection
- [ ] Low latency

**What doesn't work?** A sentence or two is fine.

**Debug log**

Start Earshot with `--debug`, use the controls that fail, then attach
`%LOCALAPPDATA%\earshot\earshot-debug.log`. The log has raw Bluetooth data and
your device's Bluetooth name, which is often your own name. Please read through
it and remove anything private before you attach it.
