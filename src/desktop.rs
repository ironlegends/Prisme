//! Session d’affichage : écran allumé, verrouillage, révocation des sorties, accès du téléphone, première image de l’écran.
//! L'amorçage GDI évite d'attendre indéfiniment un changement du bureau statique.
use crate::engine::{Color, HEIGHT, PIXELS, WIDTH};
#[cfg(feature = "mobile-studio-transport")]
use std::sync::atomic::AtomicBool;
use std::{
    ptr::null_mut,
    sync::atomic::{AtomicU8, AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::{Power::*, StationsAndDesktops::*, SystemServices::GUID_SESSION_DISPLAY_STATUS},
    UI::WindowsAndMessaging::*,
};

static DISPLAY: AtomicU8 = AtomicU8::new(255);
// A worker may sleep through a lock/unlock or monitor off/on transition.
static OUTPUT_EPOCH: AtomicU64 = AtomicU64::new(0);
pub fn output_epoch() -> u64 {
    OUTPUT_EPOCH.load(Ordering::Acquire)
}
pub fn revoke_outputs() {
    OUTPUT_EPOCH.fetch_add(1, Ordering::AcqRel);
}

pub fn powered() -> Option<bool> {
    match DISPLAY.load(Ordering::Acquire) {
        0 => Some(false),
        1 | 2 => Some(true),
        _ => None,
    }
}

/// Windows transmet un DWORD pour GUID_SESSION_DISPLAY_STATUS. Le callback
/// touche seulement des valeurs atomiques statiques, même lors de la fermeture.
unsafe extern "system" fn display_changed(
    _: *const std::ffi::c_void,
    kind: u32,
    setting: *const std::ffi::c_void,
) -> u32 {
    if kind == PBT_POWERSETTINGCHANGE && !setting.is_null() {
        // SAFETY: le système appelle cette fonction pour le seul GUID inscrit.
        let value = unsafe { &*setting.cast::<POWERBROADCAST_SETTING>() };
        if value.DataLength == 4 {
            DISPLAY.store(value.Data[0], Ordering::Release);
            if value.Data[0] == 0 {
                revoke_outputs();
            }
        }
    }
    0
}
pub struct DisplaySession {
    token: HPOWERNOTIFY,
    _callback: Box<DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS>,
}
impl DisplaySession {
    pub fn new() -> Option<Self> {
        let mut callback = Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(display_changed),
            Context: null_mut(),
        });
        let mut token = null_mut();
        // SAFETY: stockage stable jusqu'à la désinscription.
        let result = unsafe {
            PowerSettingRegisterNotification(
                &GUID_SESSION_DISPLAY_STATUS,
                DEVICE_NOTIFY_CALLBACK,
                std::ptr::from_mut(callback.as_mut()).cast(),
                &mut token,
            )
        };
        (result == 0 && !token.is_null()).then(|| Self {
            token: token as isize,
            _callback: callback,
        })
    }
}
impl Drop for DisplaySession {
    fn drop(&mut self) {
        // SAFETY: seule cette instance possède et libère l'inscription.
        unsafe {
            PowerSettingUnregisterNotification(self.token);
        }
    }
}

pub fn unlocked() -> bool {
    // SAFETY: lecture du nom du bureau actif seulement. Aucun changement de bureau.
    unsafe {
        let d = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if d.is_null() {
            return false;
        }
        let mut label = [0u16; 128];
        let ok = GetUserObjectInformationW(
            d,
            UOI_NAME,
            label.as_mut_ptr().cast(),
            std::mem::size_of_val(&label) as u32,
            null_mut(),
        );
        CloseDesktop(d);
        let n = label.iter().position(|&x| x == 0).unwrap_or(0);
        ok != 0 && String::from_utf16_lossy(&label[..n]).eq_ignore_ascii_case("default")
    }
}

/// Ce qui prive Prisme de l’image et du son du PC. Les lumières n’en ont pas besoin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Away {
    Locked,
    Dark,
}

pub fn away() -> Option<Away> {
    #[cfg(test)]
    if let Some(state) = SIMULATED.get() {
        return state;
    }
    if unlocked() {
        (powered() == Some(false)).then_some(Away::Dark)
    } else {
        Some(Away::Locked)
    }
}

#[cfg(test)]
thread_local! {
    static SIMULATED: std::cell::Cell<Option<Option<Away>>> = const { std::cell::Cell::new(None) };
}

/// Un essai ne verrouille jamais le PC et n’éteint jamais son écran.
#[cfg(test)]
pub fn simulate(state: Option<Away>, run: impl FnOnce()) {
    SIMULATED.set(Some(state));
    run();
    SIMULATED.set(None);
}

#[cfg(feature = "mobile-studio-transport")]
pub(crate) fn mobile_epoch() -> Option<u64> {
    let epoch = output_epoch();
    (powered() == Some(true) && unlocked() && output_epoch() == epoch).then_some(epoch)
}

/// Fin du processus, distincte du verrouillage de l’écran. Aucun verrou ni accès disque.
#[cfg(feature = "mobile-trust-rgb-owner")]
#[derive(Default)]
pub(crate) struct PhoneSession(AtomicBool);
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(crate) static PHONE_SESSION: PhoneSession = PhoneSession(AtomicBool::new(false));
#[cfg(feature = "mobile-trust-rgb-owner")]
impl PhoneSession {
    pub(crate) fn end(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// La décision est prise ici ; une opération déjà engagée peut se terminer.
    pub(crate) fn admit<T>(&self, value: T) -> Option<T> {
        (!self.0.load(Ordering::SeqCst)).then_some(value)
    }
}

/// Les sessions de capture suivent le bureau. La télécommande d’éclairage n’ouvre aucune entrée.
#[cfg(feature = "mobile-studio-transport")]
pub(crate) struct MobileAccess {
    epoch: u64,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    lighting_only: bool,
    ended: AtomicBool,
    #[cfg(test)]
    local_fixture: bool,
}
#[cfg(feature = "mobile-studio-transport")]
impl MobileAccess {
    fn new(epoch: u64) -> Self {
        Self {
            epoch,
            ended: AtomicBool::new(false),
            #[cfg(feature = "mobile-trust-rgb-owner")]
            lighting_only: false,
            #[cfg(test)]
            local_fixture: false,
        }
    }

    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn lighting() -> Self {
        Self {
            lighting_only: true,
            ..Self::new(output_epoch())
        }
    }

    pub(crate) fn capture() -> Option<Self> {
        mobile_epoch().map(Self::new)
    }

    #[cfg(test)]
    pub(crate) fn simulated(epoch: u64) -> Self {
        Self::new(epoch)
    }

    #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
    pub(crate) fn loopback_fixture(epoch: u64) -> Self {
        Self {
            local_fixture: true,
            ..Self::new(epoch)
        }
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    pub(crate) fn fast(&self) -> bool {
        self.check((powered() == Some(true)).then(output_epoch))
    }

    pub(crate) fn confirmed(&self) -> bool {
        #[cfg(test)]
        if self.local_fixture {
            // Only a synthetic generation supplies its observed epoch through the test clock.
            return self.check(Some(self.epoch));
        }
        !self.ended.load(Ordering::Acquire) && self.check(mobile_epoch())
    }

    pub(crate) fn close(&self) {
        self.ended.store(true, Ordering::Release);
    }

    pub(crate) fn check(&self, observed: Option<u64>) -> bool {
        #[cfg(feature = "mobile-trust-rgb-owner")]
        return self.in_session(observed, &PHONE_SESSION);
        #[cfg(not(feature = "mobile-trust-rgb-owner"))]
        self.check_capture(observed)
    }

    #[cfg(feature = "mobile-trust-rgb-owner")]
    fn in_session(&self, observed: Option<u64>, session: &PhoneSession) -> bool {
        if session.admit(()).is_none() {
            return false;
        }
        if self.lighting_only {
            return !self.ended.load(Ordering::Acquire);
        }
        self.check_capture(observed)
    }

    fn check_capture(&self, observed: Option<u64>) -> bool {
        if observed != Some(self.epoch()) {
            self.close();
        }
        !self.ended.load(Ordering::Acquire)
    }
}

#[cfg(all(test, feature = "mobile-trust-rgb-owner"))]
#[test]
fn ending_session_rejects_direct_and_queued_work_but_lock_allows_lighting() {
    let session = PhoneSession::default();
    let access = MobileAccess::lighting();
    let registry = std::sync::Mutex::new(0);
    assert!(access.in_session(None, &session));
    assert!(session.admit(registry.lock().unwrap()).is_some());
    let waiting = registry.lock().unwrap();
    session.end();
    assert!(!access.in_session(Some(access.epoch()), &session));
    assert!(session.admit(waiting).is_none());
    assert!(!MobileAccess::lighting().in_session(None, &session));
}

pub fn primary(out: &mut [Color]) -> Result<[u32; 2], String> {
    if out.len() != PIXELS {
        return Err("Capture de l’écran impossible (canvas size).".into());
    }
    region(out, None)
}

pub fn region(out: &mut [Color], bounds: Option<[i32; 4]>) -> Result<[u32; 2], String> {
    let (tw, th) = match out.len() {
        PIXELS => (WIDTH as i32, HEIGHT as i32),
        crate::engine::FINE_PIXELS => (2 * WIDTH as i32, 2 * HEIGHT as i32),
        _ => return Err("Capture de l’écran impossible (canvas size).".into()),
    };
    if !unlocked() {
        return Err("Bureau indisponible".into());
    }
    // SAFETY: le DIB 32 bits, orienté de haut en bas, ne contient que les
    // pixels réduits. Toujours restaurer l'objet DC et libérer le DIB.
    unsafe {
        let [left, top, w, h] = bounds.unwrap_or_else(|| {
            [
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
            ]
        });
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err("Capture de l’écran impossible (GDI).".into());
        }
        let ctx = CreateCompatibleDC(screen);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: tw,
                biHeight: -th,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(screen, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut success = false;
        if w > 0 && h > 0 && !ctx.is_null() && !bitmap.is_null() && !bits.is_null() {
            let old = SelectObject(ctx, bitmap);
            if !old.is_null() {
                SetStretchBltMode(ctx, HALFTONE);
                SetBrushOrgEx(ctx, 0, 0, null_mut());
                if StretchBlt(ctx, 0, 0, tw, th, screen, left, top, w, h, SRCCOPY) != 0
                    && GdiFlush() != 0
                {
                    for (rgb, bgra) in out.iter_mut().zip(std::slice::from_raw_parts(
                        bits.cast::<[u8; 4]>(),
                        (tw * th) as usize,
                    )) {
                        *rgb = [bgra[2], bgra[1], bgra[0]];
                    }
                    success = true;
                }
                SelectObject(ctx, old);
            }
        }
        if !ctx.is_null() {
            DeleteDC(ctx);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        ReleaseDC(null_mut(), screen);
        if success {
            Ok([w as u32, h as u32])
        } else {
            Err("Capture GDI indisponible".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_short_buffer() {
        assert!(primary(&mut [[0; 3]; 3]).is_err());
    }
    #[test]
    #[ignore = "requires an active desktop session"]
    fn first_frame() -> Result<(), String> {
        let mut pixel = vec![[0; 3]; PIXELS];
        let dims = primary(&mut pixel)?;
        assert!(dims[0] > 0 && dims[1] > 0);
        println!(
            "GDI {}x{}, nonuniform content = {}",
            dims[0],
            dims[1],
            pixel.iter().any(|v| *v != pixel[0])
        );
        Ok(())
    }
}
