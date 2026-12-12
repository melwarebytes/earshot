//! Popup placement against the real monitor work area (taskbar-aware).

use eframe::egui;
use std::sync::Mutex;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

const MARGIN: f32 = 12.0;

#[derive(Clone, Copy)]
struct State {
    /// Work area in physical pixels: left, top, right, bottom.
    work: [i32; 4],
    top: bool,
    left: bool,
    height: f32,
}

static STATE: Mutex<State> = Mutex::new(State {
    work: [0, 0, 1920, 1040],
    top: false,
    left: false,
    height: 420.0,
});

/// Re-read the work area of the monitor under the cursor (where the tray was clicked).
fn locate() {
    let mut p = POINT::default();
    // SAFETY: plain Win32 calls with valid out-pointers.
    unsafe {
        if GetCursorPos(&mut p).is_err() {
            return;
        }
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
            return;
        }
        let (w, m): (RECT, RECT) = (mi.rcWork, mi.rcMonitor);
        if let Ok(mut s) = STATE.lock() {
            s.work = [w.left, w.top, w.right, w.bottom];
            s.top = w.top > m.top;
            s.left = w.left > m.left;
        }
    }
}

fn apply(ctx: &egui::Context, size: egui::Vec2) {
    let Ok(s) = STATE.lock().map(|s| *s) else {
        return;
    };
    let ppp = ctx.pixels_per_point().max(0.5);
    let [l, t, r, b] = s.work.map(|v| v as f32 / ppp);
    let x = if s.left {
        l + MARGIN
    } else {
        r - size.x - MARGIN
    };
    let y = if s.top {
        t + MARGIN
    } else {
        b - size.y - MARGIN
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
}

/// Position the popup for a fresh show.
pub fn show(ctx: &egui::Context, width: f32) {
    locate();
    let h = STATE.lock().map_or(420.0, |s| s.height);
    apply(ctx, egui::vec2(width, h));
}

/// Content height changed: resize, keeping the popup anchored to its corner.
pub fn set_height(ctx: &egui::Context, width: f32, h: f32) {
    if let Ok(mut s) = STATE.lock() {
        s.height = h;
    }
    apply(ctx, egui::vec2(width, h));
}
