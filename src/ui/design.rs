//! Couleurs, polices, formes et icônes communes à toutes les pages.
use super::*;
use std::collections::HashMap;

pub const BG: u32 = 0x070c11;
pub const RAIL: u32 = 0x10161e;
pub const PANEL: u32 = 0x151d26;
pub const BOX: u32 = 0x222d39;
pub const SELECTED: u32 = 0x394d5e;
pub const SOFT: u32 = 0xb6cbdd;
pub const MUTED: u32 = 0x9bb2c5;
pub const INK: u32 = 0xf6f9fe;
pub const LINE: u32 = 0x23313e;
pub const CONTROL_LINE: u32 = 0x526c83;
pub const ACCENT: u32 = 0x8dd9ff;
pub const GOLD: u32 = 0xffc377;
pub const DANGER: u32 = 0xff91a2;
pub const SKY: u32 = 0x88eacd;

pub fn color(hex: u32) -> u32 {
    ((hex & 255) << 16) | (hex & 0xff00) | ((hex >> 16) & 255)
}
pub fn rgb(c: Color) -> u32 {
    u32::from_be_bytes([0, c[0], c[1], c[2]])
}
pub fn luma_milli(c: Color) -> u32 {
    let [r, g, b] = c.map(u32::from);
    299 * r + 587 * g + 114 * b
}
pub fn scale(v: i32) -> i32 {
    (v * DPI.get() as i32 + 48).div_euclid(96)
}
pub fn logical(v: i32) -> i32 {
    (v * 96 + DPI.get() as i32 / 2).div_euclid(DPI.get() as i32)
}
pub fn rect([x, y, w, h]: Area) -> RECT {
    RECT {
        left: scale(x),
        top: scale(y),
        right: scale(x + w),
        bottom: scale(y + h),
    }
}
pub fn message_point(l: LPARAM) -> Pt {
    [logical(l as i16 as i32), logical((l >> 16) as i16 as i32)]
}
pub fn edit_colors(dc: HDC) -> LRESULT {
    // SAFETY: le contexte est fourni par WM_CTLCOLOREDIT. Le pinceau appartient au système.
    unsafe {
        SetTextColor(dc, color(INK));
        SetBkColor(dc, color(BOX));
        SetDCBrushColor(dc, color(BOX));
        GetStockObject(DC_BRUSH) as LRESULT
    }
}
#[derive(Clone, Copy)]
pub(super) struct Feedback {
    pub pressed: bool,
    pub hovered: bool,
    pub focus: bool,
}
impl Feedback {
    pub fn new(item: &DRAWITEMSTRUCT, hovered: bool) -> Self {
        Self {
            pressed: item.itemState & ODS_SELECTED != 0,
            hovered,
            focus: item.itemState & ODS_FOCUS != 0,
        }
    }
    pub fn active(self) -> bool {
        self.hovered || self.pressed
    }
    pub fn highlighted(self) -> bool {
        self.active() || self.focus
    }
}

pub fn redraw_hover(old: HWND, now: HWND, belongs: impl Fn(HWND) -> bool) {
    if old != now {
        for ctl in [old, now] {
            if !ctl.is_null() && belongs(ctl) {
                unsafe {
                    InvalidateRect(ctl, null(), 0);
                }
            }
        }
    }
}
pub fn inside([x, y, w, h]: Area, [a, b]: [i32; 2]) -> bool {
    (x..x + w).contains(&a) && (y..y + h).contains(&b)
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn block(dc: HDC, area: Area, c: u32) {
    // SAFETY: le pinceau appartient à ce seul appel et n’est pas sélectionné.
    unsafe {
        let b = CreateSolidBrush(color(c));
        FillRect(dc, &rect(area), b);
        DeleteObject(b);
    }
}
pub fn rounded(dc: HDC, area: Area, r: i32, c: u32) {
    if area[2] < 1 || area[3] < 1 {
        return;
    }
    let edge = rect(area);
    if r >= 4 && corners::rounded_mask(dc, &edge, scale(r), c) {
        return;
    }
    // SAFETY: les objets GDI précédents sont restaurés avant suppression.
    unsafe {
        let b = CreateSolidBrush(color(c));
        let old = SelectObject(dc, b);
        let p = SelectObject(dc, GetStockObject(NULL_PEN));
        RoundRect(
            dc,
            edge.left,
            edge.top,
            edge.right + 1,
            edge.bottom + 1,
            scale(r * 2),
            scale(r * 2),
        );
        SelectObject(dc, p);
        SelectObject(dc, old);
        DeleteObject(b);
    }
}
pub fn frame(dc: HDC, [x, y, w, h]: Area, r: i32, c: u32, border: u32) {
    rounded(dc, [x, y, w, h], r, border);
    rounded(dc, [x + 1, y + 1, w - 2, h - 2], (r - 1).max(0), c);
}
pub fn line(dc: HDC, a: [i32; 2], b: [i32; 2], width: i32, c: u32) {
    // SAFETY: le stylo est restauré avant suppression.
    unsafe {
        let pen = CreatePen(PS_SOLID, scale(width).max(1), color(c));
        let old = SelectObject(dc, pen);
        MoveToEx(dc, scale(a[0]), scale(a[1]), null_mut());
        LineTo(dc, scale(b[0]), scale(b[1]));
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}
type FontCache = HashMap<(i32, i32, bool, u32), HFONT>;
thread_local! {static FONTS:RefCell<FontCache>=RefCell::new(HashMap::new());}
pub fn flush_fonts() {
    corners::release();
    FONTS.with_borrow_mut(|fonts| {
        for (_, font) in fonts.drain() {
            unsafe {
                DeleteObject(font);
            }
        }
    });
}
pub fn font(size: i32, weight: i32, icon: bool) -> HFONT {
    FONTS.with_borrow_mut(|fonts| {
        *fonts
            .entry((size, weight, icon, DPI.get()))
            .or_insert_with(|| {
                // SAFETY: polices partagées sur le fil de fenêtre et libérées à la sortie.
                unsafe {
                    CreateFontW(
                        -scale(size),
                        0,
                        0,
                        0,
                        weight,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        0,
                        0,
                        CLEARTYPE_QUALITY as u32,
                        0,
                        if icon {
                            w!("Segoe Fluent Icons")
                        } else if weight == 600 {
                            w!("Segoe UI Semibold")
                        } else {
                            w!("Segoe UI")
                        },
                    )
                }
            })
    })
}
fn letters(dc: HDC, value: &str, area: Area, f: HFONT, ink: u32, align: u32) {
    let mut r = rect(area);
    let s = wide(value);
    // Windows façonne les lettres arabes. Les unités, chiffres et raccourcis
    // latins restent lisibles, sans inverser les icônes ni le canevas.
    let align = if value
        .chars()
        .any(|c| ('\u{0600}'..='\u{06ff}').contains(&c))
    {
        DT_RTLREADING | if align == DT_LEFT { DT_RIGHT } else { align }
    } else {
        align
    };
    // SAFETY: tampon UTF-16 terminé et valide pendant le dessin.
    unsafe {
        let old = SelectObject(dc, f);
        SetTextColor(dc, color(ink));
        SetBkMode(dc, TRANSPARENT as i32);
        DrawTextW(
            dc,
            s.as_ptr(),
            -1,
            &mut r,
            DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align,
        );
        SelectObject(dc, old);
    }
}
pub fn label(dc: HDC, value: &str, a: Area, size: i32, weight: i32, c: u32) {
    letters(dc, value, a, font(size, weight, false), c, DT_LEFT);
}
pub fn mid(dc: HDC, value: &str, a: Area, size: i32, weight: i32, c: u32) {
    letters(dc, value, a, font(size, weight, false), c, DT_CENTER);
}
pub fn end(dc: HDC, value: &str, a: Area, size: i32, c: u32) {
    letters(dc, value, a, font(size, 600, false), c, DT_RIGHT);
}
pub fn icon(dc: HDC, s: &str, a: Area, size: i32, c: u32) {
    letters(dc, s, a, font(size, 400, true), c, DT_CENTER);
}
#[must_use]
pub(super) fn save_dc(dc: HDC) -> Option<impl Drop> {
    struct Saved(HDC, i32);
    impl Drop for Saved {
        fn drop(&mut self) {
            // SAFETY: le dessin restauré ne garde aucune référence à la région.
            unsafe {
                RestoreDC(self.0, self.1);
            }
        }
    }
    if dc.is_null() {
        return None;
    }
    // SAFETY: le contexte est emprunté le temps du dessin.
    let slot = unsafe { SaveDC(dc) };
    if slot == 0 {
        return None;
    }
    Some(Saved(dc, slot))
}

// SAFETY: la région et le contexte sont locaux au dessin de cette surface.
#[must_use]
pub(super) fn round_clip(dc: HDC, area: Area, diameter: i32) -> Option<impl Drop> {
    let saved = save_dc(dc)?;
    let r = rect(area);
    let d = scale(diameter);
    // SAFETY: la région créée appartient à l’appelant.
    unsafe {
        let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, d, d);
        if region.is_null() {
            return None;
        }
        let selected = ExtSelectClipRgn(dc, region, RGN_AND);
        DeleteObject(region);
        (selected != 0).then_some(saved)
    }
}

pub fn live(dc: HDC, a: Area, v: &View) {
    if v.preview.len() == crate::engine::PIXELS {
        image(dc, a, &v.preview, 160, 100);
    } else {
        let [x, y, w, h] = a;
        rounded(dc, a, 11, PANEL);
        mid(
            dc,
            &crate::i18n::tr(state_label(v.paused, "En pause", "En attente de la source")),
            [x, y + h / 2 - 15, w, 30],
            19,
            600,
            SOFT,
        );
    }
}
// Un seul bitmap pour la fenêtre principale. Chaque dessin garde son propre DC.
struct Frame(HBITMAP, i32, i32);
impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: le DC de dessin a déjà relâché le bitmap.
        if !self.0.is_null() {
            unsafe { DeleteObject(self.0) };
        }
    }
}
thread_local! {
    static FRAME: Cell<Option<Frame>> = const { Cell::new(None) };
    static REVISION: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn discard_frame() {
    REVISION.set(REVISION.get().wrapping_add(1));
    FRAME.set(None);
}

// Coordonnées physiques. Le dessin peut refuser la copie si son contenu n’est plus valide.
pub(super) fn buffered(
    screen: HDC,
    [x, y, w, h]: Area,
    retain: bool,
    draw: impl FnOnce(HDC) -> bool,
    fallback: impl FnOnce(),
) {
    // Retirer le bitmap avant tout rappel. Au plus 8 Mio conservés à 32 bits.
    let revision = REVISION.get();
    let keep = retain && w > 0 && h > 0 && i64::from(w) * i64::from(h) <= 2 * 1024 * 1024;
    let cached = if retain {
        FRAME.take().filter(|f| keep && (f.1, f.2) == (w, h))
    } else {
        None
    };
    if w <= 0 || h <= 0 {
        return;
    }
    // SAFETY: création et sélection locales. La fenêtre peut disparaître pendant draw.
    unsafe {
        let dc = CreateCompatibleDC(screen);
        if dc.is_null() {
            return fallback();
        }
        let frame = cached.unwrap_or_else(|| Frame(CreateCompatibleBitmap(screen, w, h), w, h));
        if frame.0.is_null() {
            DeleteDC(dc);
            return fallback();
        }
        let old = SelectObject(dc, frame.0);
        if old.is_null() {
            DeleteDC(dc);
            return fallback();
        }
        if draw(dc) && (!retain || revision == REVISION.get()) {
            BitBlt(screen, x, y, w, h, dc, 0, 0, SRCCOPY);
        }
        SelectObject(dc, old);
        DeleteDC(dc);
        if keep && revision == REVISION.get() {
            FRAME.set(Some(frame));
        }
    }
}

pub(super) fn dib_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn image(dc: HDC, area: Area, pixels: &[Color], width: i32, height: i32) {
    if pixels.len() != (width * height) as usize {
        return;
    }
    let buf: Vec<u32> = pixels.iter().copied().map(rgb).collect();
    blit(dc, area, &buf, width, height);
}
pub fn blit(dc: HDC, area: Area, buf: &[u32], width: i32, height: i32) {
    bitmap(dc, rect(area), buf, width, height);
}
fn bitmap(dc: HDC, r: RECT, buf: &[u32], width: i32, height: i32) {
    if width <= 0
        || height <= 0
        || width.checked_mul(height).map(|n| n as usize) != Some(buf.len())
        || buf.is_empty()
    {
        return;
    }
    let info = dib_info(width, height);
    // SAFETY: longueur BGRA et dimensions DIB contrôlées ci-dessus.
    unsafe {
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, null_mut());
        StretchDIBits(
            dc,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            0,
            0,
            width,
            height,
            buf.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

#[test]
fn rounded_drawing_restores_the_original_clip_on_exit() {
    assert!(round_clip(null_mut(), [0, 0, 40, 30], 6).is_none());
    // SAFETY: le contexte mémoire et les régions sont réservés à ce test.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let original = CreateRectRgn(4, 4, 90, 80);
        let current = CreateRectRgn(0, 0, 0, 0);
        assert!(!dc.is_null() && !original.is_null() && !current.is_null());
        SelectClipRgn(dc, original);
        {
            let _clip = round_clip(dc, [4, 4, 40, 30], 6).unwrap();
            assert_eq!(GetClipRgn(dc, current), 1);
            assert_eq!(EqualRgn(original, current), 0);
        }
        assert_eq!(GetClipRgn(dc, current), 1);
        let restored = EqualRgn(original, current);
        DeleteObject(current);
        DeleteObject(original);
        DeleteDC(dc);
        assert_ne!(restored, 0);
    }
}
