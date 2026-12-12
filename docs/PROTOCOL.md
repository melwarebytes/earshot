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
| 1 | 2 | control. We send `0x0160`. Bit 5 (`0x20`) set = a CRC trailer follows the payload. |
| 3 | 2 | command id |
| 5 | 2 | payload length |
| 7 | 1 | FSN (frame sequence number) |
| 8 | n | payload |
| 8+n | 2 | CRC-16/MODBUS over bytes `0 .. 8+n` (only if control bit 5 is set) |

- CRC-16/MODBUS: init `0xFFFF`, reflected polynomial `0xA001`, no final XOR. Check value of `"123456789"` is `0x4B37`. **O**
- FSN counts 1..=255 and wraps to 1. **O**
- Example, battery read with FSN 1: `55 60 01 07 C0 00 00 01 <crc lo> <crc hi>`.
- Receiver rules (ours): resync on the next `0x55` after garbage; frames with a bad CRC are dropped (one byte skipped, then resync); payload length above 4096 is rejected as a false header; a frame without the CRC flag is accepted without a check. Whether the device itself checks CRC is **U**.

## Command ids

Reads and writes are requests (bit 15 set). A response carries the same id with bit 15 cleared (`0xC007` -> `0x4007`); the decoder ignores bit 15 so both match one table. **O** for the read ids below, **I** for the response form of writes (`0xF0xx` -> `0x70xx` acknowledgement, which we ignore; we re-read instead).

Unsolicited notifications: `0xE001` battery, `0xE003` noise control. Others exist but are not decoded. **O**

| Feature | Read | Write | Payload | Tag |
|---|---|---|---|---|
| Model id | `0xC00C` | - | response bytes shown as upper-case hex, e.g. `B1 55` -> `B155` | O (hex form I) |
| Firmware | `0xC042` | - | response is a UTF-8 string | O |
| Battery | `0xC007` | - | response / `0xE001`: `[count] ([id, value])*`. id 2 = left, 3 = right, 4 = case, 6 or 7 = single (headset). value bit 7 = charging, bits 0-6 = percent (0-100) | O; single-unit id for Headphone (1) I |
| Noise control | `0xC01E` | `0xF00F` | write `[1, mode, 0]`. mode: 1 high, 2 mid, 3 low, 4 adaptive, 5 off, 7 transparency. Response / `0xE003`: mode taken from byte 1 (byte 0 if the payload is one byte) | write O; response layout I |
| EQ preset | `0xC01F` | `0xF010` | write `[preset]`; response byte 0. 0 balanced, 1 voice, 2 more treble, 3 more bass, 4 dirac, 5 simple custom, 6 new voice, 7 new instrument, 0x64 advanced | O |
| In-ear detection | `0xC00E` | `0xF004` | write `[1, 1, v]`; response: on when byte 1 == 1 | read O; write polarity U |
| Low latency | `0xC041` | `0xF040` | write `[2]` = on, `[1]` = off; response read the same way | write I; read U |

Model ids: Nothing Ear (2) = `B155`, Nothing Headphone (1) = `B170`. The Bluetooth device name (`Ear (2)`, `Nothing Headphone (1)`) is used first, and the id from `0xC00C` overrides it.

## Which queries are sent on connect

Model, firmware, battery, noise control, EQ. Plus in-ear detection unless the device is an Ear (2), and low latency unless it is a Headphone (1). Unknown models get both. A feature the device never answers stays hidden (low latency) or at its default (in-ear).

## Unverified on hardware

1. RFCOMM service is reachable on both Ear (2) and Headphone (1) with plain `StreamSocket`.
2. Model id response really is the raw id bytes (`B1 55` / `B1 70`).
3. Noise control response layout (which byte holds the mode) and which modes each model accepts.
4. In-ear write polarity (we send 1 = enabled; the other value may be the enabled one).
5. Low latency read layout and whether Ear (2) or Headphone (1) support it at all.
6. Battery id used by the single-unit Headphone (1), and whether notifications carry only changed entries (we merge, so either works).
7. Whether devices verify CRC / FSN, and whether a write needs the read afterwards (we always read back).
8. Whether any authentication handshake is needed on these models (none is implemented).
