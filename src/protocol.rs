//! Wire protocol: framing, CRC, typed requests and parsed responses.
//! Pure logic, no I/O. Spec and confidence tags live in docs/PROTOCOL.md.
//! Everything that parses device bytes is bounds-checked and never panics.

const SOF: u8 = 0x55;
/// Control word we send. Bit 5 (0x20) = CRC trailer present.
const CTRL: u16 = 0x0160;
const CTRL_CRC: u16 = 0x0020;
const HEADER: usize = 8;
pub const MAX_PAYLOAD: usize = 4096;

pub fn crc16_modbus(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in data {
        crc ^= u16::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xA001
            } else {
                crc >> 1
            };
        }
    }
    crc
}

/// Next frame sequence number: 1..=255, wraps to 1.
pub fn next_fsn(f: u8) -> u8 {
    if f == 0xFF { 1 } else { f + 1 }
}

fn encode(cmd: u16, fsn: u8, payload: &[u8]) -> Vec<u8> {
    debug_assert!(payload.len() <= MAX_PAYLOAD);
    let mut v = vec![SOF];
    v.extend_from_slice(&CTRL.to_le_bytes());
    v.extend_from_slice(&cmd.to_le_bytes());
    v.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    v.push(fsn);
    v.extend_from_slice(payload);
    let crc = crc16_modbus(&v);
    v.extend_from_slice(&crc.to_le_bytes());
    v
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub cmd: u16,
    pub fsn: u8,
    pub payload: Vec<u8>,
}

/// Streaming frame decoder: feed it whatever the socket returned.
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        let mut pos = 0;
        loop {
            // Skip garbage before the next start byte.
            let Some(skip) = self.buf[pos..].iter().position(|&b| b == SOF) else {
                pos = self.buf.len();
                break;
            };
            pos += skip;
            let r = &self.buf[pos..];
            if r.len() < HEADER {
                break;
            }
            let ctrl = u16::from_le_bytes([r[1], r[2]]);
            let len = usize::from(u16::from_le_bytes([r[5], r[6]]));
            if len > MAX_PAYLOAD {
                pos += 1; // not a real header, resync
                continue;
            }
            if ctrl & CTRL_CRC == 0 {
                pos += 1; // every real frame carries a CRC; not a header, resync
                continue;
            }
            let end = HEADER + len;
            let total = end + 2;
            // ponytail: a false SOF with a large length waits for that many bytes
            // (<= ~4 KB) before resync; fine for a link that never sends garbage.
            if r.len() < total {
                break;
            }
            if crc16_modbus(&r[..end]) != u16::from_le_bytes([r[end], r[end + 1]]) {
                pos += 1; // bad CRC: drop this SOF and resync
                continue;
            }
            out.push(Frame {
                cmd: u16::from_le_bytes([r[3], r[4]]),
                fsn: r[7],
                payload: r[HEADER..end].to_vec(),
            });
            pos += total;
        }
        self.buf.drain(..pos);
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anc {
    High,
    Mid,
    Low,
    Adaptive,
    Off,
    Transparency,
}

impl Anc {
    pub const ALL: [Anc; 6] = [
        Anc::Off,
        Anc::Transparency,
        Anc::High,
        Anc::Mid,
        Anc::Low,
        Anc::Adaptive,
    ];
    fn code(self) -> u8 {
        match self {
            Anc::High => 1,
            Anc::Mid => 2,
            Anc::Low => 3,
            Anc::Adaptive => 4,
            Anc::Off => 5,
            Anc::Transparency => 7,
        }
    }
    fn from_code(c: u8) -> Option<Anc> {
        Anc::ALL.into_iter().find(|a| a.code() == c)
    }
    pub fn label(self) -> &'static str {
        match self {
            Anc::High => "Noise cancelling (high)",
            Anc::Mid => "Noise cancelling (mid)",
            Anc::Low => "Noise cancelling (low)",
            Anc::Adaptive => "Adaptive",
            Anc::Off => "Off",
            Anc::Transparency => "Transparency",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eq {
    Balanced,
    Voice,
    MoreTreble,
    MoreBass,
    Dirac,
    SimpleCustom,
    NewVoice,
    NewInstrument,
    Advanced,
}

impl Eq {
    /// Presets offered in the UI; the rest are shown if the device reports them.
    pub const PICKABLE: [Eq; 4] = [Eq::Balanced, Eq::MoreBass, Eq::MoreTreble, Eq::Voice];
    fn code(self) -> u8 {
        match self {
            Eq::Balanced => 0,
            Eq::Voice => 1,
            Eq::MoreTreble => 2,
            Eq::MoreBass => 3,
            Eq::Dirac => 4,
            Eq::SimpleCustom => 5,
            Eq::NewVoice => 6,
            Eq::NewInstrument => 7,
            Eq::Advanced => 0x64,
        }
    }
    fn from_code(c: u8) -> Option<Eq> {
        [
            Eq::Balanced,
            Eq::Voice,
            Eq::MoreTreble,
            Eq::MoreBass,
            Eq::Dirac,
            Eq::SimpleCustom,
            Eq::NewVoice,
            Eq::NewInstrument,
            Eq::Advanced,
        ]
        .into_iter()
        .find(|e| e.code() == c)
    }
    pub fn label(self) -> &'static str {
        match self {
            Eq::Balanced => "Balanced",
            Eq::Voice => "Voice",
            Eq::MoreTreble => "More treble",
            Eq::MoreBass => "More bass",
            Eq::Dirac => "Dirac",
            Eq::SimpleCustom => "Custom",
            Eq::NewVoice => "Voice+",
            Eq::NewInstrument => "Instrument",
            Eq::Advanced => "Advanced",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Model {
    Ear2,
    Headphone1,
    #[default]
    Unknown,
}

impl Model {
    /// Model id as the hex string the device reports (e.g. "B155").
    pub fn from_id(id: &str) -> Model {
        match id {
            "B155" => Model::Ear2,
            "B170" => Model::Headphone1,
            _ => Model::Unknown,
        }
    }
    /// Fallback from the Bluetooth device name.
    pub fn from_name(name: &str) -> Model {
        if name.contains("Headphone (1)") {
            Model::Headphone1
        } else if name.contains("Ear (2)") {
            Model::Ear2
        } else {
            Model::Unknown
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Battery {
    pub left: Option<Cell>,
    pub right: Option<Cell>,
    pub case: Option<Cell>,
    pub single: Option<Cell>,
}

impl Battery {
    /// Overwrite only the entries present in `o` (updates may be partial).
    pub fn merge(&mut self, o: Battery) {
        self.left = o.left.or(self.left);
        self.right = o.right.or(self.right);
        self.case = o.case.or(self.case);
        self.single = o.single.or(self.single);
    }
}

/// Payloads shaped `[count] ([id, value])*`; only whole pairs, at most `count`.
fn pairs(p: &[u8]) -> impl Iterator<Item = (u8, u8)> + '_ {
    let (count, rest) = p.split_first().map_or((0, &[][..]), |(&c, r)| (c, r));
    rest.as_chunks::<2>()
        .0
        .iter()
        .take(usize::from(count))
        .map(|e| (e[0], e[1]))
}

/// Id of the in-ear detection switch in the `0xC00E` / `0xF004` list.
const IN_EAR_ID: u8 = 1;
/// In-ear detection switch value meaning "enabled". Confirmed on hardware with the
/// music-pause test: 1 = enabled, 0 = disabled (the opposite of the first reading of
/// the vendor app's builder).
const IN_EAR_ENABLED: u8 = 1;

fn parse_battery(p: &[u8]) -> Battery {
    let mut b = Battery::default();
    for (id, val) in pairs(p) {
        let e = [id, val];
        let percent = e[1] & 0x7F;
        if percent > 100 {
            continue;
        }
        let cell = Some(Cell {
            percent,
            charging: e[1] & 0x80 != 0,
        });
        match e[0] {
            2 => b.left = cell,
            3 => b.right = cell,
            4 => b.case = cell,
            6 | 7 => b.single = cell,
            _ => {}
        }
    }
    b
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Model,
    Firmware,
    Battery,
    GetAnc,
    SetAnc(Anc),
    GetEq,
    SetEq(Eq),
    GetInEar,
    SetInEar(bool),
    GetLowLag,
    SetLowLag(bool),
}

impl Request {
    pub fn encode(self, fsn: u8) -> Vec<u8> {
        let (cmd, payload): (u16, Vec<u8>) = match self {
            // 0xC01C is the model id; 0xC00C is the colour id (reply is one byte).
            Request::Model => (0xC01C, vec![]),
            Request::Firmware => (0xC042, vec![]),
            Request::Battery => (0xC007, vec![]),
            Request::GetAnc => (0xC01E, vec![]),
            Request::SetAnc(a) => (0xF00F, vec![1, a.code(), 0]),
            Request::GetEq => (0xC01F, vec![]),
            Request::SetEq(e) => (0xF010, vec![e.code()]),
            Request::GetInEar => (0xC00E, vec![]),
            Request::SetInEar(on) => (
                0xF004,
                vec![
                    1,
                    IN_EAR_ID,
                    if on {
                        IN_EAR_ENABLED
                    } else {
                        1 - IN_EAR_ENABLED
                    },
                ],
            ),
            Request::GetLowLag => (0xC041, vec![]),
            Request::SetLowLag(on) => (0xF040, vec![if on { 2 } else { 1 }]),
        };
        encode(cmd, fsn, &payload)
    }

    /// The read to send after a write, to confirm what the device accepted.
    pub fn confirm(self) -> Option<Request> {
        match self {
            Request::SetAnc(_) => Some(Request::GetAnc),
            Request::SetEq(_) => Some(Request::GetEq),
            Request::SetInEar(_) => Some(Request::GetInEar),
            Request::SetLowLag(_) => Some(Request::GetLowLag),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Model(Model),
    Firmware(String),
    Battery(Battery),
    Anc(Anc),
    Eq(Eq),
    InEar(bool),
    LowLag(bool),
}

/// Interpret a frame. Bit 15 is ignored so responses (bit clear) and
/// notifications (0xE001 / 0xE003) share one table. Unknown frames give `None`.
pub fn parse(f: &Frame) -> Option<Message> {
    let p = &f.payload[..];
    match f.cmd & 0x7FFF {
        0x4007 | 0x6001 => Some(Message::Battery(parse_battery(p))),
        0x401E | 0x6003 => {
            // First triple is `[1, mode, level]` (mirrors the write); the reply may
            // carry more triples after it. A bare one-byte payload is the mode.
            let c = if p.len() >= 2 { p[1] } else { *p.first()? };
            Anc::from_code(c).map(Message::Anc)
        }
        0x401F => Eq::from_code(*p.first()?).map(Message::Eq),
        0x400E => pairs(p)
            .find(|&(id, _)| id == IN_EAR_ID)
            .map(|(_, v)| Message::InEar(v == IN_EAR_ENABLED)),
        0x4041 => match *p.first()? {
            2 => Some(Message::LowLag(true)),
            1 => Some(Message::LowLag(false)),
            _ => None,
        },
        0x4042 => {
            let s: String = String::from_utf8_lossy(p)
                .chars()
                .filter(|c| !c.is_control())
                .take(32)
                .collect();
            Some(Message::Firmware(s))
        }
        0x401C => {
            let id: String = p.iter().take(8).map(|b| format!("{b:02X}")).collect();
            Some(Message::Model(Model::from_id(&id)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(s: &mut u64) -> u64 {
        *s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *s >> 33
    }

    #[test]
    fn crc_vector() {
        assert_eq!(crc16_modbus(b"123456789"), 0x4B37);
        assert_eq!(crc16_modbus(&[]), 0xFFFF);
    }

    #[test]
    fn fsn_wraps_to_one() {
        assert_eq!(next_fsn(1), 2);
        assert_eq!(next_fsn(254), 255);
        assert_eq!(next_fsn(255), 1);
    }

    #[test]
    fn encode_layout() {
        let f = Request::Battery.encode(7);
        assert_eq!(&f[..8], &[0x55, 0x60, 0x01, 0x07, 0xC0, 0, 0, 7]);
        assert_eq!(f.len(), 10);
        let crc = crc16_modbus(&f[..8]);
        assert_eq!(&f[8..], &crc.to_le_bytes());
    }

    #[test]
    fn round_trip() {
        let mut d = Decoder::default();
        let bytes = Request::SetAnc(Anc::Transparency).encode(9);
        let frames = d.push(&bytes);
        assert_eq!(
            frames,
            vec![Frame {
                cmd: 0xF00F,
                fsn: 9,
                payload: vec![1, 7, 0]
            }]
        );
    }

    #[test]
    fn partial_reads_byte_by_byte() {
        let mut d = Decoder::default();
        let bytes = Request::SetEq(Eq::MoreBass).encode(3);
        let mut got = 0;
        for b in &bytes {
            got += d.push(&[*b]).len();
        }
        assert_eq!(got, 1);
    }

    #[test]
    fn two_frames_in_one_read() {
        let mut d = Decoder::default();
        let mut bytes = Request::Battery.encode(1);
        bytes.extend(Request::GetAnc.encode(2));
        let f = d.push(&bytes);
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].cmd, f[1].cmd), (0xC007, 0xC01E));
    }

    #[test]
    fn garbage_before_sof_and_bad_crc_resync() {
        let mut d = Decoder::default();
        let mut bytes = vec![0x00, 0x13, 0x37];
        let mut bad = Request::Battery.encode(1);
        *bad.last_mut().unwrap() ^= 0xFF; // corrupt CRC
        bytes.extend(bad);
        bytes.extend(Request::GetEq.encode(2));
        let f = d.push(&bytes);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].cmd, 0xC01F);
    }

    #[test]
    fn oversize_length_is_dropped() {
        let mut d = Decoder::default();
        let mut bytes = vec![0x55, 0x60, 0x01, 0x07, 0xC0, 0xFF, 0xFF, 0x01];
        bytes.extend(Request::Battery.encode(2));
        let f = d.push(&bytes);
        assert_eq!(f.len(), 1);
        assert!(d.buf.len() < HEADER + MAX_PAYLOAD + 2);
    }

    #[test]
    fn truncated_input_waits_without_panic() {
        let mut d = Decoder::default();
        let bytes = Request::Battery.encode(1);
        for n in 0..bytes.len() {
            let mut d2 = Decoder::default();
            assert!(d2.push(&bytes[..n]).is_empty());
        }
        assert!(d.push(&[0x55]).is_empty());
    }

    #[test]
    fn frame_without_crc_flag_is_rejected() {
        let mut d = Decoder::default();
        assert!(
            d.push(&[0x55, 0x40, 0x01, 0x07, 0x40, 1, 0, 5, 0xAA])
                .is_empty()
        );
        // and the decoder resyncs onto a valid frame that follows
        let good = Request::GetAnc.encode(3);
        assert_eq!(d.push(&good).len(), 1);
    }

    #[test]
    fn random_bytes_never_panic_and_buffer_stays_bounded() {
        let mut s = 12345u64;
        let mut d = Decoder::default();
        for _ in 0..2000 {
            let n = (lcg(&mut s) % 64) as usize;
            let chunk: Vec<u8> = (0..n)
                .map(|_| {
                    if lcg(&mut s).is_multiple_of(4) {
                        SOF
                    } else {
                        lcg(&mut s) as u8
                    }
                })
                .collect();
            for f in d.push(&chunk) {
                let _ = parse(&f);
            }
            assert!(d.buf.len() <= HEADER + MAX_PAYLOAD + 2);
        }
    }

    #[test]
    fn random_valid_frames_round_trip_through_noise() {
        let mut s = 99u64;
        let mut d = Decoder::default();
        for _ in 0..300 {
            let n = (lcg(&mut s) % 40) as usize;
            let payload: Vec<u8> = (0..n).map(|_| lcg(&mut s) as u8).collect();
            let cmd = lcg(&mut s) as u16;
            let fsn = lcg(&mut s) as u8;
            let got = d.push(&encode(cmd, fsn, &payload));
            assert_eq!(got, vec![Frame { cmd, fsn, payload }]);
        }
    }

    #[test]
    fn random_payloads_never_panic_in_parse() {
        let mut s = 7u64;
        let cmds = [
            0x4007, 0x6001, 0x401E, 0x6003, 0x401F, 0x400E, 0x4041, 0x4042, 0x400C, 0xC007,
        ];
        for _ in 0..2000 {
            let n = (lcg(&mut s) % 12) as usize;
            let payload: Vec<u8> = (0..n).map(|_| lcg(&mut s) as u8).collect();
            let cmd = cmds[(lcg(&mut s) % cmds.len() as u64) as usize];
            let _ = parse(&Frame {
                cmd,
                fsn: 0,
                payload,
            });
        }
    }

    #[test]
    fn battery_with_charging_bit() {
        let f = Frame {
            cmd: 0xE001,
            fsn: 0,
            payload: vec![3, 2, 0x80 | 55, 3, 80, 4, 100],
        };
        let Some(Message::Battery(b)) = parse(&f) else {
            panic!("not battery")
        };
        assert_eq!(
            b.left,
            Some(Cell {
                percent: 55,
                charging: true
            })
        );
        assert_eq!(
            b.right,
            Some(Cell {
                percent: 80,
                charging: false
            })
        );
        assert_eq!(
            b.case,
            Some(Cell {
                percent: 100,
                charging: false
            })
        );
        assert_eq!(b.single, None);
    }

    #[test]
    fn battery_malformed_is_safe() {
        let bat = |p: Vec<u8>| {
            let f = Frame {
                cmd: 0x4007,
                fsn: 0,
                payload: p,
            };
            let Some(Message::Battery(b)) = parse(&f) else {
                panic!("not battery")
            };
            b
        };
        // count larger than data and a dangling byte: only whole pairs count
        let b = bat(vec![9, 2, 50, 3]);
        assert_eq!((b.left.map(|c| c.percent), b.right), (Some(50), None));
        // percent > 100 is dropped, as is an empty payload
        assert_eq!(bat(vec![2, 2, 120, 3, 40]).left, None);
        assert_eq!(bat(vec![]), Battery::default());
        let f = Frame {
            cmd: 0x4007,
            fsn: 0,
            payload: vec![1, 7, 60],
        };
        let Some(Message::Battery(b)) = parse(&f) else {
            panic!("not battery")
        };
        assert_eq!(
            b.single,
            Some(Cell {
                percent: 60,
                charging: false
            })
        );
    }

    #[test]
    fn battery_merge_keeps_old_entries() {
        let mut a = parse_battery(&[2, 2, 50, 3, 60]);
        a.merge(parse_battery(&[1, 3, 61]));
        assert_eq!(a.left.map(|c| c.percent), Some(50));
        assert_eq!(a.right.map(|c| c.percent), Some(61));
    }

    #[test]
    fn typed_responses() {
        let m = |cmd, p: &[u8]| {
            parse(&Frame {
                cmd,
                fsn: 0,
                payload: p.to_vec(),
            })
        };
        assert_eq!(m(0x401E, &[1, 5, 0]), Some(Message::Anc(Anc::Off)));
        assert_eq!(m(0xE003, &[1, 4, 0]), Some(Message::Anc(Anc::Adaptive)));
        assert_eq!(m(0x401E, &[0]), None); // 0 = idle/unknown
        assert_eq!(m(0x401F, &[3]), Some(Message::Eq(Eq::MoreBass)));
        assert_eq!(m(0x401F, &[0x64]), Some(Message::Eq(Eq::Advanced)));
        assert_eq!(m(0x401F, &[42]), None);
        assert_eq!(m(0x400E, &[1, 1, 0]), Some(Message::InEar(false)));
        assert_eq!(m(0x400E, &[1, 1, 1]), Some(Message::InEar(true)));
        assert_eq!(m(0x400E, &[1, 2, 1]), None); // no in-ear id
        assert_eq!(m(0x4041, &[2]), Some(Message::LowLag(true)));
        assert_eq!(
            m(0x4042, b"1.0.1.94"),
            Some(Message::Firmware("1.0.1.94".into()))
        );
        assert_eq!(m(0x401C, &[0xB1, 0x55]), Some(Message::Model(Model::Ear2)));
        assert_eq!(
            m(0x401C, &[0xB1, 0x70]),
            Some(Message::Model(Model::Headphone1))
        );
        assert_eq!(m(0x7777, &[1]), None);
    }

    #[test]
    fn set_payloads() {
        let payload = |r: Request| Decoder::default().push(&r.encode(1))[0].payload.clone();
        assert_eq!(payload(Request::SetAnc(Anc::High)), vec![1, 1, 0]);
        assert_eq!(payload(Request::SetEq(Eq::Voice)), vec![1]);
        assert_eq!(payload(Request::SetLowLag(true)), vec![2]);
        assert_eq!(payload(Request::SetLowLag(false)), vec![1]);
        assert_eq!(Request::SetEq(Eq::Voice).confirm(), Some(Request::GetEq));
        assert_eq!(Request::Battery.confirm(), None);
    }

    #[test]
    fn model_from_name() {
        assert_eq!(Model::from_name("Ear (2)"), Model::Ear2);
        assert_eq!(Model::from_name("Nothing Headphone (1)"), Model::Headphone1);
        assert_eq!(Model::from_name("other"), Model::Unknown);
    }

    // ---- fixtures: payloads captured from Nothing Headphone (1), firmware 1.0.1.81 ----

    fn rx(cmd: u16, p: &[u8]) -> Option<Message> {
        parse(&Frame {
            cmd,
            fsn: 0,
            payload: p.to_vec(),
        })
    }

    #[test]
    fn captured_full_frames_decode() {
        // Raw RX frame (CRC included) for the in-ear read reply.
        let raw = [
            0x55, 0x60, 0x01, 0x0E, 0x40, 0x13, 0x00, 0x06, 0x09, 0x01, 0x00, 0x02, 0x01, 0x07,
            0x01, 0x09, 0x01, 0x0A, 0x01, 0x0B, 0x00, 0x0E, 0x01, 0x12, 0x01, 0x15, 0x01, 0xA6,
            0xB3,
        ];
        let f = Decoder::default().push(&raw);
        assert_eq!(f.len(), 1);
        assert_eq!(parse(&f[0]), Some(Message::InEar(false)));
    }

    #[test]
    fn captured_in_ear_list_reads_id_one_not_position() {
        let list = [
            0x09, 0x01, 0x00, 0x02, 0x01, 0x07, 0x01, 0x09, 0x01, 0x0A, 0x01, 0x0B, 0x00, 0x0E,
            0x01, 0x12, 0x01, 0x15, 0x01,
        ];
        assert_eq!(rx(0x400E, &list), Some(Message::InEar(false)));
        let mut on = list;
        on[2] = 1;
        assert_eq!(rx(0x400E, &on), Some(Message::InEar(true)));
        // truncated list must not panic or invent a value
        assert_eq!(rx(0x400E, &list[..2]), None);
        assert_eq!(rx(0x400E, &[]), None);
    }

    #[test]
    fn captured_anc_replies_and_notifications() {
        let anc = |m| Some(Message::Anc(m));
        assert_eq!(rx(0x401E, &[1, 1, 0, 2, 1, 0]), anc(Anc::High));
        assert_eq!(rx(0x401E, &[1, 2, 0, 2, 2, 0]), anc(Anc::Mid));
        assert_eq!(rx(0x401E, &[1, 4, 0, 2, 4, 0]), anc(Anc::Adaptive));
        assert_eq!(rx(0x401E, &[1, 5, 0, 2, 4, 0]), anc(Anc::Off));
        assert_eq!(rx(0x401E, &[1, 7, 0, 2, 4, 0]), anc(Anc::Transparency));
        for (p, a) in [
            ([1, 7, 0], Anc::Transparency),
            ([1, 1, 0], Anc::High),
            ([1, 2, 0], Anc::Mid),
            ([1, 4, 0], Anc::Adaptive),
            ([1, 5, 0], Anc::Off),
        ] {
            assert_eq!(rx(0xE003, &p), anc(a));
        }
    }

    #[test]
    fn captured_misc_replies() {
        let b = |p: &[u8]| match rx(0x4007, p) {
            Some(Message::Battery(b)) => b,
            _ => panic!("not battery"),
        };
        assert_eq!(
            b(&[1, 6, 0x3C]).single,
            Some(Cell {
                percent: 60,
                charging: false
            })
        );
        assert_eq!(
            rx(0x4042, &[0x31, 0x2E, 0x30, 0x2E, 0x31, 0x2E, 0x38, 0x31]),
            Some(Message::Firmware("1.0.1.81".into()))
        );
        for (p, e) in [
            (0u8, Eq::Balanced),
            (1, Eq::Voice),
            (2, Eq::MoreTreble),
            (3, Eq::MoreBass),
        ] {
            assert_eq!(rx(0x401F, &[p]), Some(Message::Eq(e)));
        }
        // 0xC00C is the colour id (`09` on the Headphone (1)); not a model.
        assert_eq!(rx(0x400C, &[0x09]), None);
        // write acks and the unidentified 0x4002 event are ignored
        assert_eq!(rx(0x7004, &[]), None);
        assert_eq!(rx(0x700F, &[0]), None);
        assert_eq!(rx(0x4002, &[1, 6, 0]), None);
    }

    #[test]
    fn captured_write_frames_match_encoder() {
        // TX frames from the log, FSN included.
        assert_eq!(
            Request::SetAnc(Anc::Transparency).encode(0x0B),
            [
                0x55, 0x60, 0x01, 0x0F, 0xF0, 0x03, 0x00, 0x0B, 0x01, 0x07, 0x00, 0xF9, 0xAF
            ]
        );
        assert_eq!(
            Request::SetEq(Eq::MoreBass).encode(0x23),
            [
                0x55, 0x60, 0x01, 0x10, 0xF0, 0x01, 0x00, 0x23, 0x03, 0xC5, 0x03
            ]
        );
        assert_eq!(
            Request::SetInEar(false).encode(0x07),
            [
                0x55, 0x60, 0x01, 0x04, 0xF0, 0x03, 0x00, 0x07, 0x01, 0x01, 0x00, 0xB8, 0xEC
            ]
        );
        assert_eq!(Request::Model.encode(1)[3..5], [0x1C, 0xC0],);
    }
}
