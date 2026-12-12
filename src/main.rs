#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod protocol;

use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const SIZE: egui::Vec2 = egui::vec2(300.0, 340.0);
/// Gap kept from the screen edges; assumes a standard-height taskbar.
// ponytail: fixed margin, query the real work area (SPI_GETWORKAREA) if it ever matters.
const MARGIN: egui::Vec2 = egui::vec2(12.0, 60.0);

/// Used until egui reports the real monitor size.
const FALLBACK_MONITOR: egui::Vec2 = egui::vec2(1920.0, 1080.0);

static SHOWN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq)]
enum Anc {
    Off,
    Transparency,
    On,
}

/// Fake device state until the protocol is implemented.
struct Device {
    name: &'static str,
    left: u8,
    right: u8,
    case: u8,
    anc: Anc,
    eq: usize,
}

const EQ_PRESETS: [&str; 4] = ["Balanced", "More bass", "More treble", "Voice"];

struct App {
    device: Device,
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
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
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
            device: Device {
                name: "Nothing Ear (2)",
                left: 80,
                right: 78,
                case: 55,
                anc: Anc::On,
                eq: 0,
            },
            _tray: tray,
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            let m = ui.input(|i| i.viewport().monitor_size).unwrap_or_default();
            set_shown(ui.ctx(), false, m);
        }
        let d = &mut self.device;
        ui.add_space(8.0);
        ui.heading(d.name);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            for (label, pct) in [("L", d.left), ("R", d.right), ("Case", d.case)] {
                ui.vertical(|ui| {
                    ui.label(label);
                    ui.strong(format!("{pct}%"));
                });
                ui.add_space(16.0);
            }
        });
        ui.add_space(16.0);
        ui.label("Noise control");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut d.anc, Anc::Off, "Off");
            ui.selectable_value(&mut d.anc, Anc::Transparency, "Transparency");
            ui.selectable_value(&mut d.anc, Anc::On, "On");
        });
        ui.add_space(16.0);
        ui.label("Equalizer");
        egui::ComboBox::from_id_salt("eq")
            .selected_text(EQ_PRESETS[d.eq])
            .show_ui(ui, |ui| {
                for (i, p) in EQ_PRESETS.iter().enumerate() {
                    ui.selectable_value(&mut d.eq, i, *p);
                }
            });
    }
}

fn main() -> eframe::Result {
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
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
