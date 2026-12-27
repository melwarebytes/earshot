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

Unsolicited notifications: `0xE001` battery, `0xE003` noise control (payload `[1, mode, 0]`, same mode codes as the write). Device-initiated frames use control `0x0320` and FSN 0 (`0xFF` for the one below). Writes are acknowledged with `0x70xx` (`0xF00F` -> `0x700F` payload `[0]`; `0xF004` / `0xF010` -> empty payload); we ignore the acks and re-read. One more frame was seen, `0x4002` with payload `01 06 00` (twice per session, FSN `0xFF`); it is read as the find-device state (see below). **O** (frame seen), **I** (meaning)

| Feature | Read | Write | Payload | Tag |
|---|---|---|---|---|
| Model id | `0xC01C` | - | payload is a u16 little-endian, shown as upper-case hex: `70 B1` -> `B170` | O (seen on a Headphone (1), fw 1.0.1.81) |
| Colour id | `0xC00C` | - | one byte (`09` on the Headphone (1)). Not a model id; ignored | O |
| Firmware | `0xC042` | - | response is a UTF-8 string (`1.0.1.81`) | O |
| Battery | `0xC007` | - | response / `0xE001`: `[count] ([id, value])*`. id 2 = left, 3 = right, 4 = case, 6 or 7 = single (headset). value bit 7 = charging, bits 0-6 = percent (0-100). Headphone (1): `01 06 3C` = single unit, 60% | O |
| Noise control | `0xC01E` | `0xF00F` | write `[1, mode, 0]`. mode: 1 high, 2 mid, 3 low, 4 adaptive, 5 off, 7 transparency. Read reply: `[1, mode, 0, 2, last_nc, 0]`, mode in byte 1; the second triple (id 2) is the last-used noise-cancelling level (1 to 4) and does not change when switching to off or transparency. `0xE003` carries only the first triple | O |
| EQ preset | `0xC01F` | `0xF010` | write `[preset]`; response byte 0. 0 balanced, 1 voice, 2 more treble, 3 more bass, 4 dirac, 5 simple custom, 6 new voice, 7 new instrument, 0x64 advanced | O |
| In-ear detection | `0xC00E` | `0xF004` | read reply is a switch list `[count] ([id, value])*`; in-ear detection is id 1. Headphone (1) reply: `09 01 00 02 01 07 01 09 01 0A 01 0B 00 0E 01 12 01 15 01` (9 switches, ids 1 2 7 9 A B E 12 15; only id 1 and id B are 0). Write `[1, 1, v]` (count, id, value); device accepts it (ack `0x7004`). Polarity, confirmed on the Headphone (1) with the music-pause test: 1 = enabled, 0 = disabled, for both read and write (an earlier reading of the app's builder had it the other way round) | read O; write accepted O; polarity O |
| Low latency | `0xC041` | `0xF040` | write `[2]` = on, `[1]` = off; response read the same way | write I; read U |
| Dual connection | `0xC027` | `0xF01A` | reply `[v]`, `v == 1` means on (anything else, or an empty payload, off). Write `[1]` on / `[0]` off; ack presumed `0x701A` | read O, write O, ack I |
| Audio codec | `0xC029` | `0xF01C` | reply and write are one byte: 0 AAC, 1 LHDC, 2 LDAC; an empty reply means AAC. After a write the device may drop and re-establish the link | read O, write O, link drop I |
| Gestures | `0xC018` | `0xF003` | `[count]` then `count` entries of `[device, button, gesture, operation]`; the write uses the same layout, ack presumed `0x7003`. We always write the full list as last read, with one entry changed | layout O, "full list is accepted" I |
| Find device | `0xC002` | `0xF002` | write `[position, on]`; the headset position is 6, `on` 1 = ring, 0 = stop. State frame `0x4002`: `[count]` then `[position, state]` pairs, `state == 1` ringing | write O, polarity I, state frame I |

Model ids: Nothing Ear (2) = `B155`, Nothing Headphone (1) = `B170` (Headphone (1) seen on the wire as `70 B1`; Ear (2) from the app's id table). The Bluetooth device name (`Ear (2)`, `Nothing Headphone (1)`) is used first (whole-name match), and the id from `0xC01C` overrides it.

## Settings page details

Position / device ids (battery ids share the space): 2 left bud, 3 right bud, 6 single-unit headset. **O**

Gesture entries (writable ones only; the device may list more that are fixed):

| Model | Device | Button | Gesture | Allowed operations | Factory default |
|---|---|---|---|---|---|
| Headphone (1) | 6 | 10 | 1 press | 11, 10, 27, 29, 34, 1 | 11 |
| Headphone (1) | 6 | 10 | 7 hold | 11, 10, 27, 29, 34, 1 | 1 |
| Headphone (1) | 6 | 1 | 7 wheel hold | 10, 20, 21, 22, 1 | 22 |
| Ear (2) | 2 and 3 | 1 | 2 double press | 8, 9, 11 | 9 |
| Ear (2) | 2 and 3 | 1 | 3 triple press | 8, 9, 11 | 8 |
| Ear (2) | 2 and 3 | 1 | 7 hold | 10, 20, 21, 22, 18, 19, 11 | 22 |
| Ear (2) | 2 and 3 | 1 | 9 double hold | 10, 20, 21, 22, 18, 19, 11, 1 | 1 |

All of the above **O** (taken from the vendor app's per-model tables). Operation ids: 1 none, 2 play/pause, 8 previous, 9 next, 10 noise control (all three modes), 11 voice assistant, 18 volume up, 19 volume down, 20 noise control off + cancelling, 21 off + transparency, 22 cancelling + transparency, 27 spatial audio, 29 mic mute, 34 EQ preset cycle. **O**. Ids that only the maker's own phones offer (31, 32, 33) are not offered; if the device reports one (a Headphone (1) was seen with 32), the UI shows it as "Phone shortcut (set in phone app)" and keeps it when other slots are edited. Any other unknown id shows as "Custom (op N)". Factory default writes for Headphone (1) are `03 06 01 07 16 06 0A 01 0B 06 0A 07 01`; for Ear (2) the eight entries `[2,1,2,9] [3,1,2,9] [2,1,3,8] [3,1,3,8] [2,1,7,22] [3,1,7,22] [2,1,9,1] [3,1,9,1]`. **O**. For Ear (2) both buds are always written. **I**

Codecs offered: Headphone (1) AAC and LDAC; Ear (2) AAC and LHDC (from a per-model bitmask: 4 = LDAC, 2 = LHDC). **O**. LDAC turns off spatial audio and may interrupt the link while switching. **O** (warning text in the app), link drop **I**.

Dual connection: Headphone (1) and Ear (2) support it; Ear (2) may need a restart afterwards. **O**. The paired-phone list (`0xC028`), connect and delete commands are not used.

Find device: Headphone (1) only, using position 6. Ear (2) does not offer it. **O**. The app stops the tone after 60 s or when the popup closes; whether the headset stops by itself is **U**. A `0x4002` frame with a position that is not 6 is ignored.

## Which queries are sent on connect

Model and firmware always; the rest only for what the model has (table below): battery, noise control, EQ, in-ear detection, low latency. Unknown models get all of those. Dual connection, codec and gestures are asked only on Headphone (1) and Ear (2), plus the find-device state on Headphone (1); no other model gets them. A feature the device never answers stays hidden (low latency, and in-ear on models marked "if answered") or at its default. Recognised models marked unsupported are sent nothing.

The model id is requested first and the rest of the set follows once it arrives (or after 1.5 s, using the name), so a renamed device still gets the right requests. An id that arrives later only adds requests not yet sent.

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

1. Reply to `0xC01C` (expected `B1 70` on the Headphone (1), `B1 55` on the Ear (2)).
2. Meaning of switch ids other than 1.
3. Low latency read layout and whether either model supports it.
4. Whether notifications carry only changed battery entries (we merge, so either works).
5. Whether devices verify CRC / FSN.
6. Whether any authentication handshake is needed (none is implemented; none was needed on the Headphone (1) or the Ear (2)).
7. Settings page: whether a partial gesture write is accepted (we always send the full list), whether the codec write drops the link, whether Ear (2) really offers LHDC only, the ack ids of the new writes, and the polarity of the find-device on/off byte.