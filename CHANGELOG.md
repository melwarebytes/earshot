# Changelog

## 1.0.0

First stable release. It brings the settings page and support for the wider Nothing and CMF range to a release for the first time.

### New
- Settings page for Ear (2) and Headphone (1), verified on both: dual connection, audio codec (AAC or LDAC on Headphone (1), AAC or LHDC on Ear (2)), button and gesture remapping with a reset to defaults, and find my headphones (Headphone (1) only).
- Every Nothing and CMF audio model is recognised, and each one shows only the controls it has. Only Ear (2) and Headphone (1) are tested on hardware. CMF models with Dirac tuning show no equaliser yet, and CMF Speaker S and Speaker M are recognised but not supported.
- Issue template for device reports from owners of untested models.
- `EARSHOT_DEMO` accepts a model id, such as `B181`.

### Changed
- Earshot reads the model id first, then asks only for what that model supports. If the id doesn't arrive, it falls back to the device name after 1.5 s. A later model change asks only for what wasn't sent yet.
- Control actions that only the phone app offers are labelled as such.

### Fixed
- In-ear detection polarity (1 = enabled, confirmed on hardware).
- The model id is read as little-endian.

## 0.1.2

- Recognise every Nothing and CMF audio model with per-model controls.
- Resolve the model before sending requests, block unsupported models and handle model changes.
- Read the model id as little-endian.

## 0.1.1

- Invert in-ear detection polarity (1 = enabled, confirmed on hardware).

## 0.1.0

- First release: battery, noise control and levels, equaliser presets and ear detection for Ear (2) and Headphone (1), from the Windows tray.
