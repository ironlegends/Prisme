use super::*;
use crate::mobile_trust::owner::OwnerDevice;
use uuid::Uuid;

#[cfg(feature = "mobile-trust-rgb-owner")]
pub(crate) fn owner_rgb_panel_click(
    store: crate::mobile_trust::owner::OwnerStore,
    phone: Uuid,
    zone: &'static str,
) -> crate::mobile_trust::owner::OwnerStore {
    let view = store.snapshot();
    let index = view
        .devices
        .iter()
        .position(|device| device.id == phone)
        .unwrap();
    let (sheet, frame, selection, clicked) =
        rgb_fixture_projection(view, index, store.rgb_choices(), zone).unwrap();
    let window = rgb_fixture_window();
    assert!(!native::owner_lab_control(window.0, sheet.control(clicked).unwrap()).is_null());
    let (store, result) = crate::ui::trust_settings::click_rgb_fixture(
        store, sheet, frame, selection, window.0, clicked,
    );
    result.expect("native Panel::click must stage the exact local choice");
    store
}

#[cfg(feature = "mobile-trust-router")]
fn rgb_fixture_projection(
    view: &OwnerView,
    index: usize,
    zones: &[&'static str],
    zone: &'static str,
) -> Option<(Sheet, Frame, Selection, u32)> {
    let clicked = APPROVE_RGB + zones.iter().position(|offered| *offered == zone)? as u32;
    let mut selection = Selection::default();
    let mut sheet = Sheet::new([MIN_W, MIN_H], 16);
    let frame = compose_live(&mut sheet, view, &selection, 4990, None, None, false);
    assert!(!frame.contains(APPROVE_RGB));
    checked_action(
        PHONE_FIRST + index as u32,
        &Witness { sheet, frame },
        view,
        &mut selection,
        "",
    );
    let mut sheet = Sheet::new([MIN_W, MIN_H], 16);
    let mut frame = compose_live(&mut sheet, view, &selection, 4990, None, None, false);
    add_targeted_rgb(&mut sheet, &mut frame, view, zones);
    Some((sheet, frame, selection, clicked))
}

#[cfg(feature = "mobile-trust-router")]
fn rgb_fixture_window() -> HostWindow {
    // SAFETY: hidden disposable control; neither the owner app nor hardware is running here.
    unsafe {
        let window = HostWindow(CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("Prisme · test RGB ciblé"),
            WS_POPUP,
            -30000,
            -30000,
            MIN_W,
            MIN_H,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        ));
        assert!(!window.0.is_null());
        window
    }
}

#[cfg(feature = "mobile-trust-router")]
pub(crate) fn owner_rgb_click(
    view: &OwnerView,
    index: usize,
    zones: &[&'static str],
    zone: &'static str,
) -> Option<OwnerAction> {
    let (sheet, frame, mut selection, clicked) = rgb_fixture_projection(view, index, zones, zone)?;
    let window = rgb_fixture_window();
    let button = native::owner_lab_control(window.0, sheet.control(clicked).unwrap());
    assert!(!button.is_null());
    let mut other = Selection::default();
    assert!(checked_native_action(window.0, clicked, &frame, view, &mut other).is_none());
    checked_native_action(window.0, clicked, &frame, view, &mut selection)
}

const A: Uuid = Uuid::from_u128(1);
const B: Uuid = Uuid::from_u128(2);

struct HostWindow(HWND);
impl Drop for HostWindow {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}
struct Bitmap(HDC, HBITMAP, HGDIOBJ);
impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: only the test's memory DC and its own bitmap are released.
        unsafe {
            if !self.2.is_null() {
                SelectObject(self.0, self.2);
            }
            if !self.1.is_null() {
                DeleteObject(self.1);
            }
            if !self.0.is_null() {
                DeleteDC(self.0);
            }
        }
    }
}

struct Witness {
    sheet: Sheet,
    frame: Frame,
}
fn compose(view: &OwnerView, selection: &Selection, size: Pt) -> Witness {
    let mut sheet = Sheet::new(size, 16);
    let frame = compose_into(&mut sheet, view, selection, None);
    Witness { sheet, frame }
}
fn checked_action(
    id: u32,
    witness: &Witness,
    view: &OwnerView,
    selection: &mut Selection,
    code: &str,
) -> Option<OwnerAction> {
    super::checked_action(id, &witness.frame, view, selection, code)
}

fn native_codes_and_pixels(
    frame: &mut Witness,
    view: &OwnerView,
    selection: &mut Selection,
) -> Option<OwnerAction> {
    let sheet = &mut frame.sheet;
    let [w, h] = sheet.dims;
    assert!(sheet.controls.iter().all(|control| {
        let [x, y, width, height] = control.pos;
        x >= 0 && y >= 0 && width > 0 && height > 0 && x + width <= w && y + height <= h
    }));
    // SAFETY: a hidden, no-activate test host; no message targets another window.
    unsafe {
        let win = HostWindow(CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("Prisme owner lab witness"),
            WS_POPUP,
            -30000,
            -30000,
            w,
            h,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        ));
        assert!(!win.0.is_null());
        let edit_widget = sheet.control(CODE).unwrap();
        let edit = native::owner_lab_control(win.0, edit_widget);
        let button_widget = sheet.control(COMPARE).unwrap();
        let button = native::owner_lab_control(win.0, button_widget);
        assert!(!edit.is_null() && !button.is_null());
        assert_eq!(GetDlgItem(win.0, CODE as i32), edit);
        assert_eq!(GetDlgItem(win.0, COMPARE as i32), button);
        assert_eq!(GetWindowLongW(win.0, GWL_STYLE) as u32 & WS_VISIBLE, 0);
        for child in [edit, button] {
            assert_eq!(
                GetWindowLongW(child, GWL_STYLE) as u32 & (WS_VISIBLE | WS_DISABLED),
                WS_VISIBLE
            );
        }
        let mut pilot_widget = edit_widget.clone();
        pilot_widget.id = mobile::COMPARE_CODE;
        let pilot = native::owner_lab_control(win.0, &pilot_widget);
        assert!(!pilot.is_null());
        for comparison in [edit, pilot] {
            use windows_sys::Win32::UI::Controls::{EM_GETLIMITTEXT, EM_GETPASSWORDCHAR};
            assert_eq!(
                SendMessageW(comparison, EM_GETPASSWORDCHAR, 0, 0),
                b'*' as isize
            );
            assert_eq!(SendMessageW(comparison, EM_GETLIMITTEXT, 0, 0), 6);
        }
        ShowWindow(pilot, SW_HIDE);
        assert_ne!(GetForegroundWindow(), win.0);

        let mut bmp = Bitmap(CreateCompatibleDC(null_mut()), null_mut(), null_mut());
        assert!(!bmp.0.is_null());
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = null_mut();
        bmp.1 = CreateDIBSection(bmp.0, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        assert!(!bmp.1.is_null() && !pixels.is_null());
        bmp.2 = SelectObject(bmp.0, bmp.1);
        assert!(!bmp.2.is_null());
        block(bmp.0, [0, 0, w, h], BG);
        for mark in &sheet.marks {
            match mark {
                Mark::Block(a, c, 0) => block(bmp.0, *a, *c),
                Mark::Block(a, c, radius) => rounded(bmp.0, *a, *radius, *c),
                Mark::Text(a, text, size, weight, c, false) => {
                    label(bmp.0, text, *a, *size, *weight, *c)
                }
                Mark::Text(a, text, size, _, c, true) => end(bmp.0, text, *a, *size, *c),
                Mark::Art(..) => panic!("Owner lab may not mount a live surface"),
            }
        }
        let edit_origin = rect(edit_widget.pos);
        let saved = SaveDC(bmp.0);
        assert_ne!(saved, 0);
        SetViewportOrgEx(bmp.0, edit_origin.left, edit_origin.top, null_mut());
        SendMessageW(edit, WM_PRINTCLIENT, bmp.0 as usize, PRF_CLIENT as isize);
        RestoreDC(bmp.0, saved);
        let [x, y, w, h] = button_widget.pos;
        let old = SHEET.replace(std::mem::take(sheet).into());
        cards::button(&DRAWITEMSTRUCT {
            CtlID: COMPARE,
            hwndItem: button,
            hDC: bmp.0,
            rcItem: RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            ..Default::default()
        });
        *sheet = std::rc::Rc::into_inner(SHEET.replace(old)).unwrap();
        assert_ne!(GetPixel(bmp.0, x + 12, y + h / 2), GetPixel(bmp.0, 0, 0));
        // Exercise the real EDIT only after rendering, and clear it before returning.
        SetWindowTextW(edit, w!("246810"));
        let action = checked_native_action(win.0, COMPARE, &frame.frame, view, selection);
        assert!(actions::edit(win.0, CODE as i32).is_empty());
        assert!(
            !frame
                .sheet
                .controls
                .iter()
                .any(|control| control.title.contains("246810"))
        );
        assert!(
            !frame
                .sheet
                .marks
                .iter()
                .any(|mark| matches!(mark, Mark::Text(_, text, ..) if text.contains("246810")))
        );
        assert_ne!(GetForegroundWindow(), win.0);
        action
    }
}

fn model(phase: OwnerPhase) -> OwnerView {
    OwnerView {
        phase,
        devices: [A, B]
            .into_iter()
            .map(|id| OwnerDevice {
                id,
                name: "Synthetic phone".into(),
                lighting: false,
            })
            .collect(),
        notice: None,
    }
}

#[test]
#[ignore = "isolated Win32 witness; no foreground, Studio, HTTP or hardware"]
fn native_owner_actions_match_the_rendered_candidate_and_recovery_state() {
    let mut selection = Selection::default();
    let size = [MIN_W, MIN_H];
    let rendered_off = compose(&model(OwnerPhase::Off), &selection, size);
    let managed = compose_into(
        &mut Sheet::new(size, 16),
        &model(OwnerPhase::Managed),
        &selection,
        Some(4985),
    );
    assert!(
        [ARM, INVITE_READ, INVITE_LIGHT, COMPARE, STOP]
            .into_iter()
            .all(|id| !managed.contains(id))
    );

    let armed = model(OwnerPhase::Ready);
    let compare = model(OwnerPhase::Compare);
    let mut settings = Sheet::new(size, 16);
    settings.btn(APPROVE, settings.work, "Not rendered by this owner panel");
    let embedded = compose_into(&mut settings, &compare, &selection, None);
    assert!(settings.control(CODE).is_some());
    assert!(!embedded.controls.contains(&APPROVE));
    let mut rendered = compose(&compare, &selection, size);
    assert!(rendered.sheet.control(APPROVE).is_none());
    assert!(checked_action(COMPARE, &rendered, &compare, &mut selection, "12345").is_none());
    // Render the actual Win32 buttons and EDIT on a memory bitmap, without the code.
    assert!(matches!(
        native_codes_and_pixels(&mut rendered, &compare, &mut selection),
        Some(OwnerAction::Compare { code }) if code == "246810"
    ));
    let waiting = model(OwnerPhase::AwaitCandidate);
    assert!(
        compose(&waiting, &selection, size)
            .sheet
            .control(APPROVE)
            .is_none()
    );
    let expired = model(OwnerPhase::InviteExpired);
    let rendered = compose(&expired, &selection, size);
    assert!(rendered.sheet.control(APPROVE).is_none());
    assert!(matches!(
        checked_action(CANCEL_INVITE, &rendered, &expired, &mut selection, ""),
        Some(OwnerAction::CancelInvite)
    ));
    assert!(checked_action(CANCEL_INVITE, &rendered, &armed, &mut selection, "").is_none());
    let candidate = model(OwnerPhase::Approve {
        id: A,
        lighting: false,
    });
    let other = model(OwnerPhase::Approve {
        id: B,
        lighting: true,
    });
    let rendered = compose(&candidate, &selection, size);
    assert!(checked_action(APPROVE, &rendered, &other, &mut selection, "").is_none());
    assert!(matches!(
        checked_action(APPROVE, &rendered, &candidate, &mut selection, ""),
        Some(OwnerAction::Approve(id)) if id == A
    ));

    let ready = model(OwnerPhase::Ready);
    let rendered = compose(&ready, &selection, size);
    assert_eq!(
        rendered.sheet.control(PHONE_FIRST).unwrap().title,
        "Synthetic phone · …000001 · Read only"
    );
    assert_eq!(
        rendered.sheet.control(PHONE_FIRST + 1).unwrap().title,
        "Synthetic phone · …000002 · Read only"
    );
    assert!(checked_action(PHONE_FIRST, &rendered, &ready, &mut selection, "").is_none());
    let rendered = compose(&ready, &selection, size);
    assert!(checked_action(REVOKE, &rendered, &ready, &mut selection, "").is_none());
    let rendered = compose(&ready, &selection, size);
    let mut missing = model(OwnerPhase::Ready);
    missing.devices.remove(0);
    assert!(checked_action(CONFIRM_REVOKE, &rendered, &missing, &mut selection, "").is_none());
    assert!(matches!(
        checked_action(CONFIRM_REVOKE, &rendered, &ready, &mut selection, ""),
        Some(OwnerAction::Revoke(id)) if id == A
    ));

    let blocked = model(OwnerPhase::StopUnknown);
    let rendered = compose(&blocked, &selection, size);
    assert!(rendered.sheet.control(ARM).is_none());
    assert_eq!(rendered.sheet.control(STOP).unwrap().title, "Retry Stop");
    assert!(checked_action(ARM, &rendered_off, &blocked, &mut selection, "").is_none());
    let recovery = model(OwnerPhase::Recovery {
        pending: Some(B),
        reset: true,
    });
    let rendered = compose(&recovery, &selection, size);
    assert!(rendered.sheet.control(INVITE_READ).is_none());
    assert!(rendered.sheet.marks.iter().any(
        |mark| matches!(mark, Mark::Text(_, value, ..) if value.contains("Local recovery required"))
    ));
    assert!(matches!(
        checked_action(RECOVER, &rendered, &recovery, &mut selection, ""),
        Some(OwnerAction::Recover(id)) if id == B
    ));
    assert!(checked_action(RESET, &rendered, &recovery, &mut selection, "").is_none());
    let rendered = compose(&recovery, &selection, size);
    assert!(matches!(
        checked_action(CONFIRM_RESET, &rendered, &recovery, &mut selection, ""),
        Some(OwnerAction::ResetAll)
    ));
}

#[cfg(feature = "mobile-trust-router")]
#[test]
fn settings_generation_only_exposes_current_local_actions() {
    let mut selection = Selection::default();
    let mut sheet = Sheet::new([MIN_W, MIN_H], 16);
    let off = model(OwnerPhase::Off);
    let ready = model(OwnerPhase::Ready);
    let frame = compose_live(&mut sheet, &off, &selection, 4985, None, None, false);
    assert!(matches!(
        super::checked_action(ARM, &frame, &off, &mut selection, ""),
        Some(OwnerAction::Arm)
    ));
    assert!(!frame.current(&ready, None));
    assert!(super::checked_action(ARM, &frame, &ready, &mut selection, "").is_none());
    let frame = compose_live(
        &mut Sheet::new([MIN_W, MIN_H], 16),
        &ready,
        &selection,
        4985,
        Some(Link {
            port: 49152,
            private_origin: None,
        }),
        None,
        true,
    );
    assert!(!frame.contains(ARM) && frame.contains(INVITE_READ));
    assert!(matches!(
        super::checked_action(STOP, &frame, &ready, &mut selection, ""),
        Some(OwnerAction::Stop)
    ));

    let comparing = model(OwnerPhase::Compare);
    let frame = compose_live(
        &mut sheet,
        &comparing,
        &selection,
        4985,
        None,
        Some(A),
        false,
    );
    assert!(frame.current(&comparing, Some(A)));
    assert!(!frame.current(&comparing, Some(B)));
    assert!(matches!(
        super::checked_action(COMPARE, &frame, &comparing, &mut selection, "123456"),
        Some(OwnerAction::Compare { .. })
    ));
    let approved = model(OwnerPhase::Approve {
        id: B,
        lighting: false,
    });
    assert!(!frame.current(&approved, Some(A)));
    assert!(stop_from(STOP, &frame));
    assert!(!stop_from(APPROVE, &frame));
    assert!(matches!(
        super::checked_action(STOP, &frame, &approved, &mut selection, ""),
        Some(OwnerAction::Stop)
    ));
}

#[cfg(feature = "mobile-trust-router")]
#[test]
fn revocation_never_offers_a_competing_output_grant() {
    let mut view = model(OwnerPhase::Ready);
    view.devices[0].lighting = true;
    let mut selection = Selection {
        phone: Some(A),
        confirm: Some(Confirmation::Device(A)),
    };
    for size in [[MIN_W, MIN_H], [WIDTH, HEIGHT]] {
        let mut sheet = Sheet::new(size, 16);
        let mut frame = compose_live(
            &mut sheet,
            &view,
            &selection,
            4985,
            Some(Link {
                port: 49152,
                private_origin: None,
            }),
            None,
            false,
        );
        add_targeted_rgb(&mut sheet, &mut frame, &view, &["keyboard", "mouse"]);
        assert!(frame.contains(CONFIRM_REVOKE) && frame.contains(CANCEL));
        let [x, _, _, _] = sheet.control(CONFIRM_REVOKE).unwrap().pos;
        for id in (APPROVE_RGB..PHONE_FIRST).rev() {
            if let Some(button) = sheet.control(id) {
                assert!(button.pos[0] + button.pos[2] <= x, "overlap {id}");
            }
            assert!(!frame.contains(id));
            assert!(super::checked_action(id, &frame, &view, &mut selection, "").is_none());
        }
    }
}

#[cfg(feature = "mobile-trust-router")]
#[test]
fn reconnect_is_private_only_after_arming_with_at_least_one_trusted_phone() {
    let private = Link {
        port: 49152,
        private_origin: Some("https://mobile.fixture.ts.net:10443"),
    };
    let ready = model(OwnerPhase::Ready);
    assert!(
        !Link {
            private_origin: None,
            ..private
        }
        .reconnect(&ready)
    );
    for phase in [
        OwnerPhase::Off,
        OwnerPhase::Connecting,
        OwnerPhase::Stopping,
        OwnerPhase::Compare,
        OwnerPhase::StopUnknown,
    ] {
        assert!(!private.reconnect(&model(phase)));
    }
    assert!(private.reconnect(&ready));
    let mut sheet = Sheet::new([MIN_W, MIN_H], 16);
    let frame = compose_live(
        &mut sheet,
        &ready,
        &Selection::default(),
        4985,
        Some(private),
        None,
        false,
    );
    let [x, _, w, _] = sheet.work;
    for (index, _) in ready.devices.iter().enumerate() {
        let [left, _, width, _] = sheet.control(PHONE_FIRST + index as u32).unwrap().pos;
        assert!(left + width < x + w - 188);
    }
    assert!(!frame.contains(APPROVE) && !frame.contains(COMPARE));
    let mut empty = ready;
    empty.devices.clear();
    assert!(!private.reconnect(&empty));
}
