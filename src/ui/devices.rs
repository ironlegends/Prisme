//! Page Peinture LED, clavier et lampe à l’écran, et clics des pages Appareils, Disposition et Peinture.
use super::*;
use crate::paint;
mod arrange;
mod outputs;
mod shapes;
pub use arrange::group;
use arrange::{
    ALIGN, Resize, SPREAD, apply_delta, arrange, begin_placement, drag_placement, resize, rotate,
};
#[cfg(test)]
use arrange::{aligned_center, slide};
pub use outputs::outputs;
use outputs::{inspect, zone_label};
#[cfg(test)]
use outputs::{output_keys, output_samples};
use shapes::{
    CELL, MoveKind, Shape, cells, current_zone, extend, hit, primary, project, selected,
    selected_set, selected_shapes, shapes, uv, zone_size,
};
pub use shapes::{Group, Move};

type XY = [f32; 2];

fn sample_index(i: usize, n: usize, reversed: bool) -> usize {
    if reversed { n - 1 - i } else { i }
}

fn sample(v: &View, key: &str, i: usize) -> Option<Color> {
    v.samples.get(key)?.get(i).copied()
}

fn color(v: &View, key: &str, i: usize) -> u32 {
    sample(v, key, i).map_or(0x3a3a3a, rgb)
}

// Géométrie des capuchons en quarts de touche. Les indices restent ceux du rapport USB.
fn keycap(col: i32, row: i32) -> (i32, i32, i32) {
    let left = col * 4;
    match (row, col) {
        (1, 14) | (5, 19) => (left, 8, 1),
        (2, 1) => (left, 6, 1),
        (2, 2..=13) => (left + 2, 4, 1),
        (2, 14) => (left + 2, 6, 1),
        (3, 1) => (left, 7, 1),
        (3, 2..=13) => (left + 3, 4, 1),
        (3, 14) => (left + 3, 5, 1),
        (4, 1) => (left, 9, 1),
        (4, 2..=12) => (left + 5, 4, 1),
        (4, 13) => (left + 5, 7, 1),
        (5, 1..=3) => (4 + (col - 1) * 5, 5, 1),
        (5, 8) => (19, 25, 1),
        (5, 12..=15) => (44 + (col - 12) * 5, 5, 1),
        (2 | 4, 22) => (left, 4, 2),
        _ => (left, 4, 1),
    }
}

mod legends;

pub(super) fn segments(v: &View) -> usize {
    match &v.original_areas {
        Some(areas) => areas.len(),
        None if v.paired.is_some() => 1,
        None => paint::count("govee"),
    }
}

fn lamp_detail(v: &View) -> String {
    if v.paired.is_some() && !v.rope_profile {
        if v.original_areas.is_some() {
            return format!("{} · {}", segments(v), crate::i18n::tr("Moyenne"));
        }
        return "Unie".into();
    }
    format!("{} segments", segments(v))
}

fn point_count(v: &View, key: &str) -> usize {
    if key == "govee" {
        segments(v)
    } else {
        paint::count(key)
    }
}

pub(super) fn settle(d: &mut Desk, v: &View) {
    let count = segments(v);
    if d.studio.segment_count != count {
        d.studio.segment_count = count;
        d.segment = d.segment.min(count.saturating_sub(1));
        if d.key() == "govee" {
            d.studio.point = d.studio.point.min(count.saturating_sub(1));
            d.studio.group = Default::default();
            if matches!(d.drag, Some(Drag::Paint(_) | Drag::Place(_))) {
                d.drag = None;
            }
        }
    }
}

pub(super) fn keys(area: Area, key: &str) -> Vec<Area> {
    grid(area, key, paint::count(key))
}

fn grid([x, y, w, h]: Area, key: &str, n: usize) -> Vec<Area> {
    let (cols, rows, cap) = match (key, n) {
        (_, 0) => return vec![],
        ("keyboard", _) => (23, 6, 52),
        ("govee", 11..) => {
            let cols = ((n as f32 * w as f32 / h.max(1) as f32).sqrt().ceil() as usize).clamp(1, n);
            (cols as i32, n.div_ceil(cols) as i32, 82)
        }
        (_, 21..) => (10, n.div_ceil(10) as i32, 82),
        (_, 11..=20) => (5, n.div_ceil(5) as i32, 82),
        _ => (n as i32, 1, 82),
    };
    let cell = (w / cols).min(h / rows).clamp(1, cap);
    let [x, y] = [x + (w - cols * cell) / 2, y + (h - rows * cell) / 2];
    let gap = match cell {
        25.. => 4,
        11..=24 => 2,
        _ => 1,
    };
    let keyboard = (key == "keyboard").then(paint::keyboard_positions);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let [u, b] = if let Some(p) = keyboard.as_ref().and_then(|positions| positions.get(i)) {
            [
                (p[0] * cols as f32).floor() as i32,
                (p[1] * rows as f32).floor() as i32,
            ]
        } else {
            [i as i32 % cols, i as i32 / cols]
        };
        let (left, span, rows) = if keyboard.is_some() {
            keycap(u, b)
        } else {
            (u * 4, 4, 1)
        };
        out.push([
            x + left * cell / 4 + gap / 2,
            y + b * cell + gap / 2,
            ((left + span) * cell / 4 - left * cell / 4 - gap).max(1),
            (rows * cell - gap).max(1),
        ])
    }
    out
}

const KEYBOARD: u32 = 477;

const ROPE: u32 = 478;

const ROPE_MODES: [LampMode; 3] = [LampMode::Off, LampMode::Zones, LampMode::Solid];

pub fn shortcuts(s: &mut Sheet, [x, y, w, h]: Area, d: &Desk, v: &View) {
    let split = (w * 58 / 100).min(w - 208);
    let mode = if v.mode == Mode::default() {
        d.mode.rope
    } else {
        v.mode.rope
    };
    s.bg = BG;
    s.add(
        KEYBOARD,
        [x, y, split - 5, h],
        "Peindre les LED de BlackWidow V4 X.",
        Kind::Equipment(None),
    )
    .explain("Clique sur une touche pour régler sa couleur dans Peinture LED.");
    s.add(
        ROPE,
        [x + split + 5, y, w - split - 5, h],
        "Segments Govee",
        Kind::Equipment(Some(mode)),
    )
    .explain("Clique sur une section de la Govee pour placer ce segment sur l’écran.")
    .when(v.paired.is_none() || v.original_areas.is_some(), "Unie");
}

fn keyboard_area(w: i32, h: i32) -> Area {
    [13, 39, w - 26, h - 49]
}

fn target_index(v: &View, w: i32, h: i32, id: u32, pt: Pt) -> Option<usize> {
    if !inside([0, 0, w, h], pt) || pt[1] < 34 {
        return None;
    }
    if id == KEYBOARD {
        keys(keyboard_area(w, h), "keyboard")
            .iter()
            .position(|&r| inside(r, pt))
    } else {
        let width = (w - 30).max(1);
        let x = (pt[0] - 15).clamp(0, width - 1);
        Some(((x + 1) as usize * segments(v) - 1) / width as usize)
    }
}

pub fn point_at(v: &View, hwnd: HWND, b: &Widget) -> Option<usize> {
    // Le point vient de la fenêtre de la touche activée. Le clavier reste utilisable sans souris.
    target_index(v, b.pos[2], b.pos[3], b.id, cursor_in(hwnd)?)
}

pub fn equipment(
    dc: HDC,
    b: &Widget,
    mode: Option<LampMode>,
    v: &View,
    active: bool,
    focus: bool,
    over: Option<usize>,
) {
    let [_, _, w, h] = b.pos;
    let (bg, fg) = if active || focus {
        let edge = if focus { INK } else { 0x686868 };
        frame(dc, [0, 0, w, h], 15, 0x181818, edge);
        (0x181818, ACCENT)
    } else {
        rounded(dc, [0, 0, w, h], 15, PANEL);
        (PANEL, SOFT)
    };
    let count = segments(v);
    let zones;
    let (title, detail, glyph) = if mode.is_none() {
        ("BlackWidow V4 X", "112 LED", "\u{E790}")
    } else {
        (
            "Govee",
            if v.paired.is_some() && v.original_areas.is_none() {
                "RGB"
            } else {
                zones = crate::i18n::text(format!("{count} zones"));
                &zones
            },
            "\u{E8A1}",
        )
    };
    label(dc, title, [15, 6, w - 112, 28], 14, 600, INK);
    end(dc, detail, [w - 113, 6, 63, 28], 12, SOFT);
    icon(dc, glyph, [w - 43, 4, 31, 32], 15, fg);
    let Some(mode) = mode else {
        for (i, a) in keys(keyboard_area(w, h), "keyboard")
            .into_iter()
            .enumerate()
        {
            key_color(dc, a, color(v, "keyboard", i), over == Some(i));
        }
        return;
    };
    let samples = v
        .samples
        .get("govee")
        .map(Vec::as_slice)
        .unwrap_or_default();
    let uniform = if mode == LampMode::Solid {
        crate::engine::average(samples.iter())
    } else {
        None
    };
    let tint = |i: usize| {
        uniform
            .or_else(|| samples.get(i).copied())
            .map_or(0x3a3a3a, rgb)
    };
    wave(dc, [15, 36, w - 30, h - 70], count, tint, bg);
    let gap = ((w - 30) / count as i32 - 2).clamp(0, 3);
    for i in 0..count {
        let area = parts([15, h - 22, w - 30, 9], count as i32, i as i32, gap);
        if area[2] < 1 {
            continue;
        }
        key_color(dc, area, tint(i), over == Some(i))
    }
}

fn luminance(color: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes().map(u32::from);
    3 * r + 6 * g + b
}

fn key_label(dc: HDC, area: Area, name: &str, size: i32, weight: i32, ink: u32) {
    if area[2] >= 3 + name.chars().count() as i32 * size * 2 / 3 {
        mid(dc, name, area, size, weight, ink);
    }
}

fn key_color(dc: HDC, a: Area, c: u32, over: bool) {
    if over || luminance(c) < 340 {
        frame(dc, a, 2, c, if over { INK } else { 0x494949 });
    } else {
        rounded(dc, a, 2, c)
    }
}

// La courbe illustre les zones. Le centre et la réglette gardent les couleurs envoyées.
fn wave(dc: HDC, a: Area, count: usize, tint: impl Fn(usize) -> u32, bg: u32) {
    let r = rect(a);
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    if w < 24 || h < 16 {
        return;
    }
    let mut pixels = vec![bg; (w * h) as usize];
    let radius = (scale(4) as f32).clamp(2., h as f32 * 0.2);
    let margin = radius * 1.55;
    let length = (w as f32 - 2. * margin).max(1.);
    let amp = (h as f32 * 0.5 - radius * 1.65).max(1.);
    let turn = std::f32::consts::TAU * 1.25;
    for x in 0..w {
        let t = x as f32 + 0.5 - margin;
        let u = t.clamp(0., length) / length;
        let (s, c) = (turn * u - 1.0).sin_cos();
        let y0 = h as f32 * 0.5 - amp * s;
        let slope = amp * turn * c / length;
        let step = (1. + slope * slope).sqrt().recip();
        let c = tint(((u * count as f32) as usize).min(count - 1));
        let [_, red, green, blue] = c.to_be_bytes();
        let range = 3. * radius / step;
        let first = (y0 - range).max(0.) as i32;
        let last = ((y0 + range).ceil() as i32).min(h);
        for y in first..last {
            let dy = y as f32 + 0.5 - y0;
            let dx = t - u * length;
            let distance = if !(0. ..=length).contains(&t) {
                dx.hypot(dy)
            } else {
                dy.abs() * step
            };
            let alpha = (radius + 0.5 - distance).clamp(0., 1.);
            let halo = (1. - (distance - radius).max(0.) / (2. * radius)).max(0.);
            let glow = 0.21 * halo * halo;
            let rim = (1. - (radius + 0.4 - distance).abs()).max(0.) * 0.18;
            let map = |ch: u8| {
                let surface = bg as u8 as f32;
                let light = (surface + ch as f32 * glow + rim * 150.).min(255.);
                (light + (ch as f32 - light) * alpha).round() as u8
            };
            pixels[(y * w + x) as usize] = rgb([map(red), map(green), map(blue)]);
        }
    }
    blit(dc, a, &pixels, w, h);
}

mod balance;

mod placement;

mod sources;

pub use placement::placement;

fn canvas([x, y, w, h]: Area) -> Area {
    let r = w.min(h * 8 / 5);
    let b = r * 5 / 8;
    [x + (w - r) / 2, y + (h - b) / 2, r, b]
}

mod board;

pub use board::{board, hot_channel};

const ORDER: &str = "Ordre des canaux";

pub fn paint(s: &mut Sheet, d: &Desk, v: &View) {
    let (left, right) = s.stage();
    let [x, y, w, h] = left;
    let k = d.key();
    let n = point_count(v, k);
    let a = &d.look.paint;
    let b = &d.studio;
    let count = format!("{} sur {n} modifiées", a.edited(k, n));
    s.panel([x, y, w, h - 66]);
    s.title([x + 18, y + 10, w - 220, 36], d.selection());
    s.right([x + w - 223, y + 10, 204, 36], count, 14, SOFT);
    s.art([x + 12, y + 55, w - 24, h - 186], Surface::Paint);
    let hint = [x + 18, y + h - 122, w - 38, 22];
    let legend = [x + 18, y + h - 99, w - 38, 22];
    let title = if b.trimming {
        s.meta(hint, "Choisis une LED pour corriger sa couleur.");
        s.meta(legend, "Un point bleu indique une correction individuelle.");
        "Étalonnage"
    } else {
        s.meta(
            hint,
            "Glisse sur plusieurs LED. Maj + clic prélève la couleur calculée.",
        );
        s.meta(
            legend,
            "Un point blanc repère les LED peintes. La gomme rend la main à la scène.",
        );
        "Zone à peindre"
    };
    let led = Value::new(b.point as i32 + 1, 1, n.max(1) as i32, "");
    s.slider(461, [x, y + h - 50, w - 157, 36], "LED", led);
    let button = [x + w - 144, y + h - 50, 144, 36];
    let trim = b.trimming.then(|| a.trim(k, b.point));
    if let Some(p) = trim {
        s.btn(5245, button, "Réinitialiser")
            .when(p != Default::default(), "Réglages d’origine");
    } else {
        let action = state_label(b.erase, "Effacer la LED", "Peindre la LED");
        s.btn(462, button, action);
    }
    let [x, y, w, h] = s.inspector(right, 17);
    let row = |n| [x, y + n, w, 36];
    s.title([x, y, w - 100, 28], title);
    s.quiet(424, [x + w - 100, y - 4, 100, 36], "Disposition");
    s.combo(440, row(36), "Zone", d.selection());
    s.tabs(
        row(86),
        5,
        [
            (453, "Crayon", !b.erase && !b.trimming),
            (454, "Gomme", b.erase && !b.trimming),
            (5240, "Étalonnage", b.trimming),
        ],
    );
    if let Some(p) = trim {
        s.title(row(135), format!("LED {} / {n}", b.point + 1));
        balance::gains(s, row(180), 45, balance::LED, p);
        s.buttons(row(h - 37), 6, [(5246, "Précédent"), (5247, "Suivant")]);
        return;
    }
    for ((id, color), at) in columns(row(133), 7, [(451, b.brush), (452, b.second)]) {
        s.color(id, at, &format!("#{:06X}", rgb(color)), color);
    }
    s.buttons(row(183), 7, [(456, "Remplir"), (455, "Dégradé")])[1]
        .when(n > 1, "Le dégradé nécessite plusieurs points.");
    s.quiet(457, row(227), "Effacer la peinture");
    s.fill([x, y + 275, w, 1], LINE);
    s.toggle(458, row(286), "Inverser le sens", a.reversed(k));
    s.toggle(459, row(327), "Éteindre cette zone", a.off(k));
    let order = paint::ORDERS[a.order(k)];
    s.combo(460, row(370), ORDER, format!("{ORDER}  ·  {order}"));
    s.quiet(476, row(h - 37), "Réinitialiser la zone");
}

// Réserver la légende dans le rendu et dans la zone sensible.
fn palette_keys([x, y, w, h]: Area, key: &str, v: &View) -> Vec<Area> {
    grid([x, y, w, h - 38], key, point_count(v, key))
}

pub fn points(dc: HDC, a: Area, d: &Desk, v: &View) {
    let key = d.key();
    let set = palette_keys(a, key, v);
    let rev = d.look.paint.reversed(key);
    let hover = client_cursor().and_then(|p| set.iter().position(|&r| inside(r, p)));
    let n = set.len();
    let names = (key == "keyboard").then(legends::current);
    for (i, p) in set.into_iter().enumerate() {
        let c = d.look.paint.color(key, i);
        let painted = c.filter(|_| !d.studio.trimming);
        let raw = painted.map_or_else(|| color(v, key, sample_index(i, n, rev)), rgb);
        let trimmed = d.look.paint.trim(key, i) != Default::default();
        let [x, y, w, h] = p;
        let mut edge = 0x666666;
        if i == d.studio.point {
            frame(dc, [x - 2, y - 2, w + 4, h + 4], 6, INK, INK);
            edge = BG;
        }
        if hover == Some(i) {
            edge = ACCENT;
        }
        frame(dc, p, (w / 5).clamp(2, 8), raw, edge);
        if trimmed && w.min(h) >= 9 {
            frame(dc, [x + 2, y + 2, 5, 5], 2, ACCENT, BG);
        }
        if hover.unwrap_or(d.studio.point) == i {
            let [lx, ly, lw, lh] = a;
            let b = [lx + (lw - 225) / 2, ly + lh - 29, 225, 27];
            frame(dc, b, 8, BG, CONTROL_LINE);
            frame(dc, [b[0] + 11, b[1] + 6, 15, 15], 3, raw, SOFT);
            let label = format!("LED {}    ·    #{raw:06X}", i + 1);
            mid(dc, &label, [b[0] + 28, b[1], 180, 27], 14, 600, INK);
        }
        if w.min(h) >= 18
            && let Some(name) = names.as_ref().and_then(|titles| titles.get(i))
            && !name.is_empty()
        {
            let ink = if luminance(raw) > 1380 {
                0x171717
            } else {
                0xe6e6e6
            };
            key_label(dc, p, name, (h / 2).clamp(10, 14), 500, ink);
        }
        if w > 30 && key != "keyboard" {
            rounded(dc, [x + (w - 24) / 2, y + (h - 20) / 2, 24, 20], 5, BG);
            mid(dc, &(i + 1).to_string(), p, 13, 500, INK)
        }
        if c.is_some() && w.min(h) >= 9 {
            frame(dc, [x + w - 9, y + 2, 7, 7], 3, INK, BG)
        }
    }
}

pub fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    match id {
        5220..=5239 => return sources::click(hwnd, d, v, id),
        5204..=5215 => return balance::click(d, v, id),
        890 | 891 => {
            let (offset, opts) = if id == 890 {
                (0, ALIGN)
            } else {
                (ALIGN.len(), SPREAD)
            };
            let Some(i) = native::menu(hwnd, id, opts, None) else {
                return Ok(());
            };
            arrange(d, v, i + offset)?;
            d.note = state_label(
                d.key() == "govee",
                "Segments placés sur la grille 12 × 9. Ctrl + Z pour annuler.",
                "Disposition mise à jour. Ctrl + Z pour annuler.",
            )
            .into();
            actions::apply(d);
        }
        932..=935 | 940..=947 | 950..=957 | 6403..=6414 | 6423..=6434 => {
            balance::edit_selection(d, |d| placement::click(hwnd, d, id));
        }
        840..=847 | 850..=857 => return inspect(hwnd, d, v, id),
        KEYBOARD | ROPE => {
            let (target, page) = if id == KEYBOARD {
                ("keyboard", 15)
            } else {
                ("govee", 2)
            };
            let index = current_sheet()
                .control(id)
                .and_then(|b| target_index(v, b.pos[2], b.pos[3], id, native::DEVICE_POINT.get()?))
                // L’accueil montre les sorties physiques. L’éditeur travaille
                // sur les points logiques, avant inversion du flux.
                .map(|i| sample_index(i, point_count(v, target), d.look.paint.reversed(target)))
                .unwrap_or(0);
            let zone = ZONES
                .iter()
                .position(|&(k, _)| k == target)
                .ok_or("Zone introuvable.")?;
            placement::select(d, zone);
            d.studio.point = index;
            if id == ROPE {
                d.segment = index;
            }
            actions::navigate(d, page);
        }
        473..=475 => {
            let mode = ROPE_MODES[(id - 473) as usize];
            if v.permits_lamp(mode) {
                d.mode.rope = mode;
            }
        }
        11 => {
            let modes: Vec<_> = ROPE_MODES
                .into_iter()
                .filter(|&m| v.permits_lamp(m))
                .collect();
            if let Some(mode) = native::choose(hwnd, id, &modes, d.mode.rope, pages::rope_name) {
                d.mode.rope = mode;
            }
        }
        440 | 441 | 463..=472 => {
            let selection = match id {
                440 => native::menu(
                    hwnd,
                    id,
                    &ZONES.map(|zone| zone_label(v, zone)),
                    Some(d.zone),
                )
                .map(|zone| (zone, d.segment)),
                441 => {
                    let labels: Vec<_> = (0..segments(v))
                        .map(|i| format!("Segment {}", i + 1))
                        .collect();
                    native::menu(hwnd, id, &labels, Some(d.segment)).map(|i| (16, i))
                }
                _ => {
                    let index = placement::first_tab(d) + (id - 463) as usize;
                    (index < segments(v)).then_some((16, index))
                }
            };
            if let Some((zone, segment)) = selection {
                balance::edit_selection(d, |d| {
                    placement::select(d, zone);
                    d.segment = segment;
                });
            }
        }
        448 => d.studio.grid = !d.studio.grid,
        449 => d.studio.snap = !d.studio.snap,
        450 => balance::edit_selection(d, |d| {
            d.studio.solo = !d.studio.solo;
            d.studio.hidden = 0;
            d.studio.group = Default::default();
        }),
        _ => paint_command(hwnd, d, v, id),
    }
    Ok(())
}

fn paint_command(hwnd: HWND, d: &mut Desk, v: &View, id: u32) {
    let key = d.key();
    let n = point_count(v, key);
    let studio = &mut d.studio;
    let paint = &mut d.look.paint;
    match id {
        451 | 452 => {
            if actions::pick_pair(hwnd, id == 451, &mut studio.brush, &mut studio.second) {
                studio.erase = false
            }
            return;
        }
        5240 => {
            studio.trimming = true;
            return;
        }
        5245 if studio.trimming => paint.set_trim(key, studio.point, Default::default()),
        5246 | 5247 if studio.trimming => {
            studio.point = step(studio.point, id == 5247, n);
            return;
        }
        453 | 454 => {
            studio.trimming = false;
            studio.erase = id == 454;
            return;
        }
        455 => paint.gradient(key, n, studio.brush, studio.second),
        456 | 457 => paint.fill(key, n, (id == 456).then_some(studio.brush)),
        458 => paint.set_reversed(key, !paint.reversed(key)),
        459 => paint.set_off(key, !paint.off(key)),
        460 => {
            if let Some(i) = native::menu(hwnd, id, &paint::ORDERS, Some(paint.order(key))) {
                paint.set_order(key, i)
            }
        }
        462 => paint_point(d, d.studio.point),
        476 => paint.reset(key),
        _ => return,
    }
    actions::apply(d);
}

pub fn change(d: &mut Desk, v: &View, id: u32, n: i32) -> Result<(), String> {
    let key = d.key();
    match id {
        5220..=5239 => return sources::change(d, id, n),
        balance::ZONE..=5203 => return balance::change(d, id, n),
        balance::LED..=5244 if d.studio.trimming => return balance::change(d, id, n),
        930 | 931 => {
            let axis = (id - 930) as usize;
            let mut delta = [0.; 2];
            if key == "govee" {
                let a = v
                    .original_areas
                    .as_deref()
                    .ok_or("Aucun segment Govee importé.")?;
                let at = d
                    .look
                    .rope(a)
                    .get(d.segment)
                    .ok_or("Aucun segment Govee importé.")?[axis] as i32;
                delta[axis] = (n - at) as f32 * CELL[axis];
            } else {
                let shape = shapes(d, v)
                    .find(|m| m.zone == selected(d))
                    .ok_or("Zone absente du profil.")?;
                delta[axis] = n as f32 - shape.center[axis];
            }
            apply_delta(d, v, delta)?;
        }
        442 if key != "govee" => rotate(d, v, || n as f32)?,
        443 => resize(d, v, Resize::Width(n))?,
        442 | 444 => resize(d, v, Resize::Height(n))?,
        445..=447 => {
            let targets = if key == "govee" {
                1 << d.zone
            } else {
                selected_set(d).pc() & placement::PC
            };
            for (_, &(k, _)) in ZONES
                .iter()
                .enumerate()
                .filter(|(i, _)| targets & (1 << i) != 0)
            {
                let tone = d.look.calibration.entry(k.into()).or_default();
                match id {
                    445 => tone.hue = n as i16,
                    446 => tone.saturation = n as u8,
                    _ => tone.brightness = n as u8,
                }
            }
        }
        461 => {
            reject_if(
                !(1..=point_count(v, key) as i32).contains(&n),
                "Réglages invalides",
            )?;
            d.studio.point = n as usize - 1;
            return Ok(());
        }
        _ => return Ok(()),
    }
    actions::apply(d);
    Ok(())
}

fn paint_point(d: &mut Desk, i: usize) {
    d.studio.point = i;
    if d.studio.trimming {
        return;
    }
    d.look
        .paint
        .set(d.key(), i, (!d.studio.erase).then_some(d.studio.brush));
}

pub fn pointer(d: &mut Desk, v: &View, s: &Sheet, p: Pt, first: bool) {
    settle(d, v);
    if d.page == 15 {
        if let Some(a) = s.find(Surface::Paint) {
            brush(d, v, a, p, first);
        }
    } else if let Some(a) = s.find(Surface::Placement) {
        if first {
            begin_placement(d, v, a, p);
        } else if let Some(Drag::Place(m)) = d.drag {
            drag_placement(d, v, a, p, m);
        }
    }
}

fn brush(d: &mut Desk, v: &View, a: Area, p: Pt, first: bool) {
    let key = d.key();
    let layout = palette_keys(a, key, v);
    let find = |at| layout.iter().position(|&area| inside(area, at));
    let Some(i) = find(p) else { return };
    if d.studio.trimming {
        d.studio.point = i;
        return;
    }
    if first && unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
        let n = sample_index(i, layout.len(), d.look.paint.reversed(key));
        if let Some(c) = d.look.paint.color(key, i).or_else(|| sample(v, key, n)) {
            d.studio.brush = c;
            d.studio.erase = false;
            d.studio.point = i;
        }
        return;
    }
    if !first && let Some(Drag::Paint(prev)) = d.drag {
        if prev == i {
            return;
        }
        // Interpoler dans l’espace du clavier, sans peindre toute une rangée lors d’un saut vertical.
        let Some(&[x, y, w, h]) = layout.get(prev) else {
            d.drag = None;
            return;
        };
        let [left, top, to_w, to_h] = layout[i];
        let [u, t] = [left + to_w / 2 - w / 2, top + to_h / 2 - h / 2];
        let steps = (x.abs_diff(u).max(y.abs_diff(t))
            / (w.min(h).min(to_w).min(to_h) / 2).max(1) as u32)
            .clamp(1, 128) as i32;
        for n in 1..steps {
            let at = [
                x + w / 2 + (u - x) * n / steps,
                y + h / 2 + (t - y) * n / steps,
            ];
            if let Some(j) = find(at) {
                paint_point(d, j)
            }
        }
    }
    paint_point(d, i);
    d.drag = Some(Drag::Paint(i));
    actions::apply(d);
}

#[cfg(test)]
mod tests;
