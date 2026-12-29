//! Opt-in desktop proof. Only test colors, times and capture formats are printed.
use super::*;
use crate::studio::sampling::{Quality, Route};
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};
const SIDE: i32 = 144;
struct Swatch(HWND);
impl Drop for Swatch {
    fn drop(&mut self) {
        // SAFETY: this test thread owns the window.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
impl Swatch {
    fn new([x, y, width, height]: [i32; 4]) -> Result<Self, String> {
        // SAFETY: a non-activating, thread-owned static control with no external references.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("Prisme · RGB test"),
                WS_POPUP,
                x + (width - SIDE) / 2,
                y + (height - SIDE) / 2,
                SIDE,
                SIDE,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if window.is_null() {
            return Err("Could not create a color patch".into());
        }
        // SAFETY: the control was just created by this thread.
        unsafe {
            ShowWindow(window, SW_SHOWNOACTIVATE);
            UpdateWindow(window);
        }
        Ok(Self(window))
    }
    fn fill(&self, [r, g, b]: Color) -> Result<(), String> {
        // SAFETY: release the screen DC and the owned solid brush on every path.
        let ok = unsafe {
            let dc = GetDC(self.0);
            if dc.is_null() {
                return Err("No drawing context".into());
            }
            let brush = CreateSolidBrush(u32::from_le_bytes([r, g, b, 0]));
            let ok = !brush.is_null()
                && FillRect(
                    dc,
                    &RECT {
                        left: 0,
                        top: 0,
                        right: SIDE,
                        bottom: SIDE,
                    },
                    brush,
                ) != 0;
            GdiFlush();
            if !brush.is_null() {
                DeleteObject(brush);
            }
            ReleaseDC(self.0, dc);
            ok
        };
        if !ok {
            return Err("Cannot draw patch".into());
        }
        Ok(())
    }
}
struct Dpi(DPI_AWARENESS_CONTEXT);
impl Drop for Dpi {
    fn drop(&mut self) {
        // SAFETY: restore the previously returned, non-null context on the same thread.
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}
#[test]
#[ignore = "Shows small non-activating color patches on two physical displays. No device writes."]
fn two_desktops_route_independently_and_revoke() -> Result<(), String> {
    if !desktop::unlocked() {
        return Err("Desktop unavailable".into());
    }
    // SAFETY: only adjust the current, single test thread while the patches exist.
    let context =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if context.is_null() {
        return Err("DPI context unavailable".into());
    }
    let _dpi = Dpi(context);
    let bounds = crate::capture::display_bounds()?;
    if bounds.len() < 2 {
        return Err("Two active displays required".into());
    }
    let mut p = profile::standalone(&[]);
    p.display = 0;
    p.brightness = 100;
    p.blur = 0;
    p.smoothing = 0;
    for key in ["gpu", "pad"] {
        let [w, h] = crate::studio::size(key).map(f32::from);
        p.zones.insert(
            key.into(),
            profile::Zone {
                x: 160. - w * 0.05,
                y: 100. - h * 0.05,
                sx: 0.1,
                sy: 0.1,
                count: 0,
                enabled: true,
                degrees: 0.,
            },
        );
    }
    let mut rt = Runtime::from_devices(p, Err(crate::backup::MISSING.into()), &[], vec![]);
    rt.look.scene = Scene::Screen;
    rt.look.sampling.permission = Some((desktop::output_epoch(), 2));
    rt.look.sampling.routes.insert(
        "gpu".into(),
        Route {
            display: Some(1),
            delay_ms: 0,
        },
    );
    let patch = [Swatch::new(bounds[0])?, Swatch::new(bounds[1])?];
    for (quality, hdr, colors) in [
        (Quality::Standard, false, [[46, 154, 123], [175, 69, 39]]),
        (Quality::Fine, false, [[38, 85, 197], [129, 173, 64]]),
        (Quality::Adaptive, true, [[180, 134, 53], [49, 133, 172]]),
    ] {
        rt.look.sampling.quality = quality;
        rt.look.sampling.hdr = hdr;
        for (w, c) in patch.iter().zip(colors) {
            w.fill(c)?;
        }
        let start = Instant::now();
        let mut found = false;
        while start.elapsed() < Duration::from_millis(1500) {
            if !desktop::unlocked() {
                return Err("Desktop no longer available".into());
            }
            if rt.read_screens()? {
                rt.compose_screens();
                let f = rt.routed_frame();
                let close = |c: &Color, target: Color| {
                    c.iter().zip(target).all(|(&a, b)| a.abs_diff(b) <= 6)
                };
                if close(&f["pad"][0], colors[0]) && f["gpu"].iter().all(|c| close(c, colors[1])) {
                    found = true;
                    break;
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        let second = &rt.sampling.feeds[&1].capture;
        println!(
            "mode={quality:?} hdr_requested={hdr} primary={} second={} samples={}/{} match={found} elapsed_ms={}",
            rt.screen.name,
            second.name,
            rt.screen.pixels.len(),
            second.pixels.len(),
            start.elapsed().as_millis()
        );
        assert!(found);
        assert_eq!(rt.view.fine, quality != Quality::Standard);
        assert_eq!(rt.view.extra_screens, 2);
        assert_eq!(rt.view.waiting_screens, 0);
        assert_eq!(
            rt.screen.pixels.len(),
            if rt.view.fine { 4 * PIXELS } else { PIXELS }
        );
        assert_eq!(rt.screen.pixels.len(), second.pixels.len());
    }
    rt.look.sampling.permission = None;
    assert!(rt.read_screens()?);
    assert!(rt.sampling.feeds.is_empty());
    assert_eq!(rt.routed_frame()["gpu"], [[0; 3]; 4]);
    assert_eq!(rt.view.waiting_screens, 2);
    assert!(rt.outputs.is_empty() && rt.lamp.is_none() && rt.sdk.is_none());
    Ok(())
}
