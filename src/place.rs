//! Popup placement against the real monitor work area (taskbar-aware).

use eframe::egui;
use std::sync::Mutex;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

const MARGIN: f32 = 12.0;

#[derive(Clone, Copy)]
struct State {
    /// Work area in physical pixels: left, top, right, bottom.
    work: [i32; 4],
    top: bool,
    left: bool,
    /// DPI scale of the monitor the popup will open on.
    scale: f32,
    height: f32,
}

static STATE: Mutex<State> = Mutex::new(State {
    work: [0, 0, 1920, 1040],
    top: false,
    left: false,
    scale: 1.0,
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
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return;
        }
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let (w, m): (RECT, RECT) = (mi.rcWork, mi.rcMonitor);
        if let Ok(mut s) = STATE.lock() {
            s.work = [w.left, w.top, w.right, w.bottom];
            s.top = w.top > m.top;
            s.left = w.left > m.left;
            s.scale = dx.max(48) as f32 / 96.0;
        }
    }
}

/// Top-left of a `size` box (physical px) anchored to the work-area corner.
fn corner(work: [i32; 4], top: bool, left: bool, size: egui::Vec2, margin: f32) -> egui::Pos2 {
    let [l, t, r, b] = work.map(|v| v as f32);
    // Never start above/left of the work area, even if the popup is taller than it.
    let x = if left {
        l + margin
    } else {
        r - size.x - margin
    };
    let y = if top { t + margin } else { b - size.y - margin };
    egui::pos2(x.max(l), y.max(t))
}

fn apply(ctx: &egui::Context, size: egui::Vec2) {
    let Ok(s) = STATE.lock().map(|s| *s) else {
        return;
    };
    // The popup may open on a monitor with a different DPI than the one it is on now:
    // anchor using the target monitor's scale, then convert to points with the current one.
    let ppp = ctx.pixels_per_point().max(0.5);
    let px = corner(s.work, s.top, s.left, size * s.scale, MARGIN * s.scale);
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(px / ppp));
}

/// Tallest scrollable body (logical points) that still fits the work area under the popup header.
pub fn max_body() -> f32 {
    STATE.lock().map_or(560.0, |s| {
        let h = (s.work[3] - s.work[1]) as f32 / s.scale;
        (h - 2.0 * MARGIN - 110.0).clamp(240.0, 760.0)
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bottom_right_and_other_edges() {
        let w = [0, 0, 1920, 1040];
        let sz = egui::vec2(340.0, 500.0);
        assert_eq!(corner(w, false, false, sz, 12.0), egui::pos2(1568.0, 528.0));
        assert_eq!(corner(w, true, false, sz, 12.0), egui::pos2(1568.0, 12.0));
        assert_eq!(corner(w, false, true, sz, 12.0), egui::pos2(12.0, 528.0));
        // Taller than the work area: clamp to its top.
        let tall = egui::vec2(340.0, 2000.0);
        assert_eq!(corner(w, false, false, tall, 12.0).y, 0.0);
    }
}
