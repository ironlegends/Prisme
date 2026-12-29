//! Fenêtre de choix du studio : une liste ou un nuancier, avec un champ Win32 et des boutons accessibles.
use super::*;
use crate::i18n::{self, tr};
mod menu;
mod palette;
use menu::{Menu, draw_menu, screen_diagram};
pub(super) use palette::Hsv;
#[cfg(test)]
use palette::parse;
use palette::{Palette, draw_palette};

pub const CLASS: *const u16 = w!("PrismeStudioPicker");

const EDIT: i32 = 101;

const APPLY: u32 = 1;

const CLOSE: u32 = 2;

const FIRST_ROW: u32 = 10;

const MAX_ROWS: usize = 10;

const FIRST_SWATCH: u32 = 20;

const ORIGINAL: u32 = 30;

const CANCEL: u32 = 31;

const SCREEN_FIRST: u32 = 50;

const ROW: i32 = 36;

const PLANE: Area = [20, 58, 358, 174];

const HUE: Area = [20, 244, 358, 20];

const SWATCHES: [Color; 10] = [
    [255, 86, 106],
    [255, 137, 54],
    [255, 214, 68],
    [151, 235, 74],
    [51, 245, 169],
    [70, 214, 242],
    [75, 105, 255],
    [174, 116, 255],
    [255; 3],
    [0; 3],
];

thread_local! {
    static HOVER:Cell<HWND>=const{Cell::new(null_mut())};
    static OPEN:RefCell<Option<Panel>>=const{RefCell::new(None)};
    static WRITING:Cell<bool>=const{Cell::new(false)};
    static RECENT:RefCell<Vec<Color>>=const{RefCell::new(Vec::new())};
}

#[derive(Clone, Copy)]
enum Answer {
    Item(usize),
    Color(Color),
}

enum Body {
    List(Menu),
    Paint(Palette),
}

struct Panel {
    title: String,
    body: Body,
    dims: Pt,
    answer: Option<Answer>,
}

impl Panel {
    fn valid(&self) -> bool {
        !matches!(&self.body, Body::Paint(c) if !c.valid)
    }
    fn edit(&self) -> Option<Area> {
        match &self.body {
            Body::List(m) => m.search().then_some([94, 51, self.dims[0] - 115, 25]),
            Body::Paint(_) => Some([98, 330, 157, 24]),
        }
    }
    fn buttons(&self) -> Vec<(u32, String, Area)> {
        let [w, h] = self.dims;
        let mut a = vec![(CLOSE, i18n::text("Fermer"), [w - 43, 7, 36, 34])];
        match &self.body {
            Body::List(m) => {
                for (i, &area) in m.diagram.iter().enumerate() {
                    a.push((SCREEN_FIRST + i as u32, m.names[i].clone(), area));
                }
                for (row, i) in m.visible().enumerate() {
                    a.push((
                        FIRST_ROW + row as u32,
                        m.names[i].clone(),
                        [8, m.start() + ROW * row as i32, w - 23, ROW],
                    ));
                }
            }
            Body::Paint(p) => {
                for (i, c) in p.swatches.iter().enumerate() {
                    a.push((
                        FIRST_SWATCH + i as u32,
                        format!("#{:06X}", rgb(*c)),
                        parts([20, 280, 358, 30], 10, i as i32, 6),
                    ));
                }
                a.push((ORIGINAL, i18n::text("Couleur initiale"), [284, 325, 43, 35]));
                a.push((CANCEL, i18n::text("Annuler"), [20, h - 56, 168, 38]));
                a.push((APPLY, i18n::text("Appliquer"), [200, h - 56, 178, 38]));
            }
        }
        a
    }
    fn choose(&mut self, id: u32) -> bool {
        match (&mut self.body, id) {
            (_, CLOSE | CANCEL) => return true,
            (Body::List(m), SCREEN_FIRST..) => self.answer = m.screen(id).map(Answer::Item),
            (Body::List(m), _) => {
                if id >= FIRST_ROW {
                    m.focus = m.row(id);
                }
                self.answer = m.get().map(Answer::Item)
            }
            (Body::Paint(p), APPLY) if p.valid => self.answer = Some(Answer::Color(p.color)),
            (Body::Paint(p), _) => {
                if let Some(c) = p.swatch(id) {
                    p.update(c)
                }
            }
        }
        self.answer.is_some()
    }
}

fn draw(dc: HDC, p: &Panel) {
    let [w, h] = p.dims;
    frame(dc, [0, 0, w + 1, h + 1], 0, PANEL, CONTROL_LINE);
    label(dc, &p.title, [18, 6, w - 65, 35], 16, 620, INK);
    match &p.body {
        Body::List(m) => draw_menu(dc, m, p.dims),
        Body::Paint(c) => draw_palette(dc, c),
    }
}

fn draw_button(item: &DRAWITEMSTRUCT, p: &Panel) {
    let dc = item.hDC;
    let n = item.CtlID;
    let w = logical(item.rcItem.right);
    let h = logical(item.rcItem.bottom);
    let a = [0, 0, w, h];
    let state = Feedback::new(item, HOVER.get() == item.hwndItem);
    let highlighted = state.highlighted();
    let active = state.active();
    block(dc, [-1, -1, w + 3, h + 3], PANEL);
    let edge = if highlighted { INK } else { CONTROL_LINE };
    match (&p.body, n) {
        (_, CLOSE) => {
            if highlighted {
                rounded(dc, a, 8, BOX)
            }
            icon(dc, "\u{E711}", a, 14, INK);
        }
        (Body::List(m), SCREEN_FIRST..) => {
            let Some(i) = m.screen(n) else { return };
            let on = m.selected == Some(i);
            let pointed = highlighted || m.get() == Some(i);
            let (fill, edge, ink) = if on {
                (SELECTED, ACCENT, ACCENT)
            } else if pointed {
                (BOX, INK, INK)
            } else {
                (BG, CONTROL_LINE, INK)
            };
            let screen = [0, 0, w, h - 5];
            frame(dc, screen, 5, fill, edge);
            rounded(dc, [(w - w / 3) / 2, h - 3, w / 3, 3], 1, edge);
            let size = if h < 46 { 15 } else { 21 };
            mid(dc, &(i + 1).to_string(), screen, size, 650, ink);
            if on && w > 80 && h > 40 {
                icon(dc, "\u{E73E}", [w - 29, 3, 25, 24], 13, INK);
            }
        }
        (Body::List(m), FIRST_ROW..SCREEN_FIRST) => {
            let Some(&i) = m.filtered.get(m.row(n)) else {
                return;
            };
            let current = m.get() == Some(i);
            if highlighted || current {
                rounded(dc, inset(a, 1), 8, if active { SELECTED } else { BOX });
            }
            if m.selected == Some(i) {
                icon(dc, "\u{E73E}", [5, 0, 25, h], 13, ACCENT)
            }
            let weight = if current { 600 } else { 450 };
            label(dc, &m.names[i], [34, 0, w - 40, h], 14, weight, INK)
        }
        (Body::List(_), _) => (),
        (Body::Paint(_), APPLY | CANCEL) => {
            let primary = n == APPLY && p.valid();
            let (title, fill, border, ink) = if primary {
                ("Appliquer", if active { SOFT } else { INK }, INK, BG)
            } else if n == APPLY {
                ("Appliquer", BOX, edge, MUTED)
            } else {
                ("Annuler", BOX, edge, INK)
            };
            frame(dc, a, h / 2, fill, border);
            mid(dc, &tr(title), a, 14, 600, ink);
            if primary && state.focus {
                line(dc, [w / 2 - 34, h - 8], [w / 2 + 34, h - 8], 1, BG)
            }
        }
        (Body::Paint(c), _) => {
            let color = c.swatch(n).unwrap_or(c.old);
            frame(dc, a, 8, rgb(color), edge);
            if highlighted {
                pages::outline(dc, pages::corners(inset(a, 3)), 1, BG)
            }
        }
    }
}

fn read<T>(f: impl FnOnce(&Panel) -> T) -> Option<T> {
    OPEN.with(|s| s.try_borrow().ok()?.as_ref().map(f))
}

fn edit<T>(f: impl FnOnce(&mut Panel) -> T) -> Option<T> {
    OPEN.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

fn controls(hwnd: HWND) -> bool {
    let Some((buttons, rows, valid)) = read(|p| {
        let rows = match &p.body {
            Body::List(m) => Some(m.visible().len()),
            Body::Paint(_) => None,
        };
        (p.buttons(), rows, p.valid())
    }) else {
        return false;
    };
    // SAFETY: les commandes restent la propriété du panneau.
    unsafe {
        for row in rows.unwrap_or(MAX_ROWS)..MAX_ROWS {
            let h = GetDlgItem(hwnd, (FIRST_ROW + row as u32) as i32);
            if !h.is_null() {
                ShowWindow(h, SW_HIDE);
            }
        }
        for (id, text, pos) in buttons {
            let mut ctl = GetDlgItem(hwnd, id as i32);
            if ctl.is_null() {
                ctl = native::child(hwnd, id as i32, false, &text, pos, 0);
                if ctl.is_null() {
                    return false;
                }
            } else if rows.is_some() && id >= FIRST_ROW {
                SetWindowTextW(ctl, wide(&text).as_ptr());
            }
            if id == APPLY {
                EnableWindow(ctl, valid.into());
            }
            if IsWindowVisible(ctl) == 0 {
                ShowWindow(ctl, SW_SHOWNA);
            }
            InvalidateRect(ctl, null(), 0);
        }
        InvalidateRect(hwnd, null(), 0);
    }
    true
}

fn display_color(hwnd: HWND) {
    if let Some(Some(c)) = read(|p| match &p.body {
        Body::Paint(c) => Some(c.color),
        Body::List(_) => None,
    }) {
        WRITING.set(true);
        unsafe {
            SetDlgItemTextW(hwnd, EDIT, wide(&format!("#{:06X}", rgb(c))).as_ptr());
        }
        WRITING.set(false);
    }
}

fn choose(hwnd: HWND, id: u32) {
    if edit(|p| p.choose(id)) == Some(true) {
        unsafe {
            DestroyWindow(hwnd);
        }
    } else {
        display_color(hwnd);
        controls(hwnd);
    }
}

fn scroll(hwnd: HWND, move_list: impl FnOnce(&mut Menu)) {
    let moved = edit(|p| {
        let Body::List(m) = &mut p.body else {
            return false;
        };
        let before = (m.top, m.focus);
        move_list(m);
        before != (m.top, m.focus)
    });
    if moved == Some(true) {
        controls(hwnd);
    }
}

enum DragTarget {
    List,
    Color,
}

fn drag(hwnd: HWND, l: LPARAM, first: bool) {
    let pt = message_point(l);
    let Some(Some(target)) = edit(|p| match &mut p.body {
        Body::List(m) => {
            if first {
                let start = m.start();
                m.dragging = pt[0] >= p.dims[0] - 15
                    && (start..=start + m.height()).contains(&pt[1])
                    && m.max_top() > 0;
            }
            if !m.dragging {
                return None;
            }
            m.scroll_bar(pt[1]);
            Some(DragTarget::List)
        }
        Body::Paint(c) => {
            if first {
                c.drag = if inside(inset(PLANE, -4), pt) {
                    1
                } else if inside(inset(HUE, -4), pt) {
                    2
                } else {
                    0
                };
            }
            if c.drag == 0 {
                return None;
            }
            c.drag(c.drag, pt);
            Some(DragTarget::Color)
        }
    }) else {
        return;
    };
    if first {
        unsafe {
            SetCapture(hwnd);
        }
    }
    match target {
        DragTarget::List => {
            controls(hwnd);
        }
        DragTarget::Color => {
            display_color(hwnd);
            unsafe {
                EnableWindow(GetDlgItem(hwnd, APPLY as i32), 1);
                InvalidateRect(hwnd, null(), 0);
            }
        }
    }
}

pub unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: les messages de cette classe s’exécutent uniquement sur le fil du studio.
    unsafe {
        match msg {
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let screen = BeginPaint(hwnd, &mut ps);
                read(|s| {
                    let [w, h] = s.dims.map(scale);
                    buffered(
                        screen,
                        [0, 0, w, h],
                        false,
                        |dc| {
                            draw(dc, s);
                            true
                        },
                        || {},
                    );
                });
                EndPaint(hwnd, &ps);
            }
            WM_PRINTCLIENT if w != 0 => {
                read(|s| draw(w as HDC, s));
            }
            WM_ACTIVATE if w & 0xffff == WA_INACTIVE as usize => {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
            }
            WM_COMMAND if l != 0 && GetDlgItem(hwnd, (w & 0xffff) as i32) == l as HWND => {
                match ((w & 0xffff) as i32, (w >> 16) as u32) {
                    (EDIT, EN_CHANGE) if !WRITING.get() => {
                        let text = actions::edit(hwnd, EDIT);
                        edit(|s| match &mut s.body {
                            Body::Paint(c) => c.typed(&text),
                            Body::List(m) => m.filter(&text),
                        });
                        controls(hwnd);
                    }
                    (id, BN_CLICKED)
                        if id != EDIT
                            && IsWindowVisible(l as HWND) != 0
                            && IsWindowEnabled(l as HWND) != 0 =>
                    {
                        choose(hwnd, id as u32)
                    }
                    _ => (),
                }
            }
            WM_DRAWITEM if l != 0 => {
                read(|s| draw_button(&*(l as *const DRAWITEMSTRUCT), s));
                return 1;
            }
            WM_CTLCOLOREDIT => return edit_colors(w as HDC),
            WM_MOUSEWHEEL => {
                scroll(hwnd, |m| m.wheel(w));
            }
            WM_LBUTTONDOWN => drag(hwnd, l, true),
            WM_MOUSEMOVE if w & 1 != 0 => drag(hwnd, l, false),
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if msg == WM_LBUTTONUP && GetCapture() == hwnd {
                    drag(hwnd, l, false);
                }
                edit(|p| match &mut p.body {
                    Body::Paint(c) => c.drag = 0,
                    Body::List(m) => m.dragging = false,
                });
                if msg == WM_LBUTTONUP && GetCapture() == hwnd {
                    ReleaseCapture();
                }
            }
            WM_SETCURSOR
                if (l & 0xffff) == HTCLIENT as isize
                    && w as HWND != hwnd
                    && GetDlgCtrlID(w as HWND) != EDIT =>
            {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
    }
    0
}

fn key(hwnd: HWND, msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN {
        return false;
    }
    let k = msg.wParam as u16;
    let search = read(|s| matches!(s.body, Body::List(_))).unwrap_or_default();
    // SAFETY: les touches sont limitées au panneau et à ses enfants.
    unsafe {
        let id = GetDlgCtrlID(msg.hwnd);
        let down = |key: u16| GetKeyState(i32::from(key)) < 0;
        match k {
            VK_ESCAPE => {
                DestroyWindow(hwnd);
            }
            VK_RETURN if id > 0 && id != EDIT => choose(hwnd, id as u32),
            VK_RETURN if read(Panel::valid) == Some(true) => choose(hwnd, APPLY),
            VK_RETURN => (),
            VK_TAB => {
                let next = GetNextDlgTabItem(hwnd, GetFocus(), down(VK_SHIFT).into());
                if !next.is_null() {
                    SetFocus(next);
                }
            }
            VK_A if id == EDIT && down(VK_CONTROL) => native::select_all(msg.hwnd),
            _ if search => {
                let delta = match k {
                    VK_UP => -1,
                    VK_DOWN => 1,
                    VK_PRIOR => -(MAX_ROWS as isize),
                    VK_NEXT => MAX_ROWS as isize,
                    VK_HOME | VK_END if id == EDIT && !down(VK_CONTROL) => return false,
                    VK_HOME => isize::MIN,
                    VK_END => isize::MAX,
                    _ => return false,
                };
                let input = GetDlgItem(hwnd, EDIT);
                SetFocus(if input.is_null() { hwnd } else { input });
                scroll(hwnd, |m| m.move_by(delta));
            }
            _ => return false,
        }
    }
    true
}

fn open(owner: HWND, anchor: Option<HWND>, title: String, body: Body, dims: Pt) -> Option<Answer> {
    if OPEN.with_borrow(Option::is_some) {
        return None;
    }
    let panel = Panel {
        title,
        body,
        dims,
        answer: None,
    };
    let [w, h] = dims.map(scale);
    let input = panel.edit();
    // SAFETY: le mini-dialogue reste sur le fil de l’appelant. L’état est retiré à la sortie de sa boucle.
    unsafe {
        let target = anchor.unwrap_or(owner);
        let mut rect0 = RECT::default();
        if GetWindowRect(target, &mut rect0) == 0 {
            return None;
        }
        let a = dpi::owner_work_area(target)?;
        let mid = |u: i32, v: i32, n: i32| u + (v - u - n) / 2;
        let x = if anchor.is_some() {
            rect0.left
        } else {
            mid(rect0.left, rect0.right, w)
        };
        let y = match anchor {
            Some(_) if rect0.bottom + h + 8 <= a.bottom => rect0.bottom + 4,
            Some(_) if rect0.top - h - 8 >= a.top => rect0.top - h - 4,
            _ => mid(rect0.top, rect0.bottom, h),
        };
        let x = x.clamp(a.left + 3, (a.right - w - 3).max(a.left + 3));
        let y = y.clamp(a.top + 3, (a.bottom - h - 3).max(a.top + 3));
        let before = GetFocus();
        let title = wide(&format!("Prisme · {}", panel.title));
        OPEN.set(Some(panel));
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            title.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if hwnd.is_null() {
            OPEN.take();
            return None;
        }
        dark(hwnd);
        DwmSetWindowAttribute(hwnd, 33, &2, 4);
        let field = input.map_or(null_mut(), |a| {
            native::child(hwnd, EDIT, true, "", a, WS_VISIBLE)
        });
        if !field.is_null() {
            native::configure_edit(field, 500, 72);
            display_color(hwnd);
        }
        if (input.is_some() && field.is_null()) || !controls(hwnd) {
            DestroyWindow(hwnd);
            OPEN.take();
            return None;
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        if !field.is_null() {
            SetFocus(field);
            native::select_all(field);
        } else {
            SetFocus(hwnd);
        }
        let mut msg = MSG::default();
        HOVER.set(null_mut());
        while IsWindow(hwnd) != 0 {
            let code = GetMessageW(&mut msg, null_mut(), 0, 0);
            if code <= 0 {
                if code == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if msg.message == WM_MOUSEMOVE {
                let hot = if IsChild(hwnd, msg.hwnd) != 0 && msg.hwnd != field {
                    msg.hwnd
                } else {
                    null_mut()
                };
                redraw_hover(HOVER.replace(hot), hot, |h| IsChild(hwnd, h) != 0);
            }
            if msg.hwnd == hwnd || IsChild(hwnd, msg.hwnd) != 0 {
                if key(hwnd, &msg) {
                    continue;
                }
                if msg.message == WM_MOUSEWHEEL {
                    SendMessageW(hwnd, WM_MOUSEWHEEL, msg.wParam, msg.lParam);
                    continue;
                }
            } else if matches!(
                msg.message,
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_NCLBUTTONDOWN | WM_KEYDOWN
            ) && (msg.hwnd == owner || IsChild(owner, msg.hwnd) != 0)
            {
                DestroyWindow(hwnd);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        HOVER.set(null_mut());
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
        if GetForegroundWindow() == owner
            && !before.is_null()
            && IsChild(owner, before) != 0
            && IsWindowVisible(before) != 0
        {
            SetFocus(before);
        }
    }
    OPEN.take()?.answer
}

pub fn list(
    owner: HWND,
    id: u32,
    items: &[impl AsRef<str>],
    current: Option<usize>,
) -> Option<usize> {
    screen_list(owner, id, items, current, &[])
}

pub(super) fn screen_list(
    owner: HWND,
    id: u32,
    items: &[impl AsRef<str>],
    current: Option<usize>,
    screens: &[Area],
) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let sheet = current_sheet();
    let b = sheet.control(id)?;
    let anchor = unsafe { GetDlgItem(owner, id as i32) };
    if anchor.is_null() {
        return None;
    }
    let title = if b.help.is_empty() { &b.title } else { &b.help }.clone();
    let mut m = Menu::translated(id, items, current);
    let wide = m
        .names
        .iter()
        .map(|s| s.chars().count() as i32 * 8 + 68)
        .max()
        .unwrap_or_default();
    let w = b.pos[2]
        .max(wide)
        .clamp(if screens.is_empty() { 284 } else { 420 }, 625);
    if screens.len() == items.len() {
        m.diagram = screen_diagram(screens, w);
    }
    let h = m.start() + m.height() + if m.search() { 38 } else { 9 };
    match open(owner, Some(anchor), title, Body::List(m), [w, h])? {
        Answer::Item(i) if i < items.len() => Some(i),
        _ => None,
    }
}

pub fn color_dialog(owner: HWND, old: Color) -> Option<Color> {
    let title = i18n::text("Choisir une couleur");
    let paint = Body::Paint(Palette::new(old));
    let Answer::Color(c) = open(owner, None, title, paint, [398, 470])? else {
        return None;
    };
    RECENT.with_borrow_mut(|v| {
        v.retain(|&col| col != c);
        v.insert(0, c);
        v.truncate(5);
    });
    Some(c)
}

#[cfg(test)]
mod tests;
