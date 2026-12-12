#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bt;
mod protocol;

use eframe::egui;
use protocol::{Anc, Battery, Cell, Eq, Message, Model, Request};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const SIZE: egui::Vec2 = egui::vec2(300.0, 340.0);
/// Gap kept from the screen edges; assumes a standard-height taskbar.
// ponytail: fixed margin, query the real work area (SPI_GETWORKAREA) if it ever matters.
const MARGIN: egui::Vec2 = egui::vec2(12.0, 60.0);

/// Used until egui reports the real monitor size.
const FALLBACK_MONITOR: egui::Vec2 = egui::vec2(1920.0, 1080.0);

static SHOWN: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Device {
    name: String,
    model: Model,
    battery: Battery,
    anc: Option<Anc>,
    eq: Option<Eq>,
    in_ear: Option<bool>,
    low_lag: Option<bool>,
    firmware: Option<String>,
}

struct App {
    link: bt::Link,
    device: Option<Device>,
    status: String,
    _tray: TrayIcon,
}

fn icon() -> tray_icon::Icon {
    const N: u32 = 32;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let inside = dx * dx + dy * dy <= 14.0 * 14.0;
            rgba.extend_from_slice(&if inside {
                [90, 170, 255, 255]
            } else {
                [0, 0, 0, 0]
            });
        }
    }
    tray_icon::Icon::from_rgba(rgba, N, N).expect("valid icon buffer")
}

fn set_shown(ctx: &egui::Context, show: bool, monitor: egui::Vec2) {
    SHOWN.store(show, Ordering::SeqCst);
    if show {
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
            egui::pos2(monitor.x, monitor.y) - SIZE - MARGIN,
        ));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, debug: bool) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let menu = Menu::new();
        let open = MenuItem::new("Open", true, None);
        let quit = MenuItem::new("Quit", true, None);
        menu.append_items(&[&open, &quit]).expect("menu");
        let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
        let tray = TrayIconBuilder::new()
            .with_icon(icon())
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
                let m = ctx
                    .input(|i| i.viewport().monitor_size)
                    .unwrap_or(FALLBACK_MONITOR);
                set_shown(&ctx, !SHOWN.load(Ordering::SeqCst), m);
            }
        }));
        let ctx = cc.egui_ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if e.id == quit_id {
                std::process::exit(0);
            } else if e.id == open_id {
                let m = ctx
                    .input(|i| i.viewport().monitor_size)
                    .unwrap_or(FALLBACK_MONITOR);
                set_shown(&ctx, true, m);
            }
        })));

        Self {
            link: bt::start(debug),
            device: None,
            status: "Searching for a paired device...".into(),
            _tray: tray,
        }
    }
}

fn percent(c: Option<Cell>) -> String {
    match c {
        Some(c) if c.charging => format!("{}% (charging)", c.percent),
        Some(c) => format!("{}%", c.percent),
        None => "--".into(),
    }
}

/// Combo box over `options`; returns the new value when the user picks one.
fn pick<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    cur: Option<T>,
    options: &[T],
    label: fn(T) -> &'static str,
) -> Option<T> {
    let mut chosen = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(cur.map_or("...", label))
        .show_ui(ui, |ui| {
            for &o in options {
                if ui.selectable_label(cur == Some(o), label(o)).clicked() {
                    chosen = Some(o);
                }
            }
        });
    chosen
}

impl App {
    fn poll(&mut self) {
        while let Ok(ev) = self.link.events.try_recv() {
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
                    self.status = format!("No device ({why})");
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
    }

    fn send(&self, r: Request) {
        let _ = self.link.cmds.send(r); // bt thread gone: nothing useful to do
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            let m = ui.input(|i| i.viewport().monitor_size).unwrap_or_default();
            set_shown(ui.ctx(), false, m);
        }
        self.poll();
        if SHOWN.load(Ordering::SeqCst) {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        ui.add_space(8.0);
        let Some(d) = &mut self.device else {
            ui.heading("No device");
            ui.add_space(8.0);
            ui.label(&self.status);
            return;
        };
        ui.heading(&d.name);
        if let Some(f) = &d.firmware {
            ui.weak(format!("Firmware {f}"));
        }
        ui.add_space(12.0);
        let mut out = Vec::new();
        if d.model == Model::Headphone1 {
            let b = &d.battery;
            ui.label("Battery");
            ui.strong(percent(b.single.or(b.left).or(b.right)));
        } else {
            ui.horizontal(|ui| {
                let b = &d.battery;
                for (label, c) in [("L", b.left), ("R", b.right), ("Case", b.case)] {
                    ui.vertical(|ui| {
                        ui.label(label);
                        ui.strong(percent(c));
                    });
                    ui.add_space(16.0);
                }
            });
        }
        ui.add_space(16.0);
        ui.label("Noise control");
        if let Some(a) = pick(ui, "anc", d.anc, &Anc::ALL, Anc::label) {
            d.anc = Some(a);
            out.push(Request::SetAnc(a));
        }
        ui.add_space(12.0);
        ui.label("Equalizer");
        let mut presets = Eq::PICKABLE.to_vec();
        if let Some(e) = d.eq
            && !presets.contains(&e)
        {
            presets.push(e); // device reports a preset we do not offer: keep it selectable
        }
        if let Some(e) = pick(ui, "eq", d.eq, &presets, Eq::label) {
            d.eq = Some(e);
            out.push(Request::SetEq(e));
        }
        ui.add_space(12.0);
        let (show_ear, show_lag) = (d.model != Model::Ear2, d.low_lag.is_some());
        if show_ear {
            let mut on = d.in_ear.unwrap_or(false);
            if ui.checkbox(&mut on, "Ear detection").changed() {
                d.in_ear = Some(on);
                out.push(Request::SetInEar(on));
            }
        }
        if show_lag {
            let mut on = d.low_lag.unwrap_or(false);
            if ui.checkbox(&mut on, "Low latency").changed() {
                d.low_lag = Some(on);
                out.push(Request::SetLowLag(on));
            }
        }
        for r in out {
            self.send(r);
        }
    }
}

fn main() -> eframe::Result {
    let debug =
        std::env::args().any(|a| a == "--debug") || std::env::var_os("BUDBAR_DEBUG").is_some();
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size(SIZE)
        .with_decorations(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
        .with_visible(false);
    eframe::run_native(
        "budbar",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(cc, debug)))),
    )
}
