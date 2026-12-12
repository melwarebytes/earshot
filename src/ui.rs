//! Popup UI: a few theme consts, tiny custom widgets, and the single `draw` entry point.

use crate::Device;
use crate::protocol::{Anc, Cell, Eq, Model, Request};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, RichText,
    Sense, Shape, Stroke, Ui, Vec2, vec2,
};

pub const W: f32 = 320.0;
const PAD: f32 = 18.0;
const BG: Color32 = Color32::from_rgb(0x15, 0x15, 0x15);
const BORDER: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x2E);
const IDLE: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
const HOVER: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x2C);
const TRACK: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);
const TEXT: Color32 = Color32::from_rgb(0xF0, 0xF0, 0xF0);
const DIM: Color32 = Color32::from_rgb(0x8C, 0x8C, 0x8C);
const ACCENT: Color32 = Color32::from_rgb(0xC9, 0x3D, 0x3D);
const OK: Color32 = Color32::from_rgb(0x4C, 0xB0, 0x7A);
const WARN: Color32 = Color32::from_rgb(0xD9, 0xA4, 0x41);

fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Segoe UI from the OS if present (not bundled); egui's defaults otherwise.
pub fn setup(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = BG;
    v.override_text_color = Some(TEXT);
    ctx.set_visuals(v);
    let mut fonts = egui::FontDefinitions::default();
    let base = fonts.families[&FontFamily::Proportional].clone();
    let mut bold_stack = base.clone();
    for (key, file, bolds) in [
        ("segoe", "segoeui.ttf", false),
        ("segoe-bold", "segoeuib.ttf", true),
    ] {
        let path = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        if let Ok(bytes) = std::fs::read(format!(r"{path}\Fonts\{file}")) {
            fonts
                .font_data
                .insert(key.into(), egui::FontData::from_owned(bytes).into());
            if bolds {
                bold_stack.insert(0, key.into());
            } else {
                fonts
                    .families
                    .get_mut(&FontFamily::Proportional)
                    .expect("proportional family")
                    .insert(0, key.into());
                if !bold_stack.contains(&key.to_owned()) {
                    bold_stack.insert(0, key.into());
                }
            }
        }
    }
    fonts.families.insert(bold(), bold_stack);
    ctx.set_fonts(fonts);
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32, family: FontFamily) {
    ui.label(
        RichText::new(s)
            .font(FontId::new(size, family))
            .color(color),
    );
}

fn section(ui: &mut Ui, s: &str) {
    ui.add_space(20.0);
    text(ui, s.to_uppercase(), 10.5, DIM, bold());
    ui.add_space(6.0);
}

/// Rounded button with a smooth hover fade. Returns true when clicked.
fn pill(ui: &mut Ui, label: &str, on: bool, size: Vec2, font: f32) -> bool {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let t = ui.ctx().animate_bool_responsive(r.id, r.hovered());
    let (fill, fg) = if on {
        (mix(ACCENT, Color32::WHITE, t * 0.08), Color32::WHITE)
    } else {
        (mix(IDLE, HOVER, t), mix(DIM, TEXT, 0.4 + 0.6 * t))
    };
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(font),
        fg,
    );
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Content-sized chip.
fn chip(ui: &mut Ui, label: &str, on: bool) -> bool {
    let w = ui
        .painter()
        .layout_no_wrap(label.into(), FontId::proportional(12.0), TEXT)
        .size()
        .x;
    pill(ui, label, on, vec2(w + 16.0, 30.0), 12.0)
}

fn bar(ui: &mut Ui, pct: Option<u8>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), TRACK);
    if let Some(v) = pct {
        let mut fill = rect;
        fill.set_width((rect.width() * v.min(100) as f32 / 100.0).max(5.0));
        let c = if v <= 15 { ACCENT } else { TEXT };
        p.rect_filled(fill, CornerRadius::same(3), c);
    }
}

fn bolt(ui: &mut Ui, c: Pos2, color: Color32) {
    let t = |pts: [(f32, f32); 3]| {
        Shape::convex_polygon(
            pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            color,
            Stroke::NONE,
        )
    };
    ui.painter().add(t([(2.0, -7.0), (-3.5, 1.5), (1.0, 1.5)]));
    ui.painter()
        .add(t([(-1.0, -1.5), (3.5, -1.5), (-2.0, 7.0)]));
}

/// Big percentage readout with optional bolt, then the bar.
fn readout(ui: &mut Ui, cell: Option<Cell>, size: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        match cell {
            Some(c) => {
                text(ui, format!("{}%", c.percent.min(100)), size, TEXT, bold());
                if c.charging {
                    let (r, _) = ui.allocate_exact_size(vec2(12.0, size), Sense::hover());
                    bolt(ui, r.center() + vec2(0.0, 2.0), OK);
                }
            }
            None => text(ui, "--", size, DIM, bold()),
        }
    });
    ui.add_space(6.0);
    bar(ui, cell.map(|c| c.percent));
}

fn switch(ui: &mut Ui, title: &str, desc: &str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(r.id, on);
    let p = ui.painter();
    p.text(
        rect.left_top() + vec2(0.0, 3.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(13.5),
        TEXT,
    );
    p.text(
        rect.left_top() + vec2(0.0, 22.0),
        Align2::LEFT_TOP,
        desc,
        FontId::proportional(11.5),
        DIM,
    );
    let track = Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), vec2(36.0, 20.0));
    p.rect_filled(track, CornerRadius::same(10), mix(TRACK, ACCENT, t));
    let kx = track.left() + 10.0 + 16.0 * t;
    p.circle_filled(Pos2::new(kx, track.center().y), 7.0, Color32::WHITE);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn header(ui: &mut Ui, d: Option<&Device>, status: Option<&str>) {
    let (name, line, dot) = match (d, status) {
        (Some(d), _) => (
            if d.name.is_empty() {
                "Earbuds"
            } else {
                &d.name
            },
            "Connected".to_owned(),
            OK,
        ),
        (None, None) => ("budbar", "Connecting\u{2026}".to_owned(), WARN),
        (None, Some(why)) => ("budbar", format!("No device \u{2014} {why}"), DIM),
    };
    let r = ui
        .vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(egui::Label::new(
                RichText::new(name)
                    .font(FontId::new(18.0, bold()))
                    .color(TEXT),
            ));
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, dot);
                text(ui, line, 12.0, DIM, FontFamily::Proportional);
            });
        })
        .response;
    if let Some(f) = d.and_then(|d| d.firmware.as_ref()) {
        r.on_hover_text(format!("Firmware {f}"));
    }
}

fn battery(ui: &mut Ui, d: &Device) {
    section(ui, "Battery");
    let b = &d.battery;
    if d.model == Model::Headphone1 || b.single.is_some() {
        readout(ui, b.single.or(b.left).or(b.right), 30.0);
        return;
    }
    let cells: Vec<_> = [("Left", b.left), ("Right", b.right), ("Case", b.case)]
        .into_iter()
        .filter(|(_, c)| c.is_some())
        .collect();
    if cells.is_empty() {
        text(ui, "--", 30.0, DIM, bold());
        return;
    }
    ui.columns(cells.len(), |cols| {
        for (col, (label, c)) in cols.iter_mut().zip(cells) {
            text(col, label, 11.5, DIM, FontFamily::Proportional);
            readout(col, c, 22.0);
        }
    });
}

/// ANC levels the model offers. ponytail: both known models take all four; narrow per model if one doesn't.
fn levels(_m: Model) -> [Anc; 4] {
    [Anc::High, Anc::Mid, Anc::Low, Anc::Adaptive]
}

fn is_nc(a: Anc) -> bool {
    !matches!(a, Anc::Off | Anc::Transparency)
}

fn noise(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    section(ui, "Noise control");
    let mut pick = None;
    let avail = ui.available_width() - 12.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let cur = d.anc;
        for (label, w, on, target) in [
            ("Off", 0.6, cur == Some(Anc::Off), Anc::Off),
            (
                "Transparency",
                1.0,
                cur == Some(Anc::Transparency),
                Anc::Transparency,
            ),
            (
                "Noise cancelling",
                1.25,
                cur.is_some_and(is_nc),
                d.last_nc.unwrap_or(Anc::High),
            ),
        ] {
            if pill(ui, label, on, vec2(avail * w / 2.85, 40.0), 12.5) {
                pick = Some(target);
            }
        }
    });
    if d.anc.is_some_and(is_nc) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for a in levels(d.model) {
                let label = match a {
                    Anc::High => "High",
                    Anc::Mid => "Mid",
                    Anc::Low => "Low",
                    _ => "Adaptive",
                };
                if chip(ui, label, d.anc == Some(a)) {
                    pick = Some(a);
                }
            }
        });
    }
    if let Some(a) = pick {
        d.anc = Some(a);
        if is_nc(a) {
            d.last_nc = Some(a);
        }
        out.push(Request::SetAnc(a));
    }
}

fn equalizer(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    section(ui, "Equalizer");
    let mut presets = Eq::PICKABLE.to_vec();
    if let Some(e) = d.eq
        && !presets.contains(&e)
    {
        presets.push(e); // device reports a preset we do not offer: still show it
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 6.0);
        for e in presets {
            if chip(ui, e.label(), d.eq == Some(e)) {
                d.eq = Some(e);
                out.push(Request::SetEq(e));
            }
        }
    });
}

fn toggles(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    let ear = d.model != Model::Ear2;
    if !ear && d.low_lag.is_none() {
        return;
    }
    section(ui, "Features");
    if ear
        && switch(
            ui,
            "Ear detection",
            "Pause audio when removed",
            d.in_ear.unwrap_or(false),
        )
    {
        let on = !d.in_ear.unwrap_or(false);
        d.in_ear = Some(on);
        out.push(Request::SetInEar(on));
    }
    if d.low_lag.is_some()
        && switch(
            ui,
            "Low latency",
            "Less lag for games and video",
            d.low_lag.unwrap_or(false),
        )
    {
        let on = !d.low_lag.unwrap_or(false);
        d.low_lag = Some(on);
        out.push(Request::SetLowLag(on));
    }
}

/// Draws the whole popup; returns the requests to send and the window height it needs.
pub fn draw(ui: &mut Ui, dev: &mut Option<Device>, status: Option<&str>) -> (Vec<Request>, f32) {
    let mut out = Vec::new();
    let frame = egui::Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(PAD as i8));
    let r = frame.show(ui, |ui| {
        ui.set_width(W - 2.0 * PAD - 2.0);
        header(ui, dev.as_ref(), status);
        if let Some(d) = dev {
            battery(ui, d);
            noise(ui, d, &mut out);
            equalizer(ui, d, &mut out);
            toggles(ui, d, &mut out);
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            let q = ui.add(
                egui::Label::new(RichText::new("Quit").size(11.5).color(DIM)).sense(Sense::click()),
            );
            if q.hovered() {
                let y = q.rect.bottom();
                ui.painter()
                    .hline(q.rect.x_range(), y, Stroke::new(1.0, DIM));
            }
            if q.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                std::process::exit(0);
            }
        });
    });
    (out, r.response.rect.height())
}

/// Neutral headphone glyph, drawn per pixel with a soft edge.
pub fn icon() -> tray_icon::Icon {
    const N: u32 = 32;
    let rrect = |x: f32, y: f32, (x0, y0, x1, y1, r): (f32, f32, f32, f32, f32)| {
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (qx, qy) = (
            (x - cx).abs() - (x1 - x0) / 2.0 + r,
            (y - cy).abs() - (y1 - y0) / 2.0 + r,
        );
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    };
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for py in 0..N {
        for px in 0..N {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let band = if y <= 18.0 {
                ((x - 16.0).hypot(y - 18.0) - 10.5).abs() - 1.6
            } else {
                f32::MAX
            };
            let cups = rrect(x, y, (5.0, 17.0, 11.0, 28.0, 3.0)).min(rrect(
                x,
                y,
                (21.0, 17.0, 27.0, 28.0, 3.0),
            ));
            let a = (0.5 - band.min(cups)).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[235, 235, 235, (a * 255.0) as u8]);
        }
    }
    tray_icon::Icon::from_rgba(rgba, N, N).expect("valid icon buffer")
}

/// Tray tooltip, e.g. "budbar \u{2014} 60%".
pub fn tooltip(d: Option<&Device>) -> String {
    let Some(d) = d else {
        return "budbar".into();
    };
    let b = &d.battery;
    if let Some(c) = b.single {
        return format!("budbar \u{2014} {}%", c.percent);
    }
    let parts: Vec<String> = [("L", b.left), ("R", b.right), ("Case", b.case)]
        .into_iter()
        .filter_map(|(l, c)| c.map(|c| format!("{l} {}%", c.percent)))
        .collect();
    if parts.is_empty() {
        "budbar".into()
    } else {
        format!("budbar \u{2014} {}", parts.join(" \u{b7} "))
    }
}
