//! Bureau Win32 de Prisme. Capture et échanges matériels restent sur le fil du moteur.
use crate::{
    cooling,
    engine::Color,
    govee::LampMode,
    runtime::{Command, Mode, UiControl, View},
    studio::{self, Library, Look, SCENES, Scene, ZONES},
};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
            HiDpi::GetDpiForSystem,
            Input::KeyboardAndMouse::*,
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};
mod actions;
mod cards;
mod corners;
mod dashboard;
mod design;
mod details;
mod devices;
mod dpi;
mod editors;
mod fields;
mod file_dialog;
mod grade_panel;
mod hardware_art;
mod instruments;
mod lan;
mod layers;
mod layout;
mod library;
#[cfg(feature = "mobile-studio-transport")]
mod mobile;
#[cfg(feature = "mobile-studio-transport")]
pub(crate) use mobile::configure as configure_mobile;
mod native;
mod openrgb_panel;
mod pages;
mod picker;
mod pigments;
mod plans;
mod settings;
mod shell;
mod sound;
mod state;
mod transitions;
mod tray_menu;
#[cfg(any(
    feature = "mobile-trust-experimental",
    all(test, feature = "mobile-trust-panel-lab")
))]
mod trust_owner_lab;
#[cfg(all(test, feature = "mobile-trust-panel-lab"))]
pub(crate) use trust_owner_lab::owner_power;
#[cfg(all(
    test,
    feature = "mobile-trust-router",
    feature = "mobile-trust-panel-lab"
))]
pub(crate) use trust_owner_lab::owner_rgb_click;
#[cfg(all(
    test,
    feature = "mobile-trust-rgb-owner",
    feature = "mobile-trust-panel-lab"
))]
pub(crate) use trust_owner_lab::owner_rgb_panel_click;
#[cfg(feature = "mobile-trust-experimental")]
mod trust_settings;
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(crate) fn installed_iphone(args: &[String]) -> bool {
    trust_settings::installed(args)
}
#[cfg(feature = "mobile-trust-experimental")]
pub(crate) use trust_settings::{configure_trust, trust_launch_requested};
mod workbench;
use design::*;
use layout::*;
use state::*;
type Area = [i32; 4];

const TRAY: u32 = WM_APP + 4;
const FILE_SENSOR_PREVIEW: u32 = 4782;
#[cfg(not(feature = "studio-lab"))]
const CLASS: *const u16 = w!("PrismeAuroraLocal");
#[cfg(all(feature = "studio-lab", not(feature = "mobile-studio-pilot")))]
const CLASS: *const u16 = w!("PrismeLabIsolated");
#[cfg(feature = "mobile-studio-pilot")]
const CLASS: *const u16 = w!("PrismeMobileStudioPilot");
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: HWND, attr: u32, value: *const i32, size: u32) -> i32;
}
thread_local! {
    static CONTROL:RefCell<Option<UiControl>>=const{RefCell::new(None)};
    static APP:RefCell<Option<Desk>>=const{RefCell::new(None)};
    static DPI:Cell<u32>=const{Cell::new(96)};
    static ICON:Cell<HICON>=const{Cell::new(null_mut())};
    static SESSION_NOTICES:Cell<bool>=const{Cell::new(false)};
    static TRAY_SET:Cell<bool>=const{Cell::new(false)};
    static TASKBAR_CREATED:Cell<u32>=const{Cell::new(0)};
    static SHEET:RefCell<Rc<Sheet>>=RefCell::default();
    static TRACK:Cell<HWND>=const{Cell::new(null_mut())};
    static CYCLE:Cell<u64>=const{Cell::new(0)};
    static MODAL:Cell<bool>=const{Cell::new(false)};
    #[cfg(feature = "mobile-trust-rgb-owner")]
    static ENDING:Cell<Option<EndSession>>=const{Cell::new(None)};
}
#[cfg(feature = "mobile-trust-rgb-owner")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum EndSession {
    Now,
    AfterQuit,
}
#[cfg(feature = "mobile-trust-rgb-owner")]
fn end_session(confirmed: bool) -> Option<EndSession> {
    if !confirmed || ENDING.get().is_some() {
        return None;
    }
    let end = if MODAL.get() || APP.with(|app| app.try_borrow_mut().is_err()) {
        EndSession::AfterQuit
    } else {
        EndSession::Now
    };
    ENDING.set(Some(end));
    Some(end)
}
#[cfg(all(test, feature = "mobile-trust-rgb-owner"))]
#[test]
fn confirmed_end_waits_for_the_borrow_and_never_repeats() {
    APP.with_borrow_mut(|_| {
        assert!(end_session(false).is_none());
        assert!(matches!(end_session(true), Some(EndSession::AfterQuit)));
        assert!(end_session(true).is_none());
    });
    assert!(matches!(ENDING.take(), Some(EndSession::AfterQuit)));
    assert!(matches!(end_session(true), Some(EndSession::Now)));
    assert!(matches!(ENDING.take(), Some(EndSession::Now)));
}
// Un message Win32 peut rappeler la fenêtre en cours de traitement.
fn read_desk<T>(read: impl FnOnce(&Desk) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow().ok()?.as_ref().map(read))
}
fn edit_desk<T: Default>(edit: impl FnOnce(&mut Desk) -> T) -> T {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(edit))
        .unwrap_or_default()
}
fn snapshot() -> View {
    CONTROL.with_borrow(|ctl| ctl.as_ref().map(UiControl::snapshot).unwrap_or_default())
}
fn command(c: Command) {
    command_at(c, crate::desktop::output_epoch());
}
fn command_at(c: Command, epoch: u64) {
    #[cfg(feature = "mobile-studio-pilot")]
    if matches!(&c, Command::RefreshDevices) {
        return;
    }
    // La version de validation ne peut ni prendre les appareils, ni ouvrir une source privée.
    #[cfg(all(feature = "studio-lab", feature = "mobile-trust-rgb-owner"))]
    if matches!(&c, Command::StartLights(..)) {
        return;
    }
    #[cfg(feature = "studio-lab")]
    if matches!(&c, Command::Start(..))
        || matches!(&c, Command::Apply(l,_)|Command::Select(l,_) if l.scene.needs_consent())
    {
        return;
    }
    CONTROL.with_borrow(|ctl| {
        if let Some(client) = ctl {
            client.send_at(c, epoch);
        }
    });
}
fn dark(hwnd: HWND) {
    // SAFETY: DWMWA_USE_IMMERSIVE_DARK_MODE attend un BOOL de 32 bits.
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, &1, 4);
    }
}
fn tray(hwnd: HWND, add: bool) -> bool {
    let mut icon = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_TIP | NIF_ICON | NIF_MESSAGE,
        uCallbackMessage: TRAY,
        hIcon: ICON.get(),
        ..Default::default()
    };
    let tip = wide(&crate::i18n::tr(
        "Prisme · Clic pour ouvrir, clic droit pour les commandes",
    ));
    let end = tip.len().min(icon.szTip.len() - 1);
    icon.szTip[..end].copy_from_slice(&tip[..end]);
    let ok = unsafe { Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &icon) != 0 };
    TRAY_SET.set(add && ok);
    ok
}
/// Signaler sur le PC ce que le téléphone vient d’y changer, même fenêtre masquée.
#[cfg(feature = "mobile-trust-rgb-owner")]
fn announce(hwnd: HWND, d: &mut Desk, text: &str) {
    d.note = text.into();
    if !TRAY_SET.get() {
        return;
    }
    let mut icon = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_NOSOUND,
        ..Default::default()
    };
    let title = wide("Prisme");
    icon.szInfoTitle[..title.len()].copy_from_slice(&title);
    let message = wide(&crate::i18n::tr(text));
    let end = message.len().min(icon.szInfo.len() - 1);
    icon.szInfo[..end].copy_from_slice(&message[..end]);
    // SAFETY: structure locale complète, copiée par le shell pendant l’appel.
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &icon);
    }
}
fn gdi_monitors() -> Vec<[i32; 4]> {
    unsafe extern "system" fn found(_: HMONITOR, _: HDC, area: *mut RECT, p: LPARAM) -> i32 {
        if !area.is_null() {
            // SAFETY: énumération synchrone, vecteur local valide.
            unsafe {
                (*(p as *mut Vec<RECT>)).push(*area);
            }
        }
        1
    }
    let mut screens = Vec::<RECT>::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(found),
            (&mut screens as *mut Vec<RECT>) as isize,
        );
    }
    screens.sort_by_key(|r| (r.left != 0 || r.top != 0, r.left, r.top));
    screens
        .into_iter()
        .map(|r| [r.left, r.top, r.right - r.left, r.bottom - r.top])
        .collect()
}
fn cursor_in(hwnd: HWND) -> Option<Pt> {
    let mut p = POINT::default();
    // SAFETY: conversion seulement si le pointeur appartient à la fenêtre indiquée.
    let inside = !hwnd.is_null()
        && unsafe {
            GetCursorPos(&mut p) != 0
                && WindowFromPoint(p) == hwnd
                && ScreenToClient(hwnd, &mut p) != 0
        };
    inside.then(|| [logical(p.x), logical(p.y)])
}
fn client_cursor() -> Option<Pt> {
    // SAFETY: le pointeur est converti seulement pour la fenêtre active du fil.
    let hwnd = unsafe { GetActiveWindow() };
    cursor_in(hwnd)
}
fn hovered_child(hwnd: HWND) -> HWND {
    // SAFETY: seule une fenêtre enfant directe peut recevoir le survol.
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let h = WindowFromPoint(pt);
        if GetParent(h) == hwnd { h } else { null_mut() }
    }
}
fn canvas_cursor() -> Option<*const u16> {
    let p = client_cursor()?;
    let sheet = SHEET.with(|s| s.try_borrow().ok().map(|s| Rc::clone(&s)))?;
    let surface = sheet.marks.iter().find_map(|m| match m {
        Mark::Art(a, k) if inside(*a, p) => Some(*k),
        _ => None,
    })?;
    read_desk(|d| match surface {
        Surface::Placement => Some(IDC_SIZEALL),
        Surface::Transfer if d.studio.knot.is_some() => Some(IDC_SIZEALL),
        Surface::Layers if !d.look.layers.is_empty() => Some(IDC_CROSS),
        Surface::Grade if d.original => Some(IDC_CROSS),
        Surface::Paint | Surface::Chart => Some(IDC_CROSS),
        _ => None,
    })?
}
fn content(dc: HDC) -> bool {
    read_desk(|d| pages::draw(dc, d, &snapshot(), &current_sheet())).is_some()
}
fn paint(hwnd: HWND) {
    // SAFETY: handles éphémères dans le couple BeginPaint/EndPaint.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(hwnd, &mut ps);
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        let visible = IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0;
        buffered(screen, [0, 0, r.right, r.bottom], visible, content, || {});
        EndPaint(hwnd, &ps);
    }
}
#[cfg(feature = "mobile-studio-remote")]
fn reconcile_mobile(d: &mut Desk, v: &View) {
    if d.drag.is_some() || d.studio.undo.gesture.is_some() {
        return;
    }
    thread_local! { static SEEN: Cell<u64> = const { Cell::new(0) }; }
    let mut seen = SEEN.get();
    if v.reconcile_mobile(&mut d.look, &mut seen) {
        d.playlist = false;
        workbench::settle(d);
    }
    SEEN.set(seen);
}

// Un rappel Win32 peut remplacer le plan. Chaque lecteur conserve sa version immuable.
fn current_sheet() -> Rc<Sheet> {
    SHEET.with_borrow(Rc::clone)
}
fn refresh(hwnd: HWND, controls: bool) {
    if controls {
        native::sync(hwnd);
    }
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}
fn update(hwnd: HWND) {
    let shown = |h| unsafe { IsWindowVisible(h) != 0 && IsIconic(h) == 0 };
    let visible = shown(hwnd);
    let count = CYCLE.get().wrapping_add(1);
    CYCLE.set(count);
    #[cfg(feature = "mobile-studio-transport")]
    if count.is_multiple_of(4) {
        mobile::close_expired();
    }
    if MODAL.get() {
        return;
    }
    let periodic = count.is_multiple_of(8);
    let animate = count.is_multiple_of(2);
    let (repaint, link_changed, gallery_playing) = edit_desk(|d| {
        d.collect();
        #[cfg(prisme_live)]
        if periodic && (d.page == 4 || d.cooler.deck.running()) {
            d.cooler.deck.poll();
        }
        #[cfg(feature = "mobile-trust-router")]
        if periodic {
            d.preferences.trust.poll();
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        trust_settings::poll_lights(hwnd, d);
        workbench::poll_api(hwnd, d);
        if !refresh_demand(d, visible) {
            return (false, false, false);
        }
        let v = snapshot();
        #[cfg(feature = "mobile-studio-remote")]
        reconcile_mobile(d, &v);
        d.look.scene = v.reconcile(d.look.scene);
        let hover = if visible && d.page == 2 {
            placement_hover(d, &v)
        } else {
            None
        };
        let link_changed = std::mem::replace(&mut d.studio.layout_hover, hover) != hover;
        lan::tick(d, &v);
        if count % 15 == 14 && d.rules.active {
            actions::prepare_scan(d, &v);
        }
        if count.is_multiple_of(15) && (d.playlist || d.rules.active) {
            actions::tick(hwnd, d, &v, None);
        } else if d.rules.playback.running() {
            actions::advance(hwnd, d, &v);
        }
        let packs = d.page == 9 && d.studio.packs.is_some() && animate;
        let repaint = visible && (live_preview(d.page) || periodic || packs);
        (repaint, link_changed, !v.paused)
    });
    if repaint {
        refresh(hwnd, link_changed || periodic);
        if current_sheet().page == 0 {
            for id in [477, 478] {
                invalidate(unsafe { GetDlgItem(hwnd, id) });
            }
        }
    }
    if visible {
        // Le survol ne redessine que le bouton quitté et le nouveau.
        let now = hovered_child(hwnd);
        redraw_hover(TRACK.replace(now), now, |h| unsafe { GetParent(h) == hwnd });
    }
    if animate {
        cards::animate(hwnd, visible, gallery_playing);
    }
}
fn invalidate(hwnd: HWND) {
    if !hwnd.is_null() {
        unsafe {
            InvalidateRect(hwnd, null(), 0);
        }
    }
}

fn placement_hover(d: &Desk, v: &View) -> Option<usize> {
    let pt = client_cursor()?;
    devices::hot_channel(d, v, current_sheet().find(Surface::Placement)?, pt)
}

fn live_preview(page: u8) -> bool {
    matches!(page, 0 | 2 | 13..=15 | 17 | 18)
}

fn refresh_demand(d: &mut Desk, visible: bool) -> bool {
    let auxiliary = d.lan.active();
    let foreground = visible || auxiliary;
    let raw = d.page == 13 && d.original;
    CONTROL.with_borrow(|ctl| {
        if let Some(c) = ctl {
            c.visible(
                foreground,
                auxiliary || visible && live_preview(d.page),
                visible && raw,
            );
        }
    });
    let watch = d.needs_sensors(visible, cfg!(feature = "studio-lab"));
    #[cfg(feature = "mobile-trust-rgb-owner")]
    let watch = watch || trust_settings::reads_system(d);
    d.sensors.watch(watch);
    foreground || d.rules.active || d.playlist
}

// Les commandes Windows renvoient le premier refus affichable. N’allouer le texte qu’en cas d’échec.
fn reject_if(blocked: bool, reason: &str) -> Result<(), String> {
    if blocked { Err(reason.into()) } else { Ok(()) }
}

fn pressed(hwnd: HWND, id: u32, child: HWND) {
    if MODAL.get() || unsafe { GetDlgItem(hwnd, id as i32) != child || IsWindowVisible(child) == 0 }
    {
        return;
    }
    activate(hwnd, id);
}
fn prepare_click_note(note: &mut String, id: u32) {
    if id != FILE_SENSOR_PREVIEW {
        note.clear();
    }
}
fn activate(hwnd: HWND, id: u32) {
    if MODAL.get() || current_sheet().control(id).is_some_and(|b| !b.enabled) {
        return;
    }
    let v = snapshot();
    MODAL.set(true);
    let leaving = edit_desk(|d| {
        let page = d.page;
        d.drag = None;
        d.studio.undo.end(&d.look);
        #[cfg(feature = "mobile-studio-remote")]
        reconcile_mobile(d, &v);
        let remember = shell::destination(id).is_none()
            && !matches!(id, 401 | 402 | 15 | 16 | 17 | 118 | 119 | 351 | 922..=924);
        let before = remember.then(|| d.look.clone());
        prepare_click_note(&mut d.note, id);
        if let Err(e) = fields::click(hwnd, d, &v, id) {
            d.note = e;
        }
        workbench::settle(d);
        if let Some(before) = before {
            d.studio.undo.push(before, &d.look);
        }
        #[cfg(prisme_live)]
        if page != d.page && d.page == 4 {
            d.cooler.deck.poll();
        }
        page != d.page
    });
    MODAL.set(false);
    if leaving {
        TRACK.set(null_mut());
        unsafe {
            SetFocus(hwnd);
        }
    }
    refresh(hwnd, true);
    if matches!(id, 403 | 479 | 870..=872 | 565..=568) {
        let sheet = current_sheet();
        let field = [209, 205]
            .into_iter()
            .find(|&id| sheet.control(id).is_some())
            .unwrap_or(206);
        unsafe {
            let h = GetDlgItem(hwnd, field as i32);
            if !h.is_null() && IsWindowVisible(h) != 0 {
                SetFocus(h);
                SendMessageW(h, 0xb1, 0, -1);
            }
        }
    }
}
fn drag(hwnd: HWND, l: LPARAM, first: bool) {
    if MODAL.get() {
        return;
    }
    let p = message_point(l);
    if first
        && let Some(id) = SHEET.with_borrow(|s| {
            s.controls
                .iter()
                .find(|b| b.edit() && inside(inset(b.pos, -9), p))
                .map(|b| b.id)
        })
    {
        unsafe {
            SetFocus(GetDlgItem(hwnd, id as i32));
        }
        return;
    }
    let captured = edit_desk(|d| {
        if !first && d.drag.is_none() {
            return false;
        }
        let v = snapshot();
        if first {
            d.studio.undo.end(&d.look);
            #[cfg(feature = "mobile-studio-remote")]
            reconcile_mobile(d, &v);
            d.studio.undo.begin(&d.look);
            d.note.clear();
        }
        fields::pointer(d, &v, &current_sheet(), p, first);
        if d.drag.is_none() {
            d.studio.undo.end(&d.look)
        }
        d.drag.is_some()
    });
    if captured && first {
        unsafe {
            SetCapture(hwnd);
        }
    }
    if captured || first {
        refresh(hwnd, true);
    }
}
fn end_drag(hwnd: HWND, l: LPARAM, released: bool) {
    let captured = || released && unsafe { GetCapture() == hwnd };
    if captured()
        && read_desk(|d| {
            #[cfg(prisme_live)]
            if d.page == 4 && d.cooler.tuner.is_some() && matches!(d.drag, Some(Drag::Graph)) {
                return true;
            }
            d.drag.as_ref().is_some_and(Drag::uses_release_position)
        }) == Some(true)
    {
        drag(hwnd, l, false);
    }
    edit_desk(|d| {
        #[cfg(prisme_live)]
        if matches!(d.drag, Some(Drag::Graph))
            && let Some(t) = &mut d.cooler.tuner
        {
            t.finish(captured() && d.page == 4 && !d.preferences.signal_view);
        }
        d.drag = None;
        d.studio.undo.end(&d.look);
    });
    refresh(hwnd, true);
    if captured() {
        unsafe {
            ReleaseCapture();
        }
    }
}
fn shutdown(hwnd: HWND) {
    // SAFETY: appelé sur le fil de la fenêtre principale lors de WM_DESTROY.
    unsafe {
        #[cfg(feature = "mobile-studio-transport")]
        mobile::stop();
        KillTimer(hwnd, 1);
        transitions::stop(hwnd);
        if SESSION_NOTICES.replace(false) {
            windows_sys::Win32::System::RemoteDesktop::WTSUnRegisterSessionNotification(hwnd);
        }
        if TRAY_SET.get() {
            tray(hwnd, false);
        }
        APP.with_borrow_mut(|s| {
            if let Some(d) = s {
                #[cfg(feature = "mobile-trust-experimental")]
                {
                    d.preferences.trust = Default::default();
                }
                d.stop_aux();
                actions::disable_rules(hwnd, d);
            }
        });
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if ENDING.take() == Some(EndSession::AfterQuit) {
            return; // La boucle extérieure a déjà reçu WM_QUIT.
        }
        PostQuitMessage(0);
    }
}

// Une entrée non prise en charge garde le comportement Windows, y compris en mode modal.
fn input(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_COMMAND if l != 0 => {
            let id = w as u16 as u32;
            match (w >> 16) as u32 {
                EN_CHANGE => native::changed(hwnd, id),
                BN_CLICKED => pressed(hwnd, id, l as HWND),
                _ => return None,
            }
        }
        WM_MOUSEWHEEL => native::wheel(hwnd, w),
        WM_HOTKEY if !MODAL.get() => {
            edit_desk(|d| {
                if d.rules.registered.contains(&(w as i32)) && ((l >> 16) & 0xffff) == w as isize {
                    let v = snapshot();
                    #[cfg(feature = "mobile-studio-remote")]
                    reconcile_mobile(d, &v);
                    actions::tick(hwnd, d, &v, Some(w));
                }
            });
            refresh(hwnd, true);
        }
        WM_SETCURSOR if w == hwnd as usize && l as u16 == HTCLIENT as u16 && !MODAL.get() => {
            let cursor = canvas_cursor()?;
            // SAFETY: curseur système partagé, sans transfert de propriété.
            unsafe {
                SetCursor(LoadCursorW(null_mut(), cursor));
            }
            return Some(1);
        }
        WM_LBUTTONDOWN => drag(hwnd, l, true),
        WM_MOUSEMOVE if w & 1 != 0 => drag(hwnd, l, false),
        WM_MOUSEMOVE if !MODAL.get() && matches!(current_sheet().page, 4 | 5) => {
            refresh(hwnd, false)
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED if !MODAL.get() => end_drag(hwnd, l, msg == WM_LBUTTONUP),
        _ => return None,
    }
    Some(0)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: les pointeurs de message restent limités à l'appel Win32.
    unsafe {
        if matches!(
            msg,
            WM_SIZE | WM_MOVE | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SHOWWINDOW | WM_DESTROY
        ) {
            discard_frame();
        }
        match msg {
            WM_PAINT => paint(hwnd),
            WM_PRINTCLIENT if w != 0 => {
                content(w as HDC);
            }
            WM_ERASEBKGND => return 1,
            // Atomics only. Lock and suspend notifications can interrupt a modal owner.
            WM_WTSSESSION_CHANGE
                if matches!(
                    w as u32,
                    WTS_SESSION_LOCK
                        | WTS_SESSION_LOGOFF
                        | WTS_REMOTE_DISCONNECT
                        | WTS_CONSOLE_DISCONNECT
                ) =>
            {
                crate::desktop::revoke_outputs();
            }
            WM_DISPLAYCHANGE => crate::desktop::revoke_outputs(),
            WM_POWERBROADCAST if w as u32 == PBT_APMSUSPEND => {
                crate::vengeance::pause(true);
                crate::desktop::revoke_outputs();
                return 1;
            }
            WM_POWERBROADCAST if w as u32 == PBT_APMRESUMEAUTOMATIC => {
                crate::vengeance::pause(false);
                return 1;
            }
            WM_TIMER if w == transitions::TIMER => transitions::tick(hwnd),
            WM_TIMER if w == 1 => update(hwnd),
            WM_SETTINGCHANGE => {
                transitions::stop(hwnd);
                invalidate(hwnd);
            }
            WM_DRAWITEM if l != 0 => {
                cards::button(&*(l as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_CTLCOLOREDIT => return edit_colors(w as HDC),
            WM_SIZE if w as u32 == SIZE_MINIMIZED => {
                if tray(hwnd, true) {
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
            WM_DPICHANGED if l != 0 => dpi::changed(hwnd, (w & 0xffff) as u32, *(l as *const RECT)),
            WM_GETMINMAXINFO if l != 0 => {
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = dpi::minimum(hwnd);
            }
            WM_SIZE if matches!(w as u32, SIZE_RESTORED | SIZE_MAXIMIZED) => {
                refresh(hwnd, true);
                if TRAY_SET.get() {
                    tray(hwnd, false);
                }
            }
            TRAY if TRAY_SET.get() && w == 1 => match l as u32 {
                WM_LBUTTONUP => tray_menu::restore(hwnd),
                WM_RBUTTONUP => tray_menu::show(hwnd),
                _ => return DefWindowProcW(hwnd, msg, w, l),
            },
            m if m != 0 && m == TASKBAR_CREATED.get() && TRAY_SET.get() => {
                if !tray(hwnd, true) {
                    tray_menu::restore(hwnd);
                }
            }
            #[cfg(feature = "mobile-trust-rgb-owner")]
            WM_CLOSE | WM_SYSCOMMAND if ENDING.get().is_some() => {}
            #[cfg(feature = "mobile-trust-rgb-owner")]
            WM_SYSCOMMAND
                if w & 0xfff0 == SC_CLOSE as usize
                    && trust_settings::automatic()
                    && !MODAL.get() =>
            {
                if tray(hwnd, true) {
                    ShowWindow(hwnd, SW_HIDE);
                } else {
                    DestroyWindow(hwnd);
                }
            }
            #[cfg(feature = "mobile-trust-rgb-owner")]
            WM_ENDSESSION if trust_settings::automatic() => {
                if let Some(end) = end_session(w != 0) {
                    crate::desktop::PHONE_SESSION.end();
                    crate::desktop::revoke_outputs();
                    command(Command::Close);
                    match end {
                        EndSession::Now => {
                            DestroyWindow(hwnd);
                        }
                        // WM_QUIT fait sortir aussi les dialogues qui détiennent Desk.
                        EndSession::AfterQuit => PostQuitMessage(0),
                    }
                }
            }
            WM_CLOSE => {
                if !MODAL.get() {
                    DestroyWindow(hwnd);
                }
            }
            WM_DESTROY => shutdown(hwnd),
            _ => return input(hwnd, msg, w, l).unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l)),
        }
    }
    0
}
pub fn error(e: &str) {
    // L’échec peut précéder la fenêtre : relire d’abord la langue choisie.
    crate::i18n::init(None);
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(&crate::i18n::tr(e)).as_ptr(),
            w!("Prisme"),
            MB_OK | MB_ICONERROR,
        );
    }
}
#[cfg(not(feature = "studio-lab"))]
fn hardware_instance(
    name: *const u16,
) -> Result<Option<std::os::windows::io::OwnedHandle>, String> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    // SAFETY: callers retain the UTF-16 name; an open handle leases the named kernel object.
    let (handle, code) = unsafe {
        SetLastError(0);
        let handle = CreateMutexW(null(), 0, name);
        (handle, GetLastError())
    };
    if handle.is_null() {
        return Err("Ouverture de la fenêtre impossible (instance).".into());
    }
    // SAFETY: a successful CreateMutexW returned this handle to the caller.
    let owned = unsafe { OwnedHandle::from_raw_handle(handle) };
    Ok((code != ERROR_ALREADY_EXISTS).then_some(owned))
}

#[cfg(all(test, not(feature = "studio-lab")))]
#[test]
fn material_instance_guard_is_exclusive_without_starting_a_runtime() {
    let name = wide(&format!("Local\\Prisme.Qa.{}", std::process::id()));
    let first = hardware_instance(name.as_ptr())
        .unwrap()
        .expect("first lease");
    assert!(hardware_instance(name.as_ptr()).unwrap().is_none());
    drop(first);
    assert!(hardware_instance(name.as_ptr()).unwrap().is_some());
}

pub fn show() -> Result<(), String> {
    // Keep the common production lease alive through renderer and OpenRGB shutdown.
    #[cfg(not(feature = "studio-lab"))]
    let _hardware = hardware_instance(w!("Local\\PrismeAuroraLocal.Instance"))?;
    #[cfg(not(feature = "studio-lab"))]
    let starting = _hardware.is_none();
    #[cfg(feature = "studio-lab")]
    let starting = false;
    unsafe {
        let old = FindWindowW(CLASS, null());
        if starting || !old.is_null() {
            #[cfg(feature = "mobile-trust-experimental")]
            if trust_launch_requested() && !trust_settings::automatic() {
                return Err("Prisme est déjà ouvert. Ferme-le, puis relance-le.".into());
            }
            #[cfg(feature = "mobile-studio-remote")]
            if mobile::remote_requested() {
                return Err("Prisme est déjà ouvert. Ferme-le, puis relance-le.".into());
            }
            if !old.is_null() {
                ShowWindow(old, SW_RESTORE);
                SetForegroundWindow(old);
            }
            return Ok(());
        }
        let inst = GetModuleHandleW(null());
        let mut icon = LoadIconW(inst, 1 as _);
        if icon.is_null() {
            icon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        ICON.set(icon);
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let mut work = RECT::default();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) == 0 {
            work = RECT {
                left: 0,
                top: 0,
                right: sw,
                bottom: sh,
            }
        }
        let (sw, sh) = (work.right - work.left, work.bottom - work.top);
        let system_dpi = GetDpiForSystem();
        DPI.set(dpi::scale_for(work, system_dpi));
        for (name, f) in [
            (
                CLASS,
                Some(proc as unsafe extern "system" fn(_, _, _, _) -> _),
            ),
            (picker::CLASS, Some(picker::procedure)),
        ] {
            let cls = WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: f,
                hInstance: inst,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hIcon: icon,
                lpszClassName: name,
                ..Default::default()
            };
            if RegisterClassW(&cls) == 0 {
                return Err("Ouverture de la fenêtre impossible (class).".into());
            }
        }
        let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
        let mut bounds = rect([
            0,
            0,
            logical(sw - 42).clamp(MIN_W, WIDTH),
            logical(sh - 70).clamp(MIN_H, HEIGHT),
        ]);
        dpi::border(&mut bounds, system_dpi);
        let (w, h) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        let hwnd = CreateWindowExW(
            0,
            CLASS,
            w!("Prisme"),
            style,
            work.left + (sw - w) / 2,
            work.top + (sh - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if hwnd.is_null() {
            return Err("Ouverture de la fenêtre impossible (window).".into());
        }
        dark(hwnd);
        // Fail before constructing anything that may outlive the shared instance lease.
        if SetTimer(hwnd, 1, 50, None) == 0 {
            DestroyWindow(hwnd);
            return Err("Ouverture de la fenêtre impossible (timer).".into());
        }
        let desk = Desk::new();
        #[cfg(prisme_live)]
        let desk = {
            let mut d = desk;
            d.cooler.deck.activate();
            d
        };
        let scene = desk.look.scene;
        let held = scene.retired();
        crate::i18n::init(desk.preferences.locale());
        APP.set(Some(desk));
        let ok = native::sync(hwnd);
        if !ok {
            DestroyWindow(hwnd);
            return Err("Ouverture de la fenêtre impossible (controls).".into());
        }
        {
            use windows_sys::Win32::System::RemoteDesktop::{
                NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
            };
            SESSION_NOTICES.set(WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) != 0);
        }
        CONTROL.set(Some(if held {
            UiControl::held(scene)
        } else {
            UiControl::new()
        }));
        APP.with_borrow(|state| {
            if let Some(d) = state
                && !held
                && (d.lib.startup.is_some() || d.preferences.imported.is_some())
            {
                actions::apply(d);
            }
        });
        #[cfg(feature = "mobile-trust-router")]
        if trust_settings::private_requested() && !trust_settings::automatic() {
            // Explicit launch opens the panel only. Arming still requires a local click.
            activate(hwnd, 176);
            activate(hwnd, trust_settings::ENTRY);
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        let hidden = if trust_settings::automatic() {
            if let Some(reason) = edit_desk(|d| d.preferences.trust.start().err()) {
                error(&reason);
            }
            trust_settings::background() && tray(hwnd, true)
        } else {
            false
        };
        #[cfg(not(feature = "mobile-trust-rgb-owner"))]
        let hidden = false;
        if !hidden {
            ShowWindow(hwnd, SW_SHOWNORMAL);
        }
        edit_desk(|d| d.openrgb.restore(hwnd, held, hidden, &mut d.note));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if (msg.hwnd == hwnd || IsChild(hwnd, msg.hwnd) != 0) && native::key(hwnd, &msg) {
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if ENDING.get() == Some(EndSession::AfterQuit) {
            DestroyWindow(hwnd);
        }
        let result = CONTROL.take().map(|mut ctl| ctl.finish()).unwrap_or(Ok(()));
        if let Some(mut desk) = APP.take() {
            desk.openrgb.shutdown();
        }
        crate::vengeance::close();
        flush_fonts();
        result
    }
}
