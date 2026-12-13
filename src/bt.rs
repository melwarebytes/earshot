//! Windows Bluetooth (RFCOMM) transport. A background thread owns the link,
//! reconnects with backoff and talks to the UI over two channels.
//! Device bytes only ever reach `protocol::Decoder`; no unwrap on I/O results.

use crate::protocol::{Decoder, Message, Model, Request, next_fsn, parse};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Devices::Bluetooth::Rfcomm::{RfcommDeviceService, RfcommServiceId};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Networking::Sockets::StreamSocket;
use windows::Storage::Streams::{DataReader, DataWriter, InputStreamOptions};
use windows::core::GUID;

const SERVICE_UUID: u128 = 0xAEAC4A03_DFF5_498F_843A_34487CF133EB;
const LOG_MAX: u64 = 1 << 20;

#[derive(Debug)]
pub enum Event {
    Connected { name: String, model: Model },
    Msg(Message),
    Disconnected(String),
}

pub struct Link {
    pub events: Receiver<Event>,
    pub cmds: Sender<Request>,
    /// The link thread; ends once `cmds` is dropped and queued commands are written.
    pub thread: Option<thread::JoinHandle<()>>,
}

/// `session` returns this when the UI side is gone: the link thread then exits.
const UI_CLOSED: &str = "ui closed";

pub fn start(debug: bool) -> Link {
    if debug {
        init_log();
    }
    let (etx, events) = mpsc::channel();
    let (cmds, crx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("bt".into())
        .spawn(move || run(&etx, &crx));
    if let Err(e) = &spawned {
        log_note(&format!("cannot start bt thread: {e}"));
    }
    Link {
        events,
        cmds,
        thread: spawned.ok(),
    }
}

fn run(tx: &Sender<Event>, rx: &Receiver<Request>) {
    let mut backoff = Duration::from_secs(2);
    loop {
        let (reason, was_connected) = match connect() {
            Ok((sock, name)) => {
                log_note(&format!("connect ok: {name:?}"));
                (session(tx, rx, &sock, &name), true)
            }
            Err(e) => {
                log_note(&format!("connect err: {e}"));
                (e, false)
            }
        };
        log_note(&format!("disconnected: {reason}"));
        let ui_gone = reason == UI_CLOSED;
        if tx.send(Event::Disconnected(reason)).is_err() || ui_gone {
            return;
        }
        backoff = if was_connected {
            Duration::from_secs(2)
        } else {
            (backoff * 2).min(Duration::from_secs(30))
        };
        // UI gone is detected by the failed send above.
        thread::sleep(backoff);
        while rx.try_recv().is_ok() {} // drop commands queued while offline
    }
}

fn s(e: windows::core::Error) -> String {
    e.to_string()
}

fn connect() -> Result<(StreamSocket, String), String> {
    let id = RfcommServiceId::FromUuid(GUID::from_u128(SERVICE_UUID)).map_err(s)?;
    let sel = RfcommDeviceService::GetDeviceSelector(&id).map_err(s)?;
    let found = DeviceInformation::FindAllAsyncAqsFilter(&sel)
        .map_err(s)?
        .join()
        .map_err(s)?;
    let mut last = "no paired device offers the service".to_string();
    for info in found {
        match open(&info) {
            Ok(x) => return Ok(x),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn open(info: &DeviceInformation) -> Result<(StreamSocket, String), String> {
    let svc = RfcommDeviceService::FromIdAsync(&info.Id().map_err(s)?)
        .map_err(s)?
        .join()
        .map_err(s)?;
    let name = svc
        .Device()
        .and_then(|d| d.Name())
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let sock = StreamSocket::new().map_err(s)?;
    sock.ConnectAsync(
        &svc.ConnectionHostName().map_err(s)?,
        &svc.ConnectionServiceName().map_err(s)?,
    )
    .map_err(s)?
    .join()
    .map_err(s)?;
    Ok((sock, name))
}

/// Settings-page reads, only for what the model is known to support.
fn settings_requests(m: Model) -> Vec<Request> {
    let mut v = Vec::new();
    if m.has_dual() {
        v.push(Request::GetDual);
    }
    if !m.codecs().is_empty() {
        v.push(Request::GetCodec);
    }
    if !m.slots().is_empty() {
        v.push(Request::GetControls);
    }
    if m.has_find() {
        v.push(Request::GetFind);
    }
    v
}

fn init_requests(m: Model) -> Vec<Request> {
    // Recognised but unsupported models are sent nothing.
    if !m.supported {
        return Vec::new();
    }
    let mut v = vec![Request::Model, Request::Firmware, Request::Battery];
    // Only ask for what the model has; unknown models get the generic set.
    if m.anc.is_some() {
        v.push(Request::GetAnc);
    }
    if !m.eq.is_empty() {
        v.push(Request::GetEq);
    }
    if m.in_ear.asks() {
        v.push(Request::GetInEar);
    }
    if m.low_lag.asks() {
        v.push(Request::GetLowLag);
    }
    v.extend(settings_requests(m));
    v
}

/// The model the device itself reports wins; the name is only the fallback.
fn resolve(by_name: Model, by_id: Option<Model>) -> Model {
    by_id.filter(|m| m.is_known()).unwrap_or(by_name)
}

/// Init requests for `m` that have not been sent yet. Empty for unsupported models.
fn pending(m: Model, sent: &[Request]) -> Vec<Request> {
    init_requests(m)
        .into_iter()
        .filter(|r| !sent.contains(r))
        .collect()
}

/// Runs until the link drops; returns the reason.
fn session(tx: &Sender<Event>, rx: &Receiver<Request>, sock: &StreamSocket, name: &str) -> String {
    let model = Model::from_name(name);
    log_note(&format!("model from name: {model:?}"));
    if tx
        .send(Event::Connected {
            name: name.to_string(),
            model,
        })
        .is_err()
    {
        return UI_CLOSED.into();
    }
    let result = (|| -> Result<(), String> {
        let reader = DataReader::CreateDataReader(&sock.InputStream().map_err(s)?).map_err(s)?;
        reader
            .SetInputStreamOptions(InputStreamOptions::Partial)
            .map_err(s)?;
        let writer = DataWriter::CreateDataWriter(&sock.OutputStream().map_err(s)?).map_err(s)?;

        let dead = Arc::new(AtomicBool::new(false));
        let (rtx, rdead) = (tx.clone(), dead.clone());
        let (mtx, model_rx) = mpsc::channel::<Model>();
        let reader_thread = thread::spawn(move || {
            let mut dec = Decoder::default();
            loop {
                let n = match reader.LoadAsync(512).and_then(|op| op.join()) {
                    Ok(n) if n > 0 => n as usize,
                    _ => break,
                };
                let mut buf = vec![0u8; n];
                if reader.ReadBytes(&mut buf).is_err() {
                    break;
                }
                log_frame("RX", &buf);
                for f in dec.push(&buf) {
                    let Some(m) = parse(&f) else {
                        log_note(&format!(
                            "rx cmd=0x{:04X} fsn={} payload={} (not decoded)",
                            f.cmd,
                            f.fsn,
                            hex(&f.payload)
                        ));
                        continue;
                    };
                    log_note(&format!("rx cmd=0x{:04X} -> {m:?}", f.cmd));
                    if let Message::Model(id) = &m {
                        let _ = mtx.send(*id);
                    }
                    if rtx.send(Event::Msg(m)).is_err() {
                        break;
                    }
                }
            }
            rdead.store(true, Ordering::SeqCst);
        });

        let mut fsn = 0u8;
        let mut send = |req: &Request| -> Result<(), String> {
            fsn = next_fsn(fsn);
            let bytes = req.encode(fsn);
            log_frame("TX", &bytes);
            log_note(&format!("tx {req:?}"));
            writer.WriteBytes(&bytes).map_err(s)?;
            writer.StoreAsync().map_err(s)?.join().map_err(s)?;
            Ok(())
        };

        let outcome = (|| {
            // Requests queued before or during the connect belong to an older link.
            while rx.try_recv().is_ok() {}
            // Ask who we are first, so a renamed device still gets the right requests.
            send(&Request::Model)?;
            let mut sent = vec![Request::Model];
            let id = model_rx.recv_timeout(Duration::from_millis(1500)).ok();
            let mut cur = resolve(model, id);
            log_note(&format!("model resolved: {cur:?}"));
            for r in pending(cur, &sent) {
                send(&r)?;
                sent.push(r);
            }
            loop {
                // A different id can still arrive later: ask only for what is new.
                while let Ok(m) = model_rx.try_recv() {
                    if m.is_known() && m != cur {
                        cur = m;
                        log_note(&format!("model changed: {cur:?}"));
                        for r in pending(cur, &sent) {
                            send(&r)?;
                            sent.push(r);
                        }
                    }
                }
                match rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(_) if !cur.supported => {} // unsupported: nothing is ever sent
                    Ok(req) => {
                        send(&req)?;
                        if let Some(c) = req.confirm() {
                            send(&c)?;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if dead.load(Ordering::SeqCst) {
                            return Err("connection closed".to_string());
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return Err(UI_CLOSED.to_string()),
                }
            }
        })();
        let _ = sock.Close();
        let _ = reader_thread.join();
        outcome
    })();
    result.err().unwrap_or_else(|| "closed".into())
}

// ---- debug log: raw frames as hex in %LOCALAPPDATA%\earshot\earshot-debug.log, ~1 MB cap ----

struct Log {
    file: File,
    size: u64,
}

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

fn init_log() {
    let Some(dir) =
        std::env::var_os("LOCALAPPDATA").map(|d| std::path::Path::new(&d).join("earshot"))
    else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(file) = File::create(dir.join("earshot-debug.log")) {
        let _ = LOG.set(Mutex::new(Log { file, size: 0 }));
    }
}

fn log_line(line: &str) {
    let Some(m) = LOG.get() else { return };
    let Ok(mut l) = m.lock() else { return };
    if l.size > LOG_MAX {
        // ponytail: truncate-on-full loses history; swap to two rotating files if that hurts.
        if l.file.set_len(0).is_err() || l.file.seek(SeekFrom::Start(0)).is_err() {
            return;
        }
        l.size = 0;
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("{secs} {line}\n");
    if l.file.write_all(line.as_bytes()).is_ok() {
        l.size += line.len() as u64;
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut h = String::with_capacity(bytes.len() * 3);
    for b in bytes {
        let _ = write!(h, "{b:02X} ");
    }
    h.trim_end().to_string()
}

fn log_frame(dir: &str, bytes: &[u8]) {
    if LOG.get().is_some() {
        log_line(&format!("{dir} {}", hex(bytes)));
    }
}

fn log_note(msg: &str) {
    log_line(&format!("-- {msg}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use Request as R;

    fn reqs(id: &str) -> Vec<Request> {
        init_requests(Model::from_id(id))
    }

    /// The verified models and the generic fallback must keep asking for exactly these.
    #[test]
    fn verified_models_requests_unchanged() {
        let head = [R::Model, R::Firmware, R::Battery, R::GetAnc, R::GetEq];
        let settings = [R::GetDual, R::GetCodec, R::GetControls];
        assert_eq!(
            reqs("B155"),
            [&head[..], &[R::GetLowLag], &settings].concat()
        );
        assert_eq!(
            reqs("B170"),
            [&head[..], &[R::GetInEar], &settings, &[R::GetFind]].concat()
        );
        assert_eq!(
            init_requests(Model::default()),
            [&head[..], &[R::GetInEar, R::GetLowLag]].concat()
        );
    }

    #[test]
    fn settings_reads_only_for_models_with_settings() {
        for t in ["B181", "B168", "B174", "B192", "E494"] {
            assert!(settings_requests(Model::from_id(t)).is_empty(), "{t}");
            assert!(
                !reqs(t)
                    .iter()
                    .any(|r| matches!(r, R::GetDual | R::GetCodec | R::GetControls | R::GetFind))
            );
        }
    }

    #[test]
    fn renamed_speaker_gets_nothing_after_model() {
        // Name is unknown (generic), the id then says E494.
        let cur = resolve(Model::from_name("My speaker"), Some(Model::from_id("E494")));
        assert_eq!(cur, Model::from_id("E494"));
        assert!(pending(cur, &[R::Model]).is_empty());
    }

    #[test]
    fn id_after_unknown_name_gives_that_models_set() {
        let cur = resolve(Model::from_name("My buds"), Some(Model::from_id("B181")));
        let mut all = vec![R::Model];
        all.extend(pending(cur, &[R::Model]));
        assert_eq!(all, reqs("B181"));
        // No id answer: the name decides.
        assert_eq!(
            resolve(Model::from_id("B155"), None),
            Model::from_id("B155")
        );
    }

    /// Settings reads are part of the pending set, so a late id still gets them.
    #[test]
    fn late_model_change_asks_only_for_the_new() {
        let sent = init_requests(Model::default());
        let new = pending(Model::from_id("B155"), &sent);
        assert_eq!(new, [R::GetDual, R::GetCodec, R::GetControls]);
        assert_eq!(
            pending(Model::from_id("B170"), &[R::Model]),
            reqs("B170")[1..]
        );
    }

    #[test]
    fn requests_follow_the_model() {
        assert!(!reqs("B174").contains(&R::GetAnc)); // no noise control
        assert!(!reqs("B168").contains(&R::GetEq)); // Dirac preset family
        assert!(reqs("E494").is_empty()); // unsupported: nothing sent
    }
}
