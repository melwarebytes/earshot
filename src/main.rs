#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bt;
mod place;
mod protocol;
mod ui;

use eframe::egui;
use protocol::{Anc, Battery, Cell, Eq, Message, Model};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

static SHOWN: AtomicBool = AtomicBool::new(false);
/// The popup has been focused since it was shown (so a later focus loss means "click outside").
static HAD_FOCUS: AtomicBool = AtomicBool::new(false);
/// When the popup last hid itself on focus loss; stops the tray click that caused it from reopening it.
static BLUR_HID_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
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
}

struct App {
    link: bt::Link,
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
}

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
            .with_icon(ui::icon())
            .with_tooltip("budbar")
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
                let just_hid = now_ms().saturating_sub(BLUR_HID_MS.load(Ordering::SeqCst)) < 300;
                if shown || !just_hid {
                    set_shown(&ctx, !shown);
                }
            }
        }));
        let ctx = cc.egui_ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if e.id == quit_id {
                std::process::exit(0);
            } else if e.id == open_id {
                set_shown(&ctx, true);
            }
        })));

        // BUDBAR_DEMO=buds|headphone: canned device for screenshots and layout checks.
        let cell = |percent, charging| Some(Cell { percent, charging });
        let device = std::env::var("BUDBAR_DEMO").ok().map(|k| {
            let buds = k == "buds";
            Device {
                name: if buds {
                    "Nothing Ear (2)"
                } else {
                    "Nothing Headphone (1)"
                }
                .into(),
                model: if buds { Model::Ear2 } else { Model::Headphone1 },
                battery: if buds {
                    Battery {
                        left: cell(82, false),
                        right: cell(76, false),
                        case: cell(12, true),
                        single: None,
                    }
                } else {
                    Battery {
                        single: cell(60, true),
                        ..Battery::default()
                    }
                },
                anc: Some(Anc::High),
                eq: Some(Eq::Balanced),
                in_ear: Some(true),
                low_lag: Some(false),
                firmware: Some("1.0.0".into()),
                ..Device::default()
            }
        });
        let device_is_demo = device.is_some();
        Self {
            link: bt::start(debug),
            device,
            status: None,
            height: 300.0,
            tip: "budbar".into(),
            pinned,
            demo: device_is_demo,
            first: true,
            tray,
        }
    }

    fn poll(&mut self) {
        while let Ok(ev) = self.link.events.try_recv() {
            if self.demo {
                continue;
            }
            match ev {
                bt::Event::Connected { name, model } => {
                    self.device = Some(Device {
                        name,
                        model,
                        ..Device::default()
                    });
                }
                bt::Event::Disconnected(why) => {
                    self.device = None;
                    self.status = Some(why);
                }
                bt::Event::Msg(m) => {
                    if let Some(d) = &mut self.device {
                        match m {
                            Message::Model(m) if m != Model::Unknown => d.model = m,
                            Message::Model(_) => {}
                            Message::Firmware(f) => d.firmware = Some(f),
                            Message::Battery(b) => d.battery.merge(b),
                            Message::Anc(a) => d.anc = Some(a),
                            Message::Eq(e) => d.eq = Some(e),
                            Message::InEar(v) => d.in_ear = Some(v),
                            Message::LowLag(v) => d.low_lag = Some(v),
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

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.first {
            self.first = false;
            if self.pinned {
                set_shown(&ctx, true);
            }
        }
        self.poll();
        if SHOWN.load(Ordering::SeqCst) {
            ctx.request_repaint_after(Duration::from_millis(250));
            let focused = ui.input(|i| i.viewport().focused);
            if focused == Some(true) {
                HAD_FOCUS.store(true, Ordering::SeqCst);
            }
            let blurred = focused == Some(false) && HAD_FOCUS.load(Ordering::SeqCst);
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc || (blurred && !self.pinned) {
                if blurred {
                    BLUR_HID_MS.store(now_ms(), Ordering::SeqCst);
                }
                set_shown(&ctx, false);
            }
        }
        let (out, h) = ui::draw(ui, &mut self.device, self.status.as_deref());
        if (h - self.height).abs() > 0.5 {
            self.height = h;
            place::set_height(&ctx, ui::W, h);
        }
        for r in out {
            let _ = self.link.cmds.send(r); // bt thread gone: nothing useful to do
        }
    }
}

fn main() -> eframe::Result {
    let flag = |f: &str| std::env::args().any(|a| a == f);
    let debug = flag("--debug") || std::env::var_os("BUDBAR_DEBUG").is_some();
    let pinned = flag("--show") || std::env::var_os("BUDBAR_SHOW").is_some();
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([ui::W, 300.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
        .with_visible(pinned);
    eframe::run_native(
        "budbar",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| Ok(Box::new(App::new(cc, debug, pinned)))),
    )
}
