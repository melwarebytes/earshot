#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bt;
mod models;
mod place;
mod protocol;
mod ui;

use eframe::egui;
use protocol::{Anc, Battery, Cell, Codec, Control, Eq, Message, Model, Request};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

static SHOWN: AtomicBool = AtomicBool::new(false);
/// The popup has been focused since it was shown (so a later focus loss means "click outside").
static HAD_FOCUS: AtomicBool = AtomicBool::new(false);
/// When the popup last hid itself on focus loss; stops the tray click that caused it from reopening it.
/// Set by the tray Quit item so the close handler lets the window really close.
static QUITTING: AtomicBool = AtomicBool::new(false);
static BLUR_HID: Mutex<Option<Instant>> = Mutex::new(None);

fn just_blur_hid() -> bool {
    BLUR_HID
        .lock()
        .is_ok_and(|t| t.is_some_and(|t| t.elapsed() < Duration::from_millis(300)))
}

#[derive(Default)]
pub struct Device {
    pub name: String,
    pub model: Model,
    pub battery: Battery,
    pub anc: Option<Anc>,
    /// Last noise-cancelling level, restored when the user taps "Noise cancelling".
    pub last_nc: Option<Anc>,
    pub eq: Option<Eq>,
    pub in_ear: Option<bool>,
    pub low_lag: Option<bool>,
    pub firmware: Option<String>,
    pub dual: Option<bool>,
    pub codec: Option<Codec>,
    pub controls: Option<Vec<Control>>,
    pub find: Option<bool>,
}

impl Device {
    /// True once the device answered at least one settings read.
    pub fn has_settings(&self) -> bool {
        self.model.has_settings()
            && (self.dual.is_some()
                || self.codec.is_some()
                || self.controls.is_some()
                || self.find.is_some())
    }

    /// Switch to a newly identified model and drop any state it cannot show.
    fn set_model(&mut self, m: Model) {
        self.model = m;
        let keep_anc = m.anc.is_some_and(|c| {
            self.anc.is_some_and(|a| match a {
                Anc::Transparency => c.transparency,
                Anc::Off => c.off,
                a => c.levels.contains(&a),
            })
        });
        if !keep_anc {
            self.anc = None;
        }
        self.last_nc = self
            .last_nc
            .filter(|a| m.anc.is_some_and(|c| c.levels.contains(a)));
        if m.eq.is_empty() {
            self.eq = None;
        }
        if !m.in_ear.asks() {
            self.in_ear = None;
        }
        if !m.low_lag.asks() {
            self.low_lag = None;
        }
        if !m.has_dual() {
            self.dual = None;
        }
        if self.codec.is_some_and(|c| !m.codecs().contains(&c)) {
            self.codec = None;
        }
        if m.slots().is_empty() {
            self.controls = None;
        }
        if !m.has_find() {
            self.find = None;
        }
    }
}

struct App {
    events: Receiver<bt::Event>,
    cmds: Sender<protocol::Request>,
    /// The bt thread, joined (bounded) on exit so queued writes reach the device.
    bt_thread: Option<std::thread::JoinHandle<()>>,
    device: Option<Device>,
    /// None until the first disconnect report: shown as "Connecting...".
    status: Option<String>,
    height: f32,
    tip: String,
    /// `--show`: stay open on focus loss (for screenshots).
    pinned: bool,
    demo: bool,
    first: bool,
    tray: TrayIcon,
    /// Settings view is open instead of the main view.
    settings: bool,
    was_shown: bool,
    /// Set when a codec switch was sent: the link is expected to drop and return.
    reconnecting: Option<Instant>,
    /// When the find-device tone was started from here (auto-stops after a minute).
    find_since: Option<Instant>,
}

/// How long a started find-device tone may ring before we stop it.
const FIND_MAX: Duration = Duration::from_secs(60);
/// How long after a codec switch a disconnect is reported as "Reconnecting".
const RECONNECT_WINDOW: Duration = Duration::from_secs(60);

fn set_shown(ctx: &egui::Context, show: bool) {
    SHOWN.store(show, Ordering::SeqCst);
    HAD_FOCUS.store(false, Ordering::SeqCst);
    if show {
        place::show(ctx, ui::W);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, debug: bool, pinned: bool) -> Self {
        ui::setup(&cc.egui_ctx);
        let menu = Menu::new();
        let open = MenuItem::new("Open", true, None);
        let quit = MenuItem::new("Quit", true, None);
        menu.append_items(&[&open, &quit]).expect("menu");
        let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
        let tray = TrayIconBuilder::new()
            .with_icon(ui::icon(ui::light_taskbar()))
            .with_tooltip("Earshot")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .expect("tray icon");

        let ctx = cc.egui_ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                let shown = SHOWN.load(Ordering::SeqCst);
                if shown || !just_blur_hid() {
                    set_shown(&ctx, !shown);
                }
            }
        }));
        let ctx = cc.egui_ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if e.id == quit_id {
                // Close the window so the event loop ends and the tray icon is dropped.
                QUITTING.store(true, Ordering::SeqCst);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if e.id == open_id {
                set_shown(&ctx, true);
            }
        })));

        // EARSHOT_DEMO=<buds|headphone|model id like B181>[-off|-transparency|-low|-mid|-adaptive]: canned device for screenshots and layout checks.
        let cell = |percent, charging| Some(Cell { percent, charging });
        let device = env_value("EARSHOT_DEMO").map(|k| {
            let (kind, mode) = k.split_once('-').unwrap_or((&k, "high"));
            let model = Model::from_id(match kind {
                "buds" => "B155",
                "headphone" => "B170",
                id => id,
            });
            let anc = match mode {
                "off" => Anc::Off,
                "transparency" => Anc::Transparency,
                "low" => Anc::Low,
                "mid" => Anc::Mid,
                "adaptive" => Anc::Adaptive,
                _ => Anc::High,
            };
            let name = match kind {
                "buds" => "Nothing Ear (2)",
                "headphone" => "Nothing Headphone (1)",
                _ => model.names.first().copied().unwrap_or(model.id),
            };
            Device {
                name: name.into(),
                model,
                battery: if model.single {
                    Battery {
                        single: cell(60, true),
                        ..Battery::default()
                    }
                } else {
                    Battery {
                        left: cell(82, false),
                        right: cell(76, false),
                        case: cell(12, true),
                        single: None,
                    }
                },
                anc: Some(anc),
                eq: Some(Eq::Balanced),
                in_ear: Some(true),
                low_lag: model.low_lag.asks().then_some(false),
                firmware: Some("1.0.0".into()),
                dual: model.has_dual().then_some(true),
                codec: (!model.codecs().is_empty()).then_some(if model.single {
                    Codec::Ldac
                } else {
                    Codec::Aac
                }),
                controls: model.has_settings().then(|| model.default_controls()),
                find: model.has_find().then_some(false),
                ..Device::default()
            }
        });
        let device_is_demo = device.is_some();
        let (cmds, events, bt_thread) = if device_is_demo {
            // Demo: no bluetooth link; both channel peers are dropped so sends fail harmlessly.
            (
                std::sync::mpsc::channel().0,
                std::sync::mpsc::channel().1,
                None,
            )
        } else {
            // Forward bt events through a thread that wakes the UI, so the tray
            // tooltip stays current while the popup is hidden.
            let link = bt::start(debug);
            let (etx, events) = std::sync::mpsc::channel();
            let wake = cc.egui_ctx.clone();
            let bt_events = link.events;
            std::thread::spawn(move || {
                while let Ok(ev) = bt_events.recv() {
                    if etx.send(ev).is_err() {
                        break;
                    }
                    wake.request_repaint();
                }
            });
            (link.cmds, events, link.thread)
        };
        Self {
            events,
            cmds,
            bt_thread,
            device,
            status: None,
            height: 300.0,
            tip: "Earshot".into(),
            pinned,
            demo: device_is_demo,
            first: true,
            tray,
            // EARSHOT_DEMO_VIEW=settings opens the settings page (for screenshots).
            settings: device_is_demo
                && env_value("EARSHOT_DEMO_VIEW").as_deref() == Some("settings"),
            was_shown: false,
            reconnecting: None,
            find_since: None,
        }
    }

    fn poll(&mut self) {
        while let Ok(ev) = self.events.try_recv() {
            if self.demo {
                continue;
            }
            match ev {
                bt::Event::Connected { name, model } => {
                    self.reconnecting = None;
                    self.device = Some(Device {
                        name,
                        model,
                        ..Device::default()
                    });
                }
                bt::Event::Disconnected(why) => {
                    self.device = None;
                    self.find_since = None;
                    let codec_switch = self
                        .reconnecting
                        .is_some_and(|t| t.elapsed() < RECONNECT_WINDOW);
                    self.status = Some(if codec_switch {
                        ui::RECONNECTING.into()
                    } else {
                        why
                    });
                }
                bt::Event::Msg(m) => {
                    if let Some(d) = &mut self.device {
                        match m {
                            Message::Model(m) if m.is_known() => d.set_model(m),
                            Message::Model(_) => {}
                            Message::Firmware(f) => d.firmware = Some(f),
                            Message::Battery(b) => d.battery.merge(b),
                            Message::Anc(a) => {
                                d.anc = Some(a);
                                if ui::is_nc(a) {
                                    d.last_nc = Some(a);
                                }
                            }
                            Message::Eq(e) => d.eq = Some(e),
                            Message::InEar(v) => d.in_ear = Some(v),
                            Message::LowLag(v) => d.low_lag = Some(v),
                            Message::Dual(v) => d.dual = Some(v),
                            Message::Codec(c) => {
                                d.codec = Some(c);
                                self.reconnecting = None;
                            }
                            Message::Controls(l) => d.controls = Some(l),
                            Message::Find(v) => d.find = Some(v),
                        }
                    }
                }
            }
        }
        let tip = ui::tooltip(self.device.as_ref());
        if tip != self.tip {
            let _ = self.tray.set_tooltip(Some(&tip)); // cosmetic only
            self.tip = tip;
        }
    }
}

impl Drop for App {
    /// Quit: stop a ringing find tone, then let the bt thread write it out (at most 1 s).
    fn drop(&mut self) {
        if self.find_since.take().is_some() {
            let _ = self.cmds.send(Request::SetFind(false));
        }
        // Dropping our sender tells the bt thread to flush what is queued and exit.
        self.cmds = std::sync::mpsc::channel().0;
        if let Some(h) = self.bt_thread.take() {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = h.join();
                let _ = tx.send(());
            });
            let _ = rx.recv_timeout(Duration::from_secs(1));
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Runs even while the popup is hidden, so state and the tray tooltip stay current.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        if ctx.input(|i| i.viewport().close_requested()) && !QUITTING.load(Ordering::SeqCst) {
            // Alt+F4 / system close: hide to the tray; quitting is the tray menu's job.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            set_shown(ctx, false);
        }
        // Closing the popup returns to the main view and silences a running find tone.
        let shown = SHOWN.load(Ordering::SeqCst);
        if self.was_shown && !shown {
            self.settings = false;
        }
        self.was_shown = shown;
        let expired = self.find_since.is_some_and(|t| t.elapsed() > FIND_MAX);
        if (!shown || expired || QUITTING.load(Ordering::SeqCst))
            && self.find_since.take().is_some()
        {
            if let Some(d) = &mut self.device {
                d.find = Some(false);
            }
            let _ = self.cmds.send(Request::SetFind(false));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.first {
            self.first = false;
            if self.pinned {
                set_shown(&ctx, true);
            }
        }
        if SHOWN.load(Ordering::SeqCst) {
            ctx.request_repaint_after(Duration::from_millis(250));
            let focused = ui.input(|i| i.viewport().focused);
            if focused == Some(true) {
                HAD_FOCUS.store(true, Ordering::SeqCst);
            }
            let blurred = focused == Some(false) && HAD_FOCUS.load(Ordering::SeqCst);
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc || (blurred && !self.pinned) {
                if blurred && let Ok(mut t) = BLUR_HID.lock() {
                    *t = Some(Instant::now());
                }
                set_shown(&ctx, false);
            }
        }
        let (out, h) = ui::draw(
            ui,
            &mut self.device,
            self.status.as_deref(),
            &mut self.settings,
        );
        if (h - self.height).abs() > 0.5 {
            self.height = h;
            place::set_height(&ctx, ui::W, h);
        }
        for r in out {
            match &r {
                Request::SetCodec(_) => self.reconnecting = Some(Instant::now()),
                Request::SetFind(on) => self.find_since = on.then(Instant::now),
                _ => {}
            }
            let _ = self.cmds.send(r); // bt thread gone: nothing useful to do
        }
    }
}

/// Env var value, treating unset, "", "0" and "false" as off.
fn env_value(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !matches!(v.as_str(), "" | "0" | "false"))
}

fn main() -> eframe::Result {
    let flag = |f: &str| std::env::args().any(|a| a == f);
    let debug = flag("--debug") || std::env::var_os("EARSHOT_DEBUG").is_some();
    let pinned = flag("--show") || env_value("EARSHOT_SHOW").is_some();
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([ui::W, 300.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
        .with_visible(pinned);
    eframe::run_native(
        "Earshot",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| Ok(Box::new(App::new(cc, debug, pinned)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_change_clears_what_the_model_cannot_show() {
        let mut d = Device {
            anc: Some(Anc::Mid),
            last_nc: Some(Anc::Mid),
            eq: Some(Eq::Balanced),
            in_ear: Some(true),
            low_lag: Some(false),
            ..Device::default()
        };
        d.set_model(Model::from_id("B181")); // low and high only
        assert_eq!((d.anc, d.last_nc), (None, None));
        assert!(d.eq.is_some() && d.in_ear.is_some() && d.low_lag.is_some());
        d.anc = Some(Anc::High);
        d.set_model(Model::from_id("B181"));
        assert_eq!(d.anc, Some(Anc::High));
        d.set_model(Model::from_id("B168")); // Dirac: no equaliser
        assert!(d.eq.is_none());
        d.set_model(Model::from_id("B174")); // no noise control
        assert!(d.anc.is_none());
    }

    #[test]
    fn model_change_clears_settings_state() {
        let hp = Model::from_id("B170");
        let mut d = Device {
            model: hp,
            dual: Some(true),
            codec: Some(Codec::Ldac),
            controls: Some(hp.default_controls()),
            find: Some(true),
            ..Device::default()
        };
        assert!(d.has_settings());
        // Ear (2): keeps dual and controls, loses find; LDAC is not on its list.
        d.set_model(Model::from_id("B155"));
        assert!(d.dual.is_some() && d.controls.is_some());
        assert!((d.codec, d.find) == (None, None));
        // A model without settings drops them all and hides the gear.
        d.codec = Some(Codec::Aac);
        d.set_model(Model::from_id("B181"));
        assert!(d.dual.is_none() && d.codec.is_none() && d.controls.is_none());
        assert!(!d.has_settings());
    }
}
