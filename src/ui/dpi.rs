//! Mise à l’échelle par écran. Le canevas et les boutons utilisent le même repère logique.
use super::*;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};

const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
pub(super) fn border(rect: &mut RECT, dpi: u32) {
    // SAFETY: la structure est propre à cet appel, sans menu ni style étendu.
    unsafe {
        AdjustWindowRectExForDpi(rect, STYLE, 0, 0, dpi.max(96));
    }
}
pub(super) fn scale_for(work: RECT, dpi: u32) -> u32 {
    let mut outer = RECT::default();
    border(&mut outer, dpi);
    let w = work.right - work.left - (outer.right - outer.left) - 8;
    let h = work.bottom - work.top - (outer.bottom - outer.top) - 8;
    dpi.max(96)
        .min((w.max(1) * 96 / MIN_W) as u32)
        .min((h.max(1) * 96 / MIN_H) as u32)
        .max(48)
}
fn fit_area(work: RECT, r: RECT) -> Area {
    let w = (r.right - r.left).clamp(1, (work.right - work.left).max(1));
    let h = (r.bottom - r.top).clamp(1, (work.bottom - work.top).max(1));
    [
        r.left.clamp(work.left, work.right - w),
        r.top.clamp(work.top, work.bottom - h),
        w,
        h,
    ]
}
fn work_area(handle: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: GetMonitorInfoW remplit uniquement la structure initialisée ci-dessus.
    (unsafe { GetMonitorInfoW(handle, &mut info) } != 0).then_some(info.rcWork)
}
pub(super) fn owner_work_area(hwnd: HWND) -> Option<RECT> {
    work_area(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
}
pub(super) fn changed(hwnd: HWND, dpi: u32, suggested: RECT) {
    // SAFETY: Windows propose un rectangle en pixels physiques du nouveau moniteur.
    unsafe {
        let handle = MonitorFromRect(&suggested, MONITOR_DEFAULTTONEAREST);
        let Some(work) = work_area(handle) else {
            return;
        };
        DPI.set(scale_for(work, dpi));
        let [x, y, w, h] = if IsZoomed(hwnd) != 0 {
            [
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
            ]
        } else {
            fit_area(work, suggested)
        };
        SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    refresh(hwnd, true);
}
pub(super) fn minimum(hwnd: HWND) -> POINT {
    let mut bounds = rect([0, 0, MIN_W, MIN_H]);
    border(&mut bounds, unsafe { GetDpiForWindow(hwnd) });
    POINT {
        x: bounds.right - bounds.left,
        y: bounds.bottom - bounds.top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_and_chrome_fit_on_the_left_monitor_at_150_percent() {
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let area = fit_area(
            work,
            RECT {
                left: -1710,
                top: 230,
                right: 310,
                bottom: 1500,
            },
        );
        assert_eq!(area, [-1920, 0, 1920, 1040]);
        for monitor_dpi in [96, 120, 144, 192] {
            let dpi = scale_for(work, monitor_dpi);
            assert!((96..=monitor_dpi).contains(&dpi));
            let before = DPI.replace(dpi);
            let mut physical = rect([0, 0, MIN_W, MIN_H]);
            border(&mut physical, monitor_dpi);
            DPI.set(before);
            assert!(
                physical.right - physical.left <= 1920 && physical.bottom - physical.top <= 1040
            );
        }
    }
}
