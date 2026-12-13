//! Popup UI: a few theme consts, tiny custom widgets, and the single `draw` entry point.

use crate::Device;
use crate::protocol::{Anc, Cell, Codec, Eq, Request, Slot, op_label, with_control};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Painter, Pos2, Rect,
    RichText, Sense, Shape, Stroke, Ui, vec2,
};

pub const W: f32 = 340.0;
/// Status shown while the link is expected to drop and return (codec switch).
pub const RECONNECTING: &str = "Reconnecting\u{2026}";
const OUTER: f32 = 12.0;
const BG: Color32 = Color32::BLACK;
const BORDER: Color32 = Color32::from_rgb(0x26, 0x26, 0x26);
const CARD: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1C);
const BTN: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x2E);
const BTN_HOVER: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3A);
const CHIP: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2A);
const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF2, 0xF2);
const DIM: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x8A);
/// The single accent: only the selected EQ preset uses it.
const ACCENT: Color32 = Color32::from_rgb(0xE5, 0x25, 0x2A);
const OK: Color32 = Color32::from_rgb(0x4C, 0xB0, 0x7A);
const WARN: Color32 = Color32::from_rgb(0xD9, 0xA4, 0x41);

fn serif() -> FontFamily {
    FontFamily::Name("serif".into())
}

/// Segoe UI / Georgia from the OS if present (nothing bundled); egui's defaults otherwise.
pub fn setup(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = BG;
    v.override_text_color = Some(TEXT);
    // Monochrome selection (dropdown highlight) instead of egui blue.
    v.selection.bg_fill = BTN_HOVER;
    v.selection.stroke = Stroke::NONE;
    ctx.set_visuals(v);
    let mut fonts = egui::FontDefinitions::default();
    let base = fonts.families[&FontFamily::Proportional].clone();
    let mut serif_stack = base;
    let dir = format!(
        r"{}\Fonts",
        std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())
    );
    if let Ok(b) = std::fs::read(format!(r"{dir}\segoeui.ttf")) {
        fonts
            .font_data
            .insert("segoe".into(), egui::FontData::from_owned(b).into());
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .expect("proportional family")
            .insert(0, "segoe".into());
        serif_stack.insert(0, "segoe".into());
    }
    if let Ok(b) = std::fs::read(format!(r"{dir}\georgia.ttf")) {
        fonts
            .font_data
            .insert("georgia".into(), egui::FontData::from_owned(b).into());
        serif_stack.insert(0, "georgia".into());
    }
    fonts.families.insert(serif(), serif_stack);
    ctx.set_fonts(fonts);
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) {
    ui.label(RichText::new(s).size(size).color(color));
}

/// Dark rounded card with a title and a grey status line; `body` draws the rest.
fn card(ui: &mut Ui, title: &str, sub: &str, body: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(w - 32.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            text(ui, title, 15.0, TEXT);
            if !sub.is_empty() {
                text(ui, sub, 13.0, DIM);
            }
            ui.add_space(12.0);
            body(ui);
        });
}

fn bar(ui: &mut Ui, pct: Option<u8>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(2), BTN);
    if let Some(v) = pct {
        let mut fill = rect;
        fill.set_width((rect.width() * v.min(100) as f32 / 100.0).max(4.0));
        p.rect_filled(
            fill,
            CornerRadius::same(2),
            if v <= 15 { ACCENT } else { TEXT },
        );
    }
}

fn bolt(painter: &Painter, c: Pos2, color: Color32) {
    let t = |pts: [(f32, f32); 3]| {
        Shape::convex_polygon(
            pts.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            color,
            Stroke::NONE,
        )
    };
    painter.add(t([(2.0, -7.0), (-3.5, 1.5), (1.0, 1.5)]));
    painter.add(t([(-1.0, -1.5), (3.5, -1.5), (-2.0, 7.0)]));
}

/// Big percentage with optional bolt, then a thin bar.
fn readout(ui: &mut Ui, cell: Option<Cell>, size: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        match cell {
            Some(c) => {
                text(ui, format!("{}%", c.percent.min(100)), size, TEXT);
                if c.charging {
                    let (r, _) = ui.allocate_exact_size(vec2(12.0, size), Sense::hover());
                    bolt(ui.painter(), r.center() + vec2(0.0, 2.0), OK);
                }
            }
            None => text(ui, "--", size, DIM),
        }
    });
    ui.add_space(4.0);
    bar(ui, cell.map(|c| c.percent));
}

fn header(ui: &mut Ui, d: Option<&Device>, status: Option<&str>) {
    let (name, line, dot) = match (d, status) {
        (Some(d), _) => (
            if d.name.is_empty() {
                "Earbuds"
            } else {
                &d.name
            },
            if d.model.supported {
                "Connected"
            } else {
                "Not supported yet"
            }
            .to_owned(),
            if d.model.supported { OK } else { WARN },
        ),
        (None, None) => ("Earshot", "Connecting\u{2026}".to_owned(), WARN),
        (None, Some(RECONNECTING)) => ("Earshot", RECONNECTING.to_owned(), WARN),
        (None, Some(why)) => ("Earshot", format!("No device \u{2014} {why}"), DIM),
    };
    ui.add_space(6.0);
    let r = ui
        .vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.set_max_width(ui.available_width() - 44.0); // keep clear of the gear
            ui.add(
                egui::Label::new(
                    RichText::new(name)
                        .font(FontId::new(24.0, serif()))
                        .color(TEXT),
                )
                .truncate(),
            );
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, dot);
                text(ui, line, 12.0, DIM);
            });
        })
        .response;
    if let Some(f) = d.and_then(|d| d.firmware.as_ref()) {
        r.on_hover_text(format!("Firmware {f}"));
    }
    let Some(d) = d else { return };
    ui.add_space(14.0);
    let b = &d.battery;
    if d.model.single || b.single.is_some() {
        readout(ui, b.single.or(b.left).or(b.right), 30.0);
        return;
    }
    let cells: Vec<_> = [("Left", b.left), ("Right", b.right), ("Case", b.case)]
        .into_iter()
        .filter(|(_, c)| c.is_some())
        .collect();
    if cells.is_empty() {
        text(ui, "--", 30.0, DIM);
        return;
    }
    ui.columns(cells.len(), |cols| {
        for (col, (label, c)) in cols.iter_mut().zip(cells) {
            text(col, label, 11.5, DIM);
            readout(col, c, 22.0);
        }
    });
}

#[derive(Clone, Copy)]
enum Glyph {
    Anc,
    Open,
    Off,
}

fn glyph(p: &Painter, c: Pos2, g: Glyph, color: Color32) {
    let st = Stroke::new(2.0, color);
    match g {
        Glyph::Anc => {
            // Open ring (gap at the bottom) around a centre dot.
            let pts = (0..=24)
                .map(|i| {
                    let a = (125.0 + 290.0 * i as f32 / 24.0).to_radians();
                    c + vec2(a.cos(), a.sin()) * 9.0
                })
                .collect();
            p.add(Shape::line(pts, st));
            p.circle_filled(c, 2.2, color);
        }
        Glyph::Open => {
            for i in 0..12 {
                let a = (i as f32 * 30.0).to_radians();
                p.circle_filled(c + vec2(a.cos(), a.sin()) * 10.0, 1.4, color);
            }
            p.circle_filled(c, 2.6, color);
        }
        Glyph::Off => {
            p.circle_stroke(c, 9.0, st);
            p.line_segment([c + vec2(-7.0, -7.0), c + vec2(7.0, 7.0)], st);
        }
    }
}

/// Round glyph button with a caption underneath, centred in its column.
fn round_btn(ui: &mut Ui, label: &str, g: Glyph, on: bool) -> bool {
    let size = vec2(ui.available_width(), 48.0 + 6.0 + 16.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let t = ui.ctx().animate_bool_responsive(r.id, r.hovered());
    let c = rect.center_top() + vec2(0.0, 24.0);
    let p = ui.painter();
    let (fill, fg, cap) = if on {
        (TEXT, Color32::BLACK, TEXT)
    } else {
        (mix(BTN, BTN_HOVER, t), TEXT, DIM)
    };
    p.circle_filled(c, 24.0, fill);
    glyph(p, c, g, fg);
    p.text(
        rect.center_bottom() - vec2(0.0, 8.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        cap,
    );
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Thin bar selector with a caption.
fn level(ui: &mut Ui, label: &str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(r.id, r.hovered());
    let bar = Rect::from_min_size(rect.min + vec2(4.0, 2.0), vec2(rect.width() - 8.0, 4.0));
    let (c, cap) = if on {
        (TEXT, TEXT)
    } else {
        (mix(BTN, BTN_HOVER, t), DIM)
    };
    ui.painter().rect_filled(bar, CornerRadius::same(2), c);
    ui.painter().text(
        rect.center_bottom() - vec2(0.0, 8.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        cap,
    );
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

pub fn is_nc(a: Anc) -> bool {
    !matches!(a, Anc::Off | Anc::Transparency)
}

fn level_name(a: Anc) -> &'static str {
    match a {
        Anc::High => "High",
        Anc::Mid => "Mid",
        Anc::Low => "Low",
        _ => "Adaptive",
    }
}

fn noise(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    let Some(caps) = d.model.anc else { return };
    let sub = match d.anc {
        Some(a) if is_nc(a) => format!("On \u{b7} {}", level_name(a)),
        Some(Anc::Transparency) => "Transparency".into(),
        Some(_) => "Off".into(),
        None => "\u{2026}".into(),
    };
    let mut pick = None;
    card(ui, "Noise cancellation", &sub, |ui| {
        let cur = d.anc;
        let nc = d
            .last_nc
            .filter(|a| caps.levels.contains(a))
            .or_else(|| caps.levels.contains(&Anc::High).then_some(Anc::High))
            .or(caps.levels.first().copied())
            .unwrap_or(Anc::High);
        let mut modes = vec![("Noise cancelling", Glyph::Anc, cur.is_some_and(is_nc), nc)];
        if caps.transparency {
            modes.push((
                "Transparency",
                Glyph::Open,
                cur == Some(Anc::Transparency),
                Anc::Transparency,
            ));
        }
        if caps.off {
            modes.push(("Off", Glyph::Off, cur == Some(Anc::Off), Anc::Off));
        }
        ui.columns(modes.len(), |c| {
            for (col, &(label, g, on, a)) in c.iter_mut().zip(&modes) {
                if round_btn(col, label, g, on) {
                    pick = Some(a);
                }
            }
        });
        if cur.is_some_and(is_nc) && caps.levels.len() > 1 {
            ui.add_space(14.0);
            ui.columns(caps.levels.len(), |c| {
                for (col, &a) in c.iter_mut().zip(caps.levels) {
                    if level(col, level_name(a), cur == Some(a)) {
                        pick = Some(a);
                    }
                }
            });
        }
    });
    if let Some(a) = pick {
        d.anc = Some(a);
        if is_nc(a) {
            d.last_nc = Some(a);
        }
        out.push(Request::SetAnc(a));
    }
}

/// Uppercase label with letter spacing, centred on `c`.
fn spaced(p: &Painter, c: Pos2, s: &str, size: f32, color: Color32) {
    let gap = 1.2;
    let glyphs: Vec<_> = s
        .to_uppercase()
        .chars()
        .map(|ch| p.layout_no_wrap(ch.to_string(), FontId::proportional(size), color))
        .collect();
    let total: f32 = glyphs.iter().map(|g| g.size().x + gap).sum::<f32>() - gap;
    let mut x = c.x - total / 2.0;
    for g in glyphs {
        let w = g.size().x;
        p.galley(Pos2::new(x, c.y - g.size().y / 2.0), g, color);
        x += w + gap;
    }
}

fn equalizer(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    if d.model.eq.is_empty() {
        return;
    }
    let mut presets = d.model.eq.to_vec();
    if let Some(e) = d.eq
        && !presets.contains(&e)
    {
        presets.push(e); // device reports a preset we do not offer: still show it
    }
    let sub = d.eq.map_or("\u{2026}", Eq::label);
    card(ui, "Equaliser", sub, |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for row in presets.chunks(2) {
            ui.columns(2, |c| {
                for (col, &e) in c.iter_mut().zip(row) {
                    if chip(col, e.label(), d.eq == Some(e), ACCENT) {
                        d.eq = Some(e);
                        out.push(Request::SetEq(e));
                    }
                }
            });
        }
    });
}

/// Rounded pill button; `on` fills it with `accent` (white text), otherwise grey.
fn chip(ui: &mut Ui, label: &str, on: bool, accent: Color32) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(r.id, r.hovered());
    let fill = if on { accent } else { mix(CHIP, BTN_HOVER, t) };
    ui.painter().rect_filled(rect, CornerRadius::same(18), fill);
    let fg = if accent == TEXT && on {
        Color32::BLACK
    } else if on {
        Color32::WHITE
    } else {
        DIM
    };
    spaced(ui.painter(), rect.center(), label, 10.5, fg);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Small card: title, grey subtitle and a monochrome switch.
fn switch_card(ui: &mut Ui, title: &str, desc: &str, on: bool) -> bool {
    let w = ui.available_width();
    let mut clicked = false;
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            let (rect, r) = ui.allocate_exact_size(vec2(w - 32.0, 36.0), Sense::click());
            let t = ui.ctx().animate_bool_responsive(r.id, on);
            let p = ui.painter();
            p.text(
                rect.left_top(),
                Align2::LEFT_TOP,
                title,
                FontId::proportional(15.0),
                TEXT,
            );
            p.text(
                rect.left_top() + vec2(0.0, 20.0),
                Align2::LEFT_TOP,
                desc,
                FontId::proportional(12.0),
                DIM,
            );
            let track =
                Rect::from_center_size(rect.right_center() - vec2(20.0, 0.0), vec2(40.0, 22.0));
            p.rect_filled(track, CornerRadius::same(11), mix(BTN, TEXT, t));
            let kx = track.left() + 11.0 + 18.0 * t;
            p.circle_filled(
                Pos2::new(kx, track.center().y),
                8.0,
                mix(TEXT, Color32::BLACK, t),
            );
            clicked = r.on_hover_cursor(CursorIcon::PointingHand).clicked();
        });
    clicked
}

fn toggles(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    if d.model.in_ear.visible(d.in_ear.is_some()) {
        let cur = d.in_ear.unwrap_or(false);
        if switch_card(ui, "Ear detection", "Pause audio when removed", cur) {
            d.in_ear = Some(!cur);
            out.push(Request::SetInEar(!cur));
        }
    }
    if d.model.low_lag.visible(d.low_lag.is_some())
        && let cur = d.low_lag.unwrap_or(false)
        && switch_card(ui, "Low latency", "Less lag for games and video", cur)
    {
        d.low_lag = Some(!cur);
        out.push(Request::SetLowLag(!cur));
    }
}

/// Round hover target with a drawn glyph (`gear` or back arrow), centred on `c`.
fn icon_btn(ui: &mut Ui, c: Pos2, id: &str, gear: bool) -> bool {
    let rect = Rect::from_center_size(c, vec2(32.0, 32.0));
    let r = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let t = ui.ctx().animate_bool_responsive(r.id, r.hovered());
    let p = ui.painter();
    p.circle_filled(c, 16.0, mix(CHIP, BTN_HOVER, t));
    let st = Stroke::new(1.8, TEXT);
    if gear {
        p.circle_stroke(c, 5.0, st);
        for i in 0..8 {
            let a = (i as f32 * 45.0).to_radians();
            let d = vec2(a.sin(), -a.cos());
            p.line_segment([c + d * 6.5, c + d * 9.0], Stroke::new(2.6, TEXT));
        }
    } else {
        p.line_segment([c + vec2(2.5, -6.0), c + vec2(-3.5, 0.0)], st);
        p.line_segment([c + vec2(-3.5, 0.0), c + vec2(2.5, 6.0)], st);
    }
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn dual_card(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    let Some(cur) = d.dual else { return };
    let desc = if !d.model.single {
        "Earbuds may need a restart to apply"
    } else {
        "Stay connected to two devices"
    };
    if switch_card(ui, "Dual connection", desc, cur) {
        d.dual = Some(!cur);
        out.push(Request::SetDual(!cur));
    }
}

fn codec_card(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    let (Some(cur), codecs) = (d.codec, d.model.codecs()) else {
        return;
    };
    if codecs.is_empty() {
        return;
    }
    card(ui, "Audio quality", cur.label(), |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        ui.columns(codecs.len(), |c| {
            for (col, &k) in c.iter_mut().zip(codecs) {
                if chip(col, k.label(), cur == k, ACCENT) && cur != k {
                    d.codec = Some(k);
                    out.push(Request::SetCodec(k));
                }
            }
        });
        let note = if codecs.contains(&Codec::Ldac) {
            "LDAC: higher quality; may drop briefly while switching; turns off spatial audio."
        } else {
            "LHDC only takes effect if your PC also supports it. The connection may drop briefly while switching."
        };
        text(ui, note, 12.0, DIM);
    });
}

/// Send the full list with one entry changed (never a partial list).
fn set_control(d: &mut Device, s: &Slot, op: u8, out: &mut Vec<Request>) {
    let Some(list) = d.controls.as_deref() else {
        return;
    };
    if let Some(new) = with_control(list, d.model.slots(), s, op) {
        d.controls = Some(new.clone());
        out.push(Request::SetControls(new));
    }
}

fn controls(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    let Some(list) = d.controls.clone() else {
        return;
    };
    let slots = d.model.slots();
    let mut groups: Vec<&str> = Vec::new();
    for s in slots {
        if !groups.contains(&s.group) {
            groups.push(s.group);
        }
    }
    let complete = slots.iter().all(|s| {
        list.iter()
            .any(|e| (e.device, e.button, e.gesture) == (s.device, s.button, s.gesture))
    });
    if !complete {
        text(ui, "Couldn't read current controls", 12.0, WARN);
    }
    for g in groups {
        card(ui, g, "", |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_enabled_ui(complete, |ui| {
                for s in slots.iter().filter(|s| s.group == g) {
                    let cur = list
                        .iter()
                        .find(|e| {
                            (e.device, e.button, e.gesture) == (s.device, s.button, s.gesture)
                        })
                        .map(|e| e.op);
                    text(ui, s.name, 13.0, TEXT);
                    let v = ui.visuals_mut();
                    v.widgets.inactive.weak_bg_fill = CHIP;
                    v.widgets.hovered.weak_bg_fill = BTN_HOVER;
                    v.widgets.active.weak_bg_fill = BTN_HOVER;
                    v.widgets.open.weak_bg_fill = BTN_HOVER;
                    v.widgets.inactive.corner_radius = CornerRadius::same(12);
                    v.widgets.hovered.corner_radius = CornerRadius::same(12);
                    v.widgets.open.corner_radius = CornerRadius::same(12);
                    egui::ComboBox::from_id_salt((s.device, s.button, s.gesture))
                        .width(ui.available_width())
                        .selected_text(cur.map_or_else(|| "\u{2026}".to_string(), op_label))
                        .show_ui(ui, |ui| {
                            for &op in s.allowed {
                                if ui.selectable_label(cur == Some(op), op_label(op)).clicked()
                                    && cur != Some(op)
                                {
                                    set_control(d, s, op, out);
                                }
                            }
                        });
                    ui.add_space(4.0);
                }
            });
        });
    }
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    let color = if r.hovered() { TEXT } else { DIM };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "Reset to defaults",
        FontId::proportional(12.0),
        color,
    );
    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        let def = d.model.default_controls();
        d.controls = Some(def.clone());
        out.push(Request::SetControls(def));
    }
}

fn find_card(ui: &mut Ui, d: &mut Device, out: &mut Vec<Request>) {
    let Some(on) = d.find else { return };
    let sub = if on {
        "Playing"
    } else {
        "Make the headphones ring"
    };
    card(ui, "Find my device", sub, |ui| {
        text(
            ui,
            "Plays a loud tone \u{2014} take the headphones off first.",
            12.0,
            WARN,
        );
        ui.add_space(8.0);
        if chip(ui, if on { "Stop" } else { "Play sound" }, on, TEXT) {
            d.find = Some(!on);
            out.push(Request::SetFind(!on));
        }
    });
}

fn settings(ui: &mut Ui, d: &mut Device, back: &mut bool, out: &mut Vec<Request>) {
    ui.add_space(6.0);
    let top = ui.cursor().top();
    let right = ui.max_rect().right();
    if icon_btn(ui, Pos2::new(right - 16.0, top + 16.0), "back", false) {
        *back = true;
    }
    ui.label(
        RichText::new("Settings")
            .font(FontId::new(24.0, serif()))
            .color(TEXT),
    );
    ui.add_space(10.0);
    // The window is only as tall as its content, so give the scroll area room explicitly.
    ui.allocate_ui(vec2(ui.available_width(), crate::place::max_body()), |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                dual_card(ui, d, out);
                codec_card(ui, d, out);
                controls(ui, d, out);
                if d.model.has_find() {
                    find_card(ui, d, out);
                }
            });
    });
}

/// Draws the whole popup; returns the requests to send and the window height it needs.
pub fn draw(
    ui: &mut Ui,
    dev: &mut Option<Device>,
    status: Option<&str>,
    in_settings: &mut bool,
) -> (Vec<Request>, f32) {
    let mut out = Vec::new();
    let frame = egui::Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(egui::Margin::same(OUTER as i8));
    let r = frame.show(ui, |ui| {
        ui.set_width(W - 2.0 * OUTER - 2.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        match dev {
            Some(d) if *in_settings && d.model.has_settings() => {
                let mut back = false;
                settings(ui, d, &mut back, &mut out);
                *in_settings = !back;
            }
            _ => {
                if let Some(d) = dev
                    && !d.model.has_settings()
                {
                    *in_settings = false; // the model changed under an open page
                }
                if let Some(d) = dev
                    && d.has_settings()
                {
                    let c = Pos2::new(ui.max_rect().right() - 16.0, ui.cursor().top() + 28.0);
                    if icon_btn(ui, c, "gear", true) {
                        *in_settings = true;
                    }
                }
                header(ui, dev.as_ref(), status);
                if let Some(d) = dev.as_mut().filter(|d| d.model.supported) {
                    ui.add_space(8.0);
                    noise(ui, d, &mut out);
                    equalizer(ui, d, &mut out);
                    toggles(ui, d, &mut out);
                }
            }
        }
    });
    (out, r.response.rect.height())
}

/// Neutral headphone glyph, drawn per pixel with a soft edge.
pub fn icon(light_taskbar: bool) -> tray_icon::Icon {
    let ink: u8 = if light_taskbar { 32 } else { 235 };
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
            rgba.extend_from_slice(&[ink, ink, ink, (a * 255.0) as u8]);
        }
    }
    tray_icon::Icon::from_rgba(rgba, N, N).expect("valid icon buffer")
}

/// Tray tooltip, e.g. "Earshot \u{2014} 60%".
pub fn tooltip(d: Option<&Device>) -> String {
    let Some(d) = d else {
        return "Earshot".into();
    };
    let b = &d.battery;
    if let Some(c) = b.single {
        return format!("Earshot \u{2014} {}%", c.percent);
    }
    let parts: Vec<String> = [("L", b.left), ("R", b.right), ("Case", b.case)]
        .into_iter()
        .filter_map(|(l, c)| c.map(|c| format!("{l} {}%", c.percent)))
        .collect();
    if parts.is_empty() {
        "Earshot".into()
    } else {
        format!("Earshot \u{2014} {}", parts.join(" \u{b7} "))
    }
}

/// True when Windows draws the taskbar light (so the tray glyph must be dark).
pub fn light_taskbar() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut v: u32 = 0;
    let mut len = size_of::<u32>() as u32;
    // SAFETY: out-pointers reference live locals of the declared DWORD size.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut len),
        )
    };
    r.is_ok() && v == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Battery;

    fn dev(b: Battery) -> Device {
        Device {
            battery: b,
            ..Device::default()
        }
    }
    fn cell(percent: u8) -> Option<Cell> {
        Some(Cell {
            percent,
            charging: false,
        })
    }

    #[test]
    fn tooltip_shapes() {
        assert_eq!(tooltip(None), "Earshot");
        let hp = dev(Battery {
            single: cell(60),
            ..Battery::default()
        });
        assert_eq!(tooltip(Some(&hp)), "Earshot \u{2014} 60%");
        let buds = dev(Battery {
            left: cell(80),
            case: cell(10),
            ..Battery::default()
        });
        assert_eq!(
            tooltip(Some(&buds)),
            "Earshot \u{2014} L 80% \u{b7} Case 10%"
        );
        assert_eq!(tooltip(Some(&dev(Battery::default()))), "Earshot");
    }

    #[test]
    fn nc_classification() {
        assert!(is_nc(Anc::High) && is_nc(Anc::Adaptive));
        assert!(!is_nc(Anc::Off) && !is_nc(Anc::Transparency));
        let caps = crate::protocol::Model::default().anc.unwrap();
        assert!(caps.levels.iter().all(|&a| is_nc(a)));
    }

    #[test]
    fn mix_endpoints() {
        assert_eq!(mix(BTN, TEXT, 0.0), BTN);
        assert_eq!(mix(BTN, TEXT, 1.0), TEXT);
    }
}
