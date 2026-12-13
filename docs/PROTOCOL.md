# Wire protocol (clean-room notes)

Written from independent analysis of the on-air behaviour of the supported devices. The implementation is `src/protocol.rs` (pure logic) and `src/bt.rs` (Windows transport).

Confidence tags: **O** observed, **I** inferred, **U** unknown / unverified on hardware.

## Transport

- Classic Bluetooth RFCOMM (serial port profile). Service UUID `AEAC4A03-DFF5-498F-843A-34487CF133EB`. **O**
- Windows: `RfcommServiceId::FromUuid` -> `RfcommDeviceService::GetDeviceSelector` -> `DeviceInformation::FindAllAsync` -> `StreamSocket::ConnectAsync`. Devices must already be paired.
- One Headphone (1) config flag suggests a GATT-over-BR/EDR variant. Not used here; if RFCOMM does not work on Headphone (1) this is the first suspect. **U**

## Frame layout

All multi-byte integers are little-endian.

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | start byte `0x55` |
| 1 | 2 | control. We send `0x0160`; devices send `0x0160` or `0x0320`. Bit 5 (`0x20`) is the CRC flag and is required. |
| 3 | 2 | command id |
| 5 | 2 | payload length |
| 7 | 1 | FSN (frame sequence number) |
| 8 | n | payload |
| 8+n | 2 | CRC-16/MODBUS over bytes `0 .. 8+n` |

- CRC-16/MODBUS: init `0xFFFF`, reflected polynomial `0xA001`, no final XOR. Check value of `"123456789"` is `0x4B37`. **O**
- FSN counts 1..=255 and wraps to 1. **O**
- Example, battery read with FSN 1: `55 60 01 07 C0 00 00 01 <crc lo> <crc hi>`.
- Receiver rules (ours): resync on the next `0x55` after garbage; frames with a bad CRC are dropped (one byte skipped, then resync); payload length above 4096 is rejected as a false header; a frame without the CRC flag (control bit 5 clear) is not treated as a header: one byte is skipped and the decoder resyncs. Whether the device itself checks CRC is **U**.

## Command ids

Reads and writes are requests (bit 15 set). A response carries the same id with bit 15 cleared (`0xC007` -> `0x4007`); the decoder ignores bit 15 so both match one table. **O** for the read ids below, **I** for the response form of writes (`0xF0xx` -> `0x70xx` acknowledgement, which we ignore; we re-read instead).

Unsolicited notifications: `0xE001` battery, `0xE003` noise control (payload `[1, mode, 0]`, same mode codes as the write). Device-initiated frames use control `0x0320` and FSN 0 (`0xFF` for the one below). Writes are acknowledged with `0x70xx` (`0xF00F` -> `0x700F` payload `[0]`; `0xF004` / `0xF010` -> empty payload); we ignore the acks and re-read. One more frame was seen, `0x4002` with payload `01 06 00` (twice per session, FSN `0xFF`); meaning unknown, ignored. **O**

| Feature | Read | Write | Payload | Tag |
|---|---|---|---|---|
| Model id | `0xC01C` | - | response bytes shown as upper-case hex, e.g. `B1 55` -> `B155` | I (from app analysis, not yet seen on the wire) |
| Colour id | `0xC00C` | - | one byte (`09` on the Headphone (1)). Not a model id; ignored | O |
| Firmware | `0xC042` | - | response is a UTF-8 string (`1.0.1.81`) | O |
| Battery | `0xC007` | - | response / `0xE001`: `[count] ([id, value])*`. id 2 = left, 3 = right, 4 = case, 6 or 7 = single (headset). value bit 7 = charging, bits 0-6 = percent (0-100). Headphone (1): `01 06 3C` = single unit, 60% | O |
| Noise control | `0xC01E` | `0xF00F` | write `[1, mode, 0]`. mode: 1 high, 2 mid, 3 low, 4 adaptive, 5 off, 7 transparency. Read reply: `[1, mode, 0, 2, last_nc, 0]`, mode in byte 1; the second triple (id 2) is the last-used noise-cancelling level (1 to 4) and does not change when switching to off or transparency. `0xE003` carries only the first triple | O |
| EQ preset | `0xC01F` | `0xF010` | write `[preset]`; response byte 0. 0 balanced, 1 voice, 2 more treble, 3 more bass, 4 dirac, 5 simple custom, 6 new voice, 7 new instrument, 0x64 advanced | O |
| In-ear detection | `0xC00E` | `0xF004` | read reply is a switch list `[count] ([id, value])*`; in-ear detection is id 1. Headphone (1) reply: `09 01 00 02 01 07 01 09 01 0A 01 0B 00 0E 01 12 01 15 01` (9 switches, ids 1 2 7 9 A B E 12 15; only id 1 and id B are 0). Write `[1, 1, v]` (count, id, value); device accepts it (ack `0x7004`). Polarity (from the app's builder, which writes 0 when enabled; the device reports 0 by default): 0 = enabled, 1 = disabled, for both read and write | read O; write accepted O; polarity U |
| Low latency | `0xC041` | `0xF040` | write `[2]` = on, `[1]` = off; response read the same way | write I; read U |

Model ids: Nothing Ear (2) = `B155`, Nothing Headphone (1) = `B170` (both from the app's id table, not yet seen on the wire). The Bluetooth device name (`Ear (2)`, `Nothing Headphone (1)`) is used first (whole-name match), and the id from `0xC01C` overrides it.

## Which queries are sent on connect

Model and firmware always; the rest only for what the model has (table below): battery, noise control, EQ, in-ear detection, low latency. Unknown models get all of them. A feature the device never answers stays hidden (low latency, and in-ear on models marked "if answered") or at its default. Recognised models marked unsupported are sent nothing.

## Model table

Confidence: O = observed in the vendor app's data or code, I = inferred, U = unconfirmed. Only Ear (2) and Headphone (1) are verified on hardware; every other row is untested.

How the vendor app's per-model flags decode:

- Noise control mask: bit 0 = high, bit 1 = mid, bit 2 = low, bit 3 = adaptive (level picker), bit 4 = transparency, bit 5 = off. A mask of 0 or no key means no noise control. **O**
- EQ mask: bit 0 = balanced, 1 = voice, 2 = more treble, 3 = more bass, 4 = custom, 5 = voice+, 6 = instrument. No key or 0 gives the default set (balanced, more bass, more treble, voice, custom). Custom is not offered here. **O** (list order and default set), **I** (default applies when the key is absent)
- Models that carry a Dirac tuning value use another preset family; Earshot hides the equaliser for them until it is decoded. **I** (hidden), **U** (command codes)
- In-ear detection: key absent or 1 means supported, 0 means not. Ear (2) has no key but stays off, as shipped. **I**
- Low latency: the vendor app shows the switch for every model, so Earshot asks every model except Headphone (1) and shows it once answered. **I**
- Same RFCOMM service UUID for every earbud model (one constant, no model argument) and no per-model branch in the frame code. **O/I**. Speakers (E494, E495) have their own battery handling and no noise control, so they are recognised but unsupported. **U**

| Id | Model | Form | Noise control levels | Transparency | EQ presets | In-ear | Low latency | Supported |
|---|---|---|---|---|---|---|---|---|
| B155 | Ear (2) | buds | low, mid, high, adaptive | yes | 4 | no | if answered | yes, verified |
| B170 | Headphone (1) | single | low, mid, high, adaptive | yes | 4 | yes | no | yes, verified |
| B181 | Ear (1) | buds | low, high | yes | 4 | if answered | if answered | yes |
| B157 | Ear (stick) | buds | high | no | 4 | if answered | if answered | yes |
| B162, B183 | Ear (a) | buds | all four | yes | 4 | if answered | if answered | yes |
| B171 | Ear | buds | all four | yes | 4 | if answered | if answered | yes |
| B173, B201 | Ear (3) | buds | all four | yes | 4 | if answered | if answered | yes |
| B190 | Ear (3a) | buds | all four | yes | 4 | if answered | if answered | yes |
| B174 | Ear (open) | buds | none | no | 4 | no | if answered | yes |
| B191 | Ear Note | buds | none (no config in the list, U) | no | 4 | if answered | if answered | yes |
| B192 | Headphone (1) Pro | single | all four | yes | 4 + instrument | if answered | if answered | yes |
| B186, B198 | Headphone (a) | single | all four | yes | 4 | no | if answered | yes |
| B163 | Buds Pro | buds | low, mid, high | yes | 4 | if answered | if answered | yes |
| B164 | Neckband Pro | single | all four | yes | 4 | no | if answered | yes |
| B168 | CMF Buds | buds | high | yes | none (Dirac) | if answered | if answered | yes |
| B172, B187 | CMF Buds Pro 2 | buds | all four | yes | none (Dirac) | if answered | if answered | yes |
| B175 | CMF Headphone Pro | single | all four | yes | none (Dirac) | no | if answered | yes |
| B179 | CMF Buds 2 | buds | all four | yes | none (Dirac) | if answered | if answered | yes |
| B184 | CMF Buds 2 Plus | buds | all four | yes | none (Dirac) | if answered | if answered | yes |
| B185 | CMF Buds 2a | buds | high | yes | none (Dirac) | no | if answered | yes |
| B189 | CMF Clip Pro | buds | none | no | none (Dirac) | no | if answered | yes |
| B193 | CMF Buds Neo | buds | all four | yes | none (Dirac) | no | if answered | yes |
| E494 | CMF Speaker S | speaker | none | no | none | no | no | no, recognised only |
| E495 | CMF Speaker M | speaker | none | no | none | no | no | no, recognised only |

Where a model has several firmware-ranged config blocks, the latest block is used (Ear (stick) was the only model whose noise control differs by firmware; the older blocks have none). Rows for models other than B155 and B170 are **I**: decoded from the vendor data, never seen on the wire.

Names are matched whole and case-insensitively with a leading "Nothing " or "CMF " ignored, so "Headphone (1)" never matches "Headphone (1) Pro". The id from `0xC01C` overrides the name.

## Hardware log, Nothing Headphone (1), firmware 1.0.1.81

RFCOMM with plain `StreamSocket` works; every request above was answered with a valid CRC. The earlier decoder read byte 1 of the in-ear reply (the id `01`), so it always showed "on". The model reply on `0xC00C` is the colour id, which is why `B170` was never seen.

## Unverified on hardware

1. RFCOMM service on the Ear (2).
2. Reply to `0xC01C` (expected `B1 70` on the Headphone (1), `B1 55` on the Ear (2)).
3. In-ear polarity (0 = enabled, 1 = disabled, taken from the app's code, not yet confirmed on the wire). Test: play music wearing the headphones, enable in-ear detection in Earshot, take them off; playback should pause. If not, swap `IN_EAR_ENABLED` in `src/protocol.rs`.
4. Meaning of switch ids other than 1, and of the `0x4002` event.
5. Low latency read layout and whether either model supports it.
6. Whether notifications carry only changed battery entries (we merge, so either works).
7. Whether devices verify CRC / FSN.
8. Whether any authentication handshake is needed (none is implemented; none was needed on the Headphone (1)).
