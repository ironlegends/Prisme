//! Contrôles Win32 : création, mise à jour, clavier et molette.
//! Contrôles Win32. Les événements d’un enfant masqué ou d’une ancienne vue sont ignorés.
use super::*;
use windows_sys::Win32::UI::Controls::{
    EM_LIMITTEXT, EM_SETCUEBANNER, EM_SETPASSWORDCHAR, EM_SETSEL,
};
const NUM: i32 = 208;
thread_local! {
    static LAST_DPI:Cell<u32>=const{Cell::new(0)};
    static NUM_ID:Cell<u32>=const{Cell::new(0)};
    static SLIDE:Cell<u32>=const{Cell::new(0)};
    static WHEEL:Cell<(u32, i32)>=const{Cell::new((0, 0))};
    pub(super) static DEVICE_POINT:Cell<Option<Pt>>=const{Cell::new(None)};
    static TAB_HINT:Cell<Option<(u32,Option<Pt>)>>=const{Cell::new(None)};
    static STAR:Cell<u32>=const{Cell::new(0)};
    static BUILDING:Cell<bool>=const{Cell::new(false)};
}
fn screen_cursor() -> Option<Pt> {
    // Les coordonnées client du canevas ne couvrent pas ses contrôles enfants.
    // Un déplacement direct entre deux boutons doit aussi libérer l’aide clavier.
    let mut p = POINT::default();
    (unsafe { GetCursorPos(&mut p) } != 0).then_some([p.x, p.y])
}
pub(super) fn keyboard_hint() -> Option<u32> {
    let (id, pt) = TAB_HINT.get()?;
    if screen_cursor() == pt && unsafe { GetDlgCtrlID(GetFocus()) } as u32 == id {
        Some(id)
    } else {
        TAB_HINT.set(None);
        None
    }
}
fn position(child: HWND, a: Area) {
    place(child, a, SWP_NOZORDER);
}
fn place(child: HWND, a: Area, flags: u32) {
    let r = rect(a);
    unsafe {
        SetWindowPos(
            child,
            HWND_TOP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOACTIVATE | flags,
        );
    }
}
fn comparison_field(id: u32) -> bool {
    match id {
        #[cfg(feature = "mobile-studio-transport")]
        mobile::COMPARE_CODE => true,
        #[cfg(any(
            feature = "mobile-trust-experimental",
            all(test, feature = "mobile-trust-panel-lab")
        ))]
        trust_owner_lab::CODE => true,
        _ => false,
    }
}

pub(super) fn child(hwnd: HWND, id: i32, edit: bool, text: &str, area: Area, extra: u32) -> HWND {
    let (class, style) = if edit {
        (w!("EDIT"), ES_AUTOHSCROLL as u32)
    } else {
        (w!("BUTTON"), BS_OWNERDRAW as u32)
    };
    let r = rect(area);
    let title = (!text.is_empty()).then(|| wide(text));
    // SAFETY: le texte n’est emprunté que pendant la création du contrôle dans la fenêtre parente.
    unsafe {
        CreateWindowExW(
            0,
            class,
            title.as_ref().map_or(w!(""), |v| v.as_ptr()),
            WS_CHILD | WS_TABSTOP | style | extra,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            hwnd,
            id as usize as _,
            GetModuleHandleW(null()),
            null(),
        )
    }
}
pub(super) fn configure_edit(h: HWND, weight: i32, limit: usize) {
    unsafe {
        SendMessageW(h, WM_SETFONT, font(15, weight, false) as usize, 0);
        SendMessageW(h, EM_LIMITTEXT, limit, 0);
    }
}
fn make(hwnd: HWND, id: i32, edit: bool) -> HWND {
    let extra = if edit && id == NUM {
        ES_CENTER as u32
    } else {
        0
    };
    let h = child(hwnd, id, edit, "", [0; 4], extra);
    unsafe {
        if h.is_null() {
            return h;
        }
        if SetWindowSubclass(h, Some(child_proc), id as usize, edit.into()) == 0 {
            DestroyWindow(h);
            return null_mut();
        }
        if edit {
            let comparison = comparison_field(id as u32);
            let limit = match id {
                NUM => 14,
                206 | 209 => 32,
                207 => 64,
                _ if comparison => 6,
                _ => 255,
            };
            configure_edit(h, 400, limit);
            if comparison {
                SendMessageW(h, EM_SETPASSWORDCHAR, b'*' as usize, 0);
            }
        }
        h
    }
}
#[cfg(all(test, feature = "mobile-trust-panel-lab"))]
pub(super) fn owner_lab_control(hwnd: HWND, widget: &Widget) -> HWND {
    let child = make(hwnd, widget.id as i32, widget.edit());
    if !child.is_null() {
        position(child, widget.pos);
        // SAFETY: this child and the text buffers belong to the isolated native test.
        unsafe {
            if widget.edit() {
                set_cue(child, &widget.title);
            } else {
                SetWindowTextW(child, wide(&widget.name()).as_ptr());
            }
            EnableWindow(child, widget.enabled.into());
            ShowWindow(child, SW_SHOWNA);
        }
    }
    child
}
pub fn sync(hwnd: HWND) -> bool {
    if BUILDING.replace(true) {
        return true;
    }
    let ok = sync_controls(hwnd);
    BUILDING.set(false);
    ok
}
fn set_cue(h: HWND, title: &str) {
    unsafe {
        SendMessageW(h, EM_SETCUEBANNER, 1, wide(title).as_ptr() as isize);
    }
}
fn sync_controls(hwnd: HWND) -> bool {
    let mut client = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut client);
    }
    if client.right <= 0 || client.bottom <= 0 {
        return true;
    }
    let size = [
        logical(client.right).max(MIN_W),
        logical(client.bottom).max(MIN_H),
    ];
    let Some((new, changed_covers)) = read_desk(|d| {
        let plan = pages::compose(d, &snapshot(), size);
        // Les images des effets visibles sont créées à la demande et réutilisées dans le lecteur.
        (plan, cards::prepare_gallery(&d.look))
    }) else {
        return true;
    };
    let resized = LAST_DPI.replace(DPI.get()) != DPI.get();
    let new = Rc::new(new);
    let prev = SHEET.replace(Rc::clone(&new));
    // Les identifiants sont uniques dans une page. Tant que leur ordre reste
    // le même, la position suffit pour comparer les deux versions du contrôle.
    let common = prev
        .controls
        .iter()
        .zip(&new.controls)
        .take_while(|(a, b)| a.id == b.id)
        .count();
    transitions::sync(hwnd, &prev, &new.controls, common);
    let mut ok = true;
    // Une mise à jour de texte peut provoquer un dessin synchrone. Le plan a été échangé hors emprunt.
    unsafe {
        let mut ensure = |id, edit| {
            let h = GetDlgItem(hwnd, id);
            if !h.is_null() {
                return h;
            }
            let h = make(hwnd, id, edit);
            ok &= !h.is_null();
            h
        };
        ensure(NUM, true);
        if resized {
            let edit = GetDlgItem(hwnd, NUM);
            SendMessageW(edit, WM_SETFONT, font(15, 400, false) as usize, 0);
        }
        for b in &prev.controls[common..] {
            if new.control_from(common, b.id).is_some() {
                continue;
            }
            let h = GetDlgItem(hwnd, b.id as i32);
            if h.is_null() {
                continue;
            }
            #[cfg(any(
                feature = "mobile-studio-transport",
                feature = "mobile-trust-experimental"
            ))]
            if comparison_field(b.id) || cfg!(feature = "mobile-studio-transport") && b.id == 4948 {
                SetWindowTextW(h, w!(""));
            }
            if GetFocus() == h {
                SetFocus(hwnd);
            }
            ShowWindow(h, SW_HIDE);
        }
        for (i, b) in new.controls.iter().enumerate() {
            let old = prev.previous(common, i, b.id);
            let h = ensure(b.id as i32, b.edit());
            if h.is_null() {
                continue;
            }
            sync_widget(h, b, old, resized, changed_covers);
        }
        if NUM_ID.get() != 0
            && (resized || prev.dims != size || new.control(NUM_ID.get()).is_none())
        {
            NUM_ID.set(0);
            ShowWindow(GetDlgItem(hwnd, NUM), SW_HIDE);
        }
    }
    ok
}
fn sync_widget(h: HWND, b: &Widget, old: Option<&Widget>, resized: bool, changed_covers: bool) {
    // SAFETY: h is the live child for b. No borrowed application state survives a message.
    unsafe {
        if changed_covers && matches!(b.role, Kind::Tile(..) | Kind::Player(..) | Kind::Quick(_)) {
            InvalidateRect(h, null(), 0);
        }
        if !resized && old == Some(b) {
            return;
        }
        if b.edit() {
            SendMessageW(h, WM_SETFONT, font(15, 400, false) as usize, 0);
            if b.id == 207 {
                set_cue(h, &format!("{}…", b.title));
            }
        } else {
            SetWindowTextW(h, wide(&b.name()).as_ptr());
        }
        if resized || old.is_none_or(|o| o.pos != b.pos) {
            position(h, b.pos)
        }
        if old.is_none_or(|o| o.enabled != b.enabled) {
            EnableWindow(h, b.enabled.into());
        }
        if old.is_none() {
            ShowWindow(h, SW_SHOWNA);
        }
        InvalidateRect(h, null(), 0);
    }
}

pub fn changed(hwnd: HWND, id: u32) {
    if id != 207 || MODAL.get() || BUILDING.get() {
        return;
    }
    let value = actions::edit(hwnd, id as i32);
    edit_desk(|d| {
        d.studio.query = value;
        d.gallery = 0;
    });
    refresh(hwnd, true)
}
fn start_number(hwnd: HWND, b: &Widget, r: Value) {
    let [x, y, w, h] = b.pos;
    let zone = if r.stacked {
        [x + w - 81, y + 4, 68, 25]
    } else {
        let left = if matches!(b.role, Kind::Number(_) | Kind::Hue(_)) {
            0
        } else {
            r.track(w).1 + 10
        };
        [x + left, y + (h - 25) / 2, w - left, 25]
    };
    unsafe {
        let edit = GetDlgItem(hwnd, NUM);
        NUM_ID.set(b.id);
        SetWindowTextW(edit, wide(&r.number()).as_ptr());
        place(edit, zone, SWP_SHOWWINDOW);
        SetFocus(edit);
        select_all(edit);
    }
}
fn finish_number(hwnd: HWND, commit: bool, focus: bool) {
    let id = NUM_ID.replace(0);
    if id == 0 {
        return;
    }
    let edit = unsafe { GetDlgItem(hwnd, NUM) };
    let text = actions::edit(hwnd, NUM);
    unsafe {
        ShowWindow(edit, SW_HIDE);
        if focus {
            SetFocus(GetDlgItem(hwnd, id as i32));
        }
    }
    if commit
        && let Some(b) = current_sheet().control(id)
        && let Some(r) = b.range()
    {
        if let Some(n) = r.parse(&text) {
            change(hwnd, id, n, false)
        } else {
            edit_desk(|d| {
                let min = Value { current: r.lo, ..r }.number();
                let max = Value { current: r.hi, ..r }.number();
                d.note = format!(
                    "{} · Valeur hors limites ({min} … {max}). La précédente est conservée.",
                    b.title
                );
            });
            refresh(hwnd, false);
        }
    }
}
fn change(hwnd: HWND, id: u32, n: i32, dragging: bool) {
    if MODAL.get() {
        return;
    }
    let plan = current_sheet();
    let Some(b) = plan.control(id) else { return };
    let Some(r) = b.range() else { return };
    let value = n.clamp(r.lo, r.hi);
    if !b.enabled || value == r.current {
        return;
    }
    let v = snapshot();
    edit_desk(|d| {
        if dragging {
            d.studio.undo.begin(&d.look);
        }
        let before = d.studio.undo.gesture.is_none().then(|| d.look.clone());
        d.note.clear();
        if let Err(e) = fields::change(d, &v, id, value) {
            d.note = e;
        }
        if let Some(old) = before {
            d.studio.undo.push(old, &d.look);
        }
    });
    refresh(hwnd, true);
}
pub fn end_slide(hwnd: HWND) {
    if SLIDE.replace(0) > 0 {
        edit_desk(|d| d.studio.undo.end(&d.look));
        refresh(hwnd, true);
    }
}
fn range_key(hwnd: HWND, b: &Widget, r: Value, key: u16) -> bool {
    let step = range_step();
    let page = ((r.hi - r.lo) / 10).max(1);
    let n = match key {
        VK_LEFT | VK_DOWN => r.current - step,
        VK_RIGHT | VK_UP => r.current + step,
        VK_PRIOR => r.current + page,
        VK_NEXT => r.current - page,
        VK_END => r.hi,
        VK_HOME => r.lo,
        VK_RETURN | VK_SPACE | VK_F2 => {
            start_number(hwnd, b, r);
            return true;
        }
        _ => return false,
    };
    change(hwnd, b.id, n, false);
    true
}
fn down(key: u16) -> bool {
    unsafe { GetKeyState(i32::from(key)) < 0 }
}
fn range_step() -> i32 {
    if down(VK_SHIFT) { 10 } else { 1 }
}
pub(super) fn select_all(edit: HWND) {
    unsafe {
        SendMessageW(edit, EM_SETSEL, 0, -1);
    }
}
fn tab(hwnd: HWND) -> bool {
    let current = unsafe { GetDlgCtrlID(GetFocus()) as u32 };
    let next = SHEET.with_borrow(|s| {
        let mut ids = s.controls.iter().filter(|b| b.enabled).map(|b| b.id);
        let first = ids.clone().next();
        let mut previous = None;
        while let Some(id) = ids.next() {
            if id == current {
                return if down(VK_SHIFT) {
                    previous.or_else(|| ids.next_back()).or(first)
                } else {
                    ids.next().or(first)
                };
            }
            previous = Some(id);
        }
        first
    });
    let Some(id) = next else { return false };
    unsafe {
        SetFocus(GetDlgItem(hwnd, id as i32));
        TAB_HINT.set(Some((id, screen_cursor())));
        InvalidateRect(hwnd, null(), 0);
    }
    true
}
fn edit_key(hwnd: HWND, child: HWND, sheet: &Sheet, id: u32, k: u16, ctrl: bool) -> bool {
    let has = |id| sheet.control(id).is_some();
    let command = match (id, k) {
        (_, VK_A) | (207, VK_F) if ctrl => {
            select_all(child);
            return true;
        }
        (207, VK_ESCAPE) => unsafe {
            SetWindowTextW(child, w!(""));
            return true;
        },
        (207, VK_RETURN) => {
            let Some(tile) = sheet
                .controls
                .iter()
                .find(|b| matches!(b.role, Kind::Tile(..)))
            else {
                return true;
            };
            tile.id
        }
        (205, VK_ESCAPE) if has(569) => 569,
        (205, VK_RETURN) => 114,
        (_, VK_S) if !ctrl => return false,
        (205 | 207, VK_S) => 403,
        (209, VK_ESCAPE) => 479,
        (209, VK_RETURN | VK_S) => 813,
        (206, VK_ESCAPE) if has(593) => 593,
        (206, VK_RETURN | VK_S) if has(592) => 592,
        (206, VK_RETURN | VK_S) => 591,
        _ => return false,
    };
    activate(hwnd, command);
    true
}
fn page_key(hwnd: HWND, sheet: &Sheet, k: u16, ctrl: bool, repeat: bool) -> bool {
    let has = |id| sheet.control(id).is_some();
    let id = match (ctrl, sheet.page, k) {
        (true, _, VK_Z) if !down(VK_SHIFT) => 401,
        (true, _, VK_Z | VK_Y) => 402,
        (true, _, VK_S) => 403,
        (true, 2, VK_A) => 428,
        (true, _, VK_F) => unsafe {
            activate(hwnd, 21);
            let edit = GetDlgItem(hwnd, 207);
            SetFocus(edit);
            select_all(edit);
            return true;
        },
        (true, _, _) => return false,
        (_, 5, VK_1..=VK_4 | VK_NUMPAD1..=VK_NUMPAD4) if !down(VK_MENU) => {
            let first = if k < VK_NUMPAD1 { VK_1 } else { VK_NUMPAD1 };
            edit_desk(|d| {
                if d.drag.is_none() {
                    d.focus_card = usize::from(k - first);
                    d.apps.focus();
                    d.note.clear();
                }
            });
            refresh(hwnd, true);
            return true;
        }
        (_, 2 | 3, VK_F5) => 936,
        (_, 2, VK_DELETE) if !has(209) => 935,
        (_, 2, VK_LEFT) => 76,
        (_, 2, VK_RIGHT) => 79,
        (_, 2, VK_UP) => 77,
        (_, 2, VK_DOWN) => 78,
        (_, 1, VK_NEXT) => 173,
        (_, 1, VK_PRIOR) => 172,
        (_, 2, VK_ESCAPE) if has(209) => 479,
        (_, 2, VK_ESCAPE) => 934,
        (_, 5, VK_ESCAPE) if has(6610) => 6610,
        (_, 5, VK_ESCAPE) if has(6602) => 6602,
        (_, 5, VK_NEXT | VK_PRIOR) if has(6614) => 6613 + u32::from(k == VK_NEXT),
        (_, 5, VK_NEXT | VK_PRIOR) if has(6604) => 6603 + u32::from(k == VK_NEXT),
        (_, 1.., VK_ESCAPE) => 20,
        _ => return false,
    };
    if !repeat || !matches!(id, 935 | 936) {
        activate(hwnd, id);
    }
    true
}
pub fn key(hwnd: HWND, m: &MSG) -> bool {
    if m.message != WM_KEYDOWN || MODAL.get() {
        return false;
    }
    let k = m.wParam as u16;
    let id = if m.hwnd == hwnd {
        0
    } else {
        unsafe { GetDlgCtrlID(m.hwnd) as u32 }
    };
    let ctrl = down(VK_CONTROL);
    if id == NUM as u32 && matches!(k, VK_RETURN | VK_ESCAPE | VK_TAB) {
        finish_number(hwnd, k != VK_ESCAPE, true);
        return k != VK_TAB || tab(hwnd);
    }
    if k == VK_TAB {
        return tab(hwnd);
    }
    let plan = current_sheet();
    let control = plan.control(id);
    if id == NUM as u32 || control.is_some_and(Widget::edit) {
        return edit_key(hwnd, m.hwnd, &plan, id, k, ctrl);
    }
    let target = control.filter(|_| !ctrl);
    if let Some(b) = target
        && let Some(r) = b.range()
        && range_key(hwnd, b, r, k)
    {
        return true;
    }
    match (target.map(|b| &b.role), k) {
        (Some(Kind::Tile(..)), VK_F) => activate(hwnd, id + 1000),
        (Some(_), VK_RETURN) | (Some(Kind::Combo), VK_F4 | VK_DOWN) => activate(hwnd, id),
        _ => return page_key(hwnd, &plan, k, ctrl, m.lParam & (1 << 30) != 0),
    }
    true
}
// Les molettes de précision envoient plusieurs fractions pour un même cran.
pub(super) fn wheel_steps(w: WPARAM, rest: &mut i32) -> i32 {
    let total = *rest + i32::from((w >> 16) as i16);
    *rest = total % WHEEL_DELTA as i32;
    total / WHEEL_DELTA as i32
}

pub fn wheel(hwnd: HWND, w: WPARAM) {
    if MODAL.get() {
        return;
    }
    let steps = |id| {
        let (last, mut rest) = WHEEL.get();
        if id != last {
            rest = 0;
        }
        let n = wheel_steps(w, &mut rest);
        WHEEL.set((id, rest));
        n
    };
    let c = hovered_child(hwnd);
    if !c.is_null()
        && let Some(b) = current_sheet().control(unsafe { GetDlgCtrlID(c) as u32 })
        && let Some(r) = b.range()
    {
        let delta = steps(b.id);
        if delta != 0 {
            change(hwnd, b.id, r.current + delta * range_step(), false);
        }
    } else {
        let sheet = current_sheet();
        let (back, next) = match sheet.page {
            1 => (172, 173),
            5 if sheet.control(6614).is_some() => (6613, 6614),
            5 => (6603, 6604),
            _ => return,
        };
        // Une seule navigation par message, même si Windows regroupe plusieurs crans.
        let delta = steps(next);
        if delta != 0 {
            activate(hwnd, if delta < 0 { next } else { back });
        }
    }
}
unsafe extern "system" fn child_proc(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    edit: usize,
) -> LRESULT {
    // SAFETY: la sous-classe est attachée à un enfant Windows et ne retient pas de pointeur utilisateur.
    unsafe {
        let forward = || DefSubclassProc(h, msg, w, l);
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(h, Some(child_proc), id);
            return forward();
        }
        // Le dessin couvre tout le bouton : l’effacer d’abord ferait clignoter une liste vivante.
        if msg == WM_ERASEBKGND && edit == 0 {
            return 1;
        }
        let hwnd = GetParent(h);
        let id = id as u32;
        if msg == WM_KILLFOCUS && id == NUM as u32 && NUM_ID.get() != 0 {
            finish_number(hwnd, true, false);
        }
        if MODAL.get()
            || BUILDING.get()
            || !matches!(
                msg,
                WM_LBUTTONDOWN
                    | WM_LBUTTONUP
                    | WM_LBUTTONDBLCLK
                    | WM_CAPTURECHANGED
                    | WM_MOUSEMOVE
                    | WM_MOUSEWHEEL
                    | WM_KEYDOWN
                    | WM_SETCURSOR
            )
        {
            return forward();
        }
        let sheet = current_sheet();
        let Some(b) = sheet.control(id).filter(|b| b.enabled) else {
            return forward();
        };
        let release = || {
            if GetCapture() == h {
                ReleaseCapture();
            }
        };
        let [x, y] = message_point(l);
        let [_, _, width, height] = b.pos;
        let hue = matches!(b.role, Kind::Hue(_));
        let value = |r: Value| {
            if hue {
                pigments::angle(x, y, width)
            } else {
                Some(r.at(x, width))
            }
        };
        let star = || inside([width - 42, height - 42, 42, 42], [x, y]);
        match (msg, b.range(), &b.role) {
            (WM_MOUSEWHEEL, _, _) if !b.edit() => wheel(hwnd, w),
            (WM_SETCURSOR, _, _) if !b.edit() => {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            (WM_LBUTTONUP, _, Kind::Equipment(_)) => {
                let previous = DEVICE_POINT.replace(Some([x, y]));
                let result = forward();
                DEVICE_POINT.set(previous);
                return result;
            }
            (WM_LBUTTONDOWN | WM_LBUTTONDBLCLK, Some(r), _) => {
                SetFocus(h);
                let title = !hue && r.stacked && y < height - 23;
                if title && x < width - 86 {
                    return 0;
                }
                let number =
                    title || matches!(b.role, Kind::Number(_)) || !hue && x >= r.track(width).1 + 7;
                if !number && let Some(n) = value(r) {
                    SetCapture(h);
                    SLIDE.set(id);
                    change(hwnd, id, n, true);
                } else {
                    start_number(hwnd, b, r);
                }
            }
            (WM_MOUSEMOVE | WM_LBUTTONUP, Some(r), _) if SLIDE.get() == id => {
                if let Some(n) = value(r) {
                    change(hwnd, id, n, true);
                }
                if msg == WM_LBUTTONUP {
                    end_slide(hwnd);
                    release();
                }
            }
            (WM_KEYDOWN, Some(r), _) if range_key(hwnd, b, r, w as u16) => {}
            (WM_LBUTTONDOWN, _, Kind::Tile(..)) if star() => {
                SetFocus(h);
                SetCapture(h);
                STAR.set(id);
            }
            (WM_LBUTTONUP, _, Kind::Tile(..)) if STAR.get() == id => {
                STAR.set(0);
                release();
                if star() {
                    activate(hwnd, id + 1000)
                }
            }
            (WM_CAPTURECHANGED, Some(_), _) if SLIDE.get() == id => {
                end_slide(hwnd);
                return forward();
            }
            (WM_CAPTURECHANGED, _, Kind::Tile(..)) if STAR.get() == id => {
                STAR.set(0);
                return forward();
            }
            _ => return forward(),
        }
        0
    }
}
pub(super) use picker::list as menu;

pub(super) fn choose<T: Copy + PartialEq, S: AsRef<str>>(
    hwnd: HWND,
    id: u32,
    choices: &[T],
    current: T,
    label: impl Fn(T) -> S,
) -> Option<T> {
    let selected = choices.iter().position(|&v| v == current);
    let labels: Vec<_> = choices.iter().map(|&v| label(v)).collect();
    menu(hwnd, id, &labels, selected).map(|i| choices[i])
}

pub(super) fn choose_pair<T: Copy + PartialEq, S: AsRef<str>>(
    hwnd: HWND,
    id: u32,
    items: &[(T, S)],
    current: T,
) -> Option<T> {
    let names: Vec<_> = items.iter().map(|(_, name)| name.as_ref()).collect();
    let selected = items.iter().position(|(value, _)| *value == current);
    menu(hwnd, id, &names, selected).map(|i| items[i].0)
}

pub(super) fn choose_index(
    hwnd: HWND,
    id: u32,
    labels: &[impl AsRef<str>],
    current: u8,
) -> Option<u8> {
    menu(hwnd, id, labels, Some(current.into())).map(|i| i as u8)
}
