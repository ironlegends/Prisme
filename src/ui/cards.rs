//! Vignettes des effets, leur animation au survol et les boutons dessinés.
use super::*;

pub fn cover(look: &Look, scene: Scene) -> Vec<Color> {
    let style = look.with_scene(scene);
    let mut pixels = Vec::with_capacity(160 * 72);
    for y in 0..72 {
        for x in 0..160 {
            pixels.push(style.cover_pixel(x as f32 / 159., y as f32 / 71.));
        }
    }
    pixels
}
// Le dessin natif peut être appelé pendant un dialogue et hors de l’emprunt de Desk.
// Ne calculer que les vignettes visibles. Le cache reste borné au catalogue local.
#[derive(Default)]
struct Covers {
    look: Look,
    cache: Vec<Option<Vec<Color>>>,
    preview: Option<Preview>,
}
struct Preview {
    index: usize,
    since: std::time::Instant,
    style: Look,
    pixels: Vec<Color>,
}
impl Covers {
    fn advance(&mut self, index: Option<usize>, now: std::time::Instant, enabled: bool) -> bool {
        let Some(i) = index.filter(|i| enabled && SCENES.get(*i).is_some_and(|s| s.animates()))
        else {
            self.preview = None;
            return false;
        };
        if self.preview.as_ref().is_none_or(|p| p.index != i) {
            // Use only the generator. Do not open a source or apply the scene to a device.
            let mut style = Look::default();
            style.scene = SCENES[i];
            style.first = self.look.first;
            style.second = self.look.second;
            style.vertical = self.look.vertical;
            style.speed = self.look.speed;
            self.preview = Some(Preview {
                index: i,
                since: now,
                style,
                pixels: Vec::new(),
            });
        }
        let Some(p) = &mut self.preview else {
            return false;
        };
        let age = now.saturating_duration_since(p.since);
        if age < std::time::Duration::from_millis(140) {
            return false;
        }
        p.pixels.resize(crate::engine::PIXELS, [0; 3]);
        p.style.draw(age.as_secs_f32(), &mut p.pixels);
        true
    }
    fn pixels(&mut self, i: usize, animated: bool) -> Option<(&[Color], i32)> {
        if animated
            && let Some(p) = &self.preview
            && p.index == i
            && !p.pixels.is_empty()
        {
            return Some((&p.pixels, 100));
        }
        let cell = self.cache.get_mut(i)?;
        Some((cell.get_or_insert_with(|| cover(&self.look, SCENES[i])), 72))
    }
}
fn preview_target(playing: bool, hover: Option<usize>, keyboard: Option<usize>) -> Option<usize> {
    if !playing {
        return None;
    }
    keyboard.or(hover).filter(|&i| i < SCENES.len())
}
pub(super) fn animate(hwnd: HWND, visible: bool, playing: bool) {
    fn id(hwnd: HWND, h: HWND) -> Option<usize> {
        // SAFETY: only examine window handles from this thread and this parent.
        unsafe {
            if h.is_null() || GetParent(h) != hwnd || IsWindowVisible(h) == 0 {
                return None;
            }
            let i = (GetDlgCtrlID(h) as usize).checked_sub(1000)?;
            (i < SCENES.len()).then_some(i)
        }
    }
    let target = if visible && matches!(current_sheet().page, 0 | 1) {
        // A mouse click can retain Win32 focus long after the pointer has left.
        // Only a genuine Tab selection or current hover should keep rendering.
        let keyboard = native::keyboard_hint().and_then(|n| (n as usize).checked_sub(1000));
        preview_target(playing, id(hwnd, TRACK.get()), keyboard)
    } else {
        None
    };
    let enabled = target.is_some() && transitions::enabled();
    let (previous, next, changed) = COVERS.with_borrow_mut(|c| {
        let before = c.preview.as_ref().map(|p| p.index);
        let changed = c.advance(target, std::time::Instant::now(), enabled);
        (before, c.preview.as_ref().map(|p| p.index), changed)
    });
    if !visible {
        return;
    }
    for i in [
        previous.filter(|_| previous != next),
        next.filter(|_| changed),
    ]
    .into_iter()
    .flatten()
    {
        // SAFETY: only invalidate a still-visible child, outside the cache borrow.
        unsafe {
            let h = GetDlgItem(hwnd, 1000 + i as i32);
            if !h.is_null() && IsWindowVisible(h) != 0 {
                InvalidateRect(h, null(), 0);
            }
        }
    }
}
thread_local! {static COVERS:RefCell<Covers>=RefCell::new(Covers::default());}
pub fn release_gallery() {
    COVERS.with_borrow_mut(|c| *c = Covers::default())
}
pub fn prepare_gallery(current: &Look) -> bool {
    COVERS.with_borrow_mut(|state| {
        let look = &state.look;
        let appearance = |l: &Look| (l.first, l.second, l.speed, l.vertical, l.visual);
        if state.cache.len() != SCENES.len() || appearance(look) != appearance(current) {
            state.preview = None;
            state.look = current.clone();
            state.cache = vec![None; SCENES.len()];
            true
        } else {
            false
        }
    })
}

fn cover_image(dc: HDC, i: usize, area: Area, clip: Area, diameter: i32, animated: bool) {
    COVERS.with_borrow_mut(|state| {
        let Some((pixels, height)) = state.pixels(i, animated) else {
            return;
        };
        // SAFETY: la région GDI appartient à ce dessin. On restaure le clip de l’appelant.
        if let Some(_clip) = round_clip(dc, clip, diameter) {
            image(dc, area, pixels, 160, height);
        }
    })
}

pub fn button(item: &DRAWITEMSTRUCT) {
    // Une seule copie vers le contrôle évite une image intermédiaire vide
    // entre le fond et le texte lors des rafraîchissements du tableau.
    let r = item.rcItem;
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    // SAFETY: la surface appartient au contrôle et n'échappe pas à ce callback.
    buffered(
        item.hDC,
        [r.left, r.top, w, h],
        false,
        |dc| {
            draw_button(item, dc);
            true
        },
        || draw_button(item, item.hDC),
    );
}

impl Feedback {
    fn on_active<T>(self, idle: T, active: T) -> T {
        if self.active() { active } else { idle }
    }
    fn edge(self, idle: u32, focused: u32) -> u32 {
        if self.focus { focused } else { idle }
    }
    fn raised(self, idle: u32) -> u32 {
        self.fill(idle, SELECTED, 0x49617a)
    }
    fn fill(self, idle: u32, hover: u32, pressed: u32) -> u32 {
        if self.pressed {
            pressed
        } else if self.hovered {
            hover
        } else {
            idle
        }
    }
    fn action(self, dc: HDC, b: &Widget, ink: u32, weight: i32, t: f32) {
        let [_, _, w, h] = b.pos;
        let filled = self.highlighted() || matches!(b.role, Kind::Button);
        if filled || t > 0. {
            let base = if filled { self.raised(BOX) } else { b.base };
            self.surface(dc, [0, 0, w, h], 7, transitions::shade(base, SELECTED, t));
        }
        let fg = if b.enabled { ink } else { MUTED };
        mid(dc, &b.title, [3, 0, w - 6, h], 14, weight, fg);
    }
    fn primary(self, dc: HDC, b: &Widget) {
        let a = [0, 0, b.pos[2], b.pos[3]];
        let (fill, color) = if b.enabled {
            (self.fill(INK, 0xe1e1e1, 0xb8b8b8), BG)
        } else {
            (BOX, MUTED)
        };
        rounded(dc, a, 7, fill);
        if self.focus {
            frame(dc, inset(a, 3), 5, fill, BG);
        }
        mid(dc, &b.title, a, 14, 650, color);
    }
    fn surface(self, dc: HDC, area: Area, radius: i32, fill: u32) {
        if self.focus {
            frame(dc, area, radius, fill, INK)
        } else {
            rounded(dc, area, radius, fill)
        }
    }
}

fn toggle(dc: HDC, b: &Widget, on: bool) {
    let left = b.pos[2] - 38;
    let top = (b.pos[3] - 18) / 2;
    let t = transitions::intensity(b.id, on);
    let track = transitions::shade(0x676767, INK, t);
    rounded(dc, [left, top, 32, 18], 9, track);
    let knob = [left + 2 + (t * 14.).round() as i32, top + 2, 14, 14];
    rounded(dc, knob, 7, if t >= 0.5 { BG } else { INK });
}

fn navigation(dc: HDC, b: &Widget, g: &str, selected: bool, state: Feedback) {
    let [_, _, w, h] = b.pos;
    let t = transitions::intensity(b.id, selected);
    if t > 0. || state.highlighted() {
        let base = if state.highlighted() {
            0x1c2631
        } else {
            b.base
        };
        let fill = if state.pressed {
            BOX
        } else {
            transitions::shade(base, 0x272e37, t)
        };
        state.surface(dc, [0, 0, w, h], 9, fill);
        let size = (18. * t).round() as i32;
        if size > 1 {
            rounded(dc, [0, (h - size) / 2, 3, size], 1, ACCENT);
        }
    }
    let color = transitions::shade(SOFT, ACCENT, t);
    icon(dc, g, [0, 0, 44.min(w), h], 18, color);
    if w > 60 {
        label(dc, &b.title, [44, 0, w - 46, h], 14, 600, INK)
    }
}

fn range(dc: HDC, b: &Widget, r: Value, state: Feedback, text: u32) {
    let [_, _, w, h] = b.pos;
    let (x, max) = r.track(w);
    let side = max + 12;
    let (y, zone) = if r.stacked {
        state.surface(dc, [0, 0, w, h], 6, BOX);
        label(dc, &b.title, [14, 3, w - 106, h - 27], 15, 450, SOFT);
        (h - 13, [w - 81, 5, 68, (h - 30).min(26)])
    } else {
        (h / 2, [side, (h - 28) / 2, w - side, 28])
    };
    let (track, background) = state.on_active((0x4c6174, RAIL), (0x69839a, SELECTED));
    let fill = (r.current - r.lo) as f32 / (r.hi - r.lo).max(1) as f32;
    let thumb = x + ((max - x) as f32 * fill).round() as i32;
    rounded(dc, [x, y - 2, max - x, 4], 2, track);
    let (bright, rad) = if state.highlighted() {
        (INK, 8)
    } else {
        (SOFT, 6)
    };
    rounded(dc, [x, y - 2, thumb - x, 4], 2, bright);
    rounded(dc, [thumb - rad, y - rad, rad * 2, rad * 2], rad, bright);
    frame(dc, zone, 6, background, state.edge(LINE, INK));
    mid(dc, &r.show(), zone, 13, 600, text);
}
fn action_icon(dc: HDC, b: &Widget, g: &str, state: Feedback, link: bool) {
    let [_, _, w, h] = b.pos;
    if link || state.highlighted() {
        state.surface(dc, [0, 0, w, h], 10, state.raised(b.base));
    }
    let fg = if b.enabled {
        state.on_active(SOFT, INK)
    } else {
        0x737373
    };
    if link {
        icon(dc, g, [4, 0, 31, h], 16, fg);
        label(dc, &b.title, [36, 0, w - 40, h], 14, 550, fg)
    } else {
        let (size, ink) = match b.id {
            16 => (23, INK),
            30 | 31 => (17, INK),
            _ => (17, fg),
        };
        icon(dc, g, [0, 0, w, h], size, ink)
    }
}
fn caption(dc: HDC, b: &Widget, sub: &str, left: i32, width: i32, height: i32, weight: i32) {
    let h = b.pos[3];
    let s = &b.title;
    let y = h / 2 + 1;
    label(dc, s, [left, y - height, width, height], 14, weight, INK);
    label(dc, sub, [left, y, width, 20], 13, 400, SOFT);
}

fn hardware(dc: HDC, b: &Widget, kind: usize, sub: &str, multi: Option<bool>) {
    let [_, _, w, h] = b.pos;
    let s = &b.title;
    let side = (h - 6).min(48);
    let left = side + 16;
    let width = w - left - if multi.is_some() { 23 } else { 4 };
    let art = [5, (h - side) / 2, side, side];
    rounded(dc, art, 7, RAIL);
    hardware_art::product(dc, art, kind, [LINE; 10]);
    if h >= 49 {
        caption(dc, b, sub, left, width, 23, 650);
    } else {
        label(dc, s, [left, 0, width, h], 14, 600, INK);
    }
    if let Some(open) = multi {
        let arrow = if open { "\u{E70E}" } else { "\u{E70D}" };
        icon(dc, arrow, [w - 23, 0, 21, h], 12, SOFT);
    }
}

fn device_card(dc: HDC, b: &Widget, info: &str, samples: [u32; 10], kind: usize, n: usize) {
    let [_, _, w, h] = b.pos;
    let s = &b.title;
    let margin = if h < 190 { 9 } else { 17 };
    let area = [margin, margin, w - 2 * margin, h - 65 - margin];
    hardware_art::product(dc, area, kind, samples);
    if n > 1 {
        let badge = [w - 34, 9, 24, 23];
        frame(dc, badge, 6, RAIL, LINE);
        mid(dc, &n.to_string(), badge, 12, 600, SOFT);
    }
    label(dc, s, [12, h - 56, w - 22, 25], 15, 650, INK);
    let (offset, c) = if info == "En émission" {
        rounded(dc, [13, h - 21, 8, 8], 4, SKY);
        (14, SKY)
    } else {
        (0, SOFT)
    };
    let area = [12 + offset, h - 31, w - 23 - offset, 23];
    label(dc, info, area, 13, 400, c);
}

fn draw_button(item: &DRAWITEMSTRUCT, dc: HDC) {
    let plan = current_sheet();
    let Some(b) = plan.control(item.CtlID) else {
        return;
    };
    let [_, _, w, h] = b.pos;
    let a = [0, 0, w, h];
    let state = Feedback::new(
        item,
        (TRACK.get() == item.hwndItem || b.linked) && b.enabled,
    );
    let active = state.active();
    let highlighted = state.highlighted();
    let focus = state.focus;
    let text = if b.enabled { INK } else { MUTED };
    let (hint, panel, background) = state.on_active((SOFT, PANEL, PANEL), (INK, SELECTED, BOX));
    let line = if state.hovered {
        0x787878
    } else {
        CONTROL_LINE
    };
    let fr = state.edge(line, INK);
    let s = &b.title;
    block(dc, [-1, -1, w + 3, h + 3], b.base);
    let surface = |r, fill| state.surface(dc, a, r, fill);
    let overlay = |radius, on: bool| {
        if on || highlighted {
            surface(radius, state.raised(if on { BOX } else { b.base }));
        }
    };
    let card = |radius, selected: bool, focused, checked, over| {
        let edge = if selected {
            checked
        } else {
            state.on_active(PANEL, over)
        };
        frame(dc, a, radius, background, state.edge(edge, focused));
    };
    let favorite = |on: bool, area, size| {
        let (g, color) = if on {
            ("\u{E735}", INK)
        } else {
            ("\u{E734}", hint)
        };
        icon(dc, g, area, size, color);
    };
    match b.role {
        Kind::Nav(g, selected) => navigation(dc, b, g, selected, state),
        Kind::Hardware(kind, ref sub, selected, multi) => {
            surface(7, state.raised(if selected { BOX } else { PANEL }));
            hardware(dc, b, kind, sub, multi)
        }
        Kind::Hue(r) => pigments::wheel(dc, w, r, active, focus),
        Kind::Pigment(r, tints) => pigments::channel(dc, s, w, h, r, tints, highlighted),
        Kind::Number(r) => {
            surface(6, panel);
            mid(dc, &r.show(), a, 14, 600, text);
        }
        Kind::Range(r) => range(dc, b, r, state, text),
        Kind::Icon(g) => action_icon(dc, b, g, state, false),
        Kind::Link(g) => action_icon(dc, b, g, state, true),
        Kind::Star(on) => {
            overlay(h / 2, false);
            favorite(on, a, 18);
        }
        Kind::Combo => {
            let fill = state.on_active(SELECTED, 0x4a6074);
            frame(dc, a, 6, fill, if highlighted { fr } else { SELECTED });
            let left = if b.id == 406 {
                icon(dc, "\u{E7F4}", [6, 0, 25, h], 15, text);
                35
            } else {
                13
            };
            label(dc, s, [left, 0, w - left - 27, h], 14, 550, text);
            icon(dc, "\u{E70D}", [w - 32, 0, 26, h], 13, hint);
        }
        Kind::Swatch(col) => {
            frame(dc, a, 5, panel, state.edge(BOX, INK));
            let color = rgb(col);
            rounded(dc, [6, (h - 13) / 2, 13, 13], 3, color);
            let hex = format!("#{color:06X}");
            label(dc, &hex, [24, 0, w - 46, h], 13, 550, text);
            icon(dc, "\u{E70F}", [w - 24, 0, 24, h], 13, hint);
        }
        Kind::Color(col) | Kind::Palette(col, _) => {
            frame(dc, a, 9, state.raised(0x272e37), fr);
            let swatch = [10, (h - 20) / 2, 20, 20];
            frame(dc, swatch, 6, rgb(col), 0x747474);
            if matches!(b.role, Kind::Palette(_, true)) {
                let mark = if luma_milli(col) > 144_000 { BG } else { INK };
                icon(dc, "\u{E73E}", swatch, 13, mark);
            }
            label(dc, s, [40, 0, w - 43, h], 14, 550, text);
        }
        Kind::Switch(on) => {
            overlay(8, false);
            label(dc, s, [6, 0, w - 49, h], 14, 450, text);
            toggle(dc, b, on)
        }
        Kind::Row(ref detail, on) => {
            overlay(8, on);
            label(dc, s, [12, 3, w - 46, 24], 14, 600, text);
            label(dc, detail, [12, 26, w - 25, h - 29], 13, 400, SOFT);
            if on {
                icon(dc, "\u{E73E}", [w - 34, 4, 27, 24], 14, INK)
            }
        }
        Kind::Usage(ref row) => {
            let fill = state.raised(if row.on { BOX } else { b.base });
            if row.on || highlighted {
                surface(8, fill);
            }
            instruments::draw_line(
                dc,
                s,
                a,
                row,
                if row.on || highlighted { fill } else { b.base },
            );
        }
        Kind::Player(i, ref sub) => {
            if highlighted {
                surface(7, BOX);
            }
            let side = if w < 174 { 40 } else { 52 };
            let area = [2, (h - side) / 2, side, side];
            cover_image(dc, i, area, area, 14, false);
            caption(dc, b, sub, side + 10, w - side - 13, 24, 600);
        }
        Kind::Quick(i) => {
            let edge = state.edge(state.on_active(PANEL, INK), ACCENT);
            frame(dc, a, 11, panel, edge);
            let area = [2, 2, w - 4, h - 30];
            cover_image(dc, i, area, area, 18, true);
            mid(dc, s, [4, h - 29, w - 8, 28], 13, 600, INK);
        }
        Kind::Tile(i, selected, fav) => {
            card(14, selected, ACCENT, INK, 0x727272);
            let border = if selected || focus { 3 } else { 1 };
            let clip = inset(a, border);
            let area = [border, border, clip[2], h - 40 - border];
            cover_image(dc, i, area, clip, 23, true);
            let offset = if selected {
                icon(dc, "\u{E73E}", [7, h - 40, 24, 40], 13, INK);
                33
            } else {
                13
            };
            label(dc, s, [offset, h - 40, w - offset - 36, 39], 14, 600, INK);
            favorite(fav, [w - 36, h - 39, 30, 38], 16);
        }
        Kind::Primary => state.primary(dc, b),
        Kind::Quiet => state.action(dc, b, hint, 500, 0.),
        Kind::Danger => state.action(dc, b, DANGER, 500, 0.),
        Kind::Button => state.action(dc, b, INK, 500, 0.),
        Kind::Tab(on) => {
            let (ink, weight) = if on { (INK, 650) } else { (hint, 500) };
            state.action(dc, b, ink, weight, transitions::intensity(b.id, on));
        }
        Kind::Profile(ref info, ref pixels, selected) => {
            card(12, selected, INK, ACCENT, CONTROL_LINE);
            let th = (h - 20).clamp(32, 88);
            let tw = (th * 2).min(w / 4);
            image(dc, [12, (h - th) / 2, tw, th], pixels, 40, 20);
            let left = tw + 26;
            label(dc, s, [left, h / 2 - 25, w - left - 49, 25], 16, 600, INK);
            let area = [left, h / 2 + 2, w - left - 38, 23];
            label(dc, info, area, 13, 400, SOFT);
            let (glyph, color) = if selected {
                ("\u{E73E}", ACCENT)
            } else {
                ("\u{E768}", INK)
            };
            icon(dc, glyph, [w - 44, 0, 36, h], 15, color);
        }
        Kind::Device(ref info, samples, kind, n) => {
            surface(11, background);
            device_card(dc, b, info, samples, kind, n);
        }
        Kind::Equipment(mode) => {
            let v = snapshot();
            let over = if state.hovered {
                devices::point_at(&v, item.hwndItem, b)
            } else {
                None
            };
            devices::equipment(dc, b, mode, &v, active, focus, over);
        }
        Kind::Field => {}
    }
}

#[test]
fn paused_gallery_ignores_hover_and_keyboard_until_playback_resumes() {
    assert_eq!(preview_target(false, Some(1), Some(2)), None);
    assert_eq!(preview_target(true, None, None), None);
    assert_eq!(preview_target(true, Some(1), None), Some(1));
    assert_eq!(preview_target(true, Some(1), Some(2)), Some(2));
    assert_eq!(preview_target(true, None, Some(9_000)), None);
}
#[test]
fn one_generated_cover_animates_on_dwell_without_changing_the_scene_or_reading_private_sources() {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let mut state = Covers::default();
    let look = state.look.clone();
    for i in [0, 3, 4, 12, 13, 14, 15] {
        assert!(!state.advance(Some(i), now, true));
        assert!(state.preview.is_none());
    }
    assert!(!state.advance(Some(1), now, true));
    assert!(!state.advance(Some(1), now + Duration::from_millis(60), true));
    assert!(state.advance(Some(1), now + Duration::from_millis(205), true));
    let first = state.preview.as_ref().unwrap().pixels.clone();
    assert_eq!(first.len(), crate::engine::PIXELS);
    assert!(state.advance(Some(1), now + Duration::from_millis(710), true));
    assert_ne!(state.preview.as_ref().unwrap().pixels, first);
    assert!(!state.advance(Some(2), now + Duration::from_millis(720), true));
    assert!(state.preview.as_ref().unwrap().pixels.is_empty());
    state.advance(None, now, false);
    assert!(state.preview.is_none());
    state.advance(Some(1), now, false);
    assert!(state.preview.is_none());
    assert_eq!(look, state.look);
}
