//! Nuancier : teinte, saturation, saisie d’une couleur et couleurs récentes.
use super::*;

#[derive(Clone, Copy, Default)]
pub(in crate::ui) struct Hsv {
    pub(in crate::ui) h: f32,
    pub(in crate::ui) s: f32,
    pub(in crate::ui) v: f32,
}

impl Hsv {
    pub(in crate::ui) fn from(rgb: Color) -> Self {
        let [r, g, b] = rgb.map(|v| v as f32 / 255.);
        let v = r.max(g).max(b);
        let d = v - r.min(g).min(b);
        let h = if d == 0. {
            0.
        } else if v == r {
            ((g - b) / d).rem_euclid(6.)
        } else if v == g {
            (b - r) / d + 2.
        } else {
            (r - g) / d + 4.
        };
        Self {
            h: h / 6.,
            s: if v == 0. { 0. } else { d / v },
            v,
        }
    }

    pub(in crate::ui) fn to_rgb(self) -> Color {
        let Self { h, s, v } = self;
        let c = v * s;
        let n = h.rem_euclid(1.) * 6.;
        let x = c * (1. - (n.rem_euclid(2.) - 1.).abs());
        match n as i32 {
            0 => [c, x, 0.],
            1 => [x, c, 0.],
            2 => [0., c, x],
            3 => [0., x, c],
            4 => [x, 0., c],
            _ => [c, 0., x],
        }
        .map(|a| ((a + v - c) * 255.).round().clamp(0., 255.) as u8)
    }
}

pub(super) fn parse(s: &str) -> Option<Color> {
    let t = s.trim();
    if t.contains(',') {
        let mut it = t.split(',').map(str::trim);
        let mut c = [0; 3];
        for v in &mut c {
            let a = it.next()?;
            if !a.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *v = a.parse().ok()?;
        }
        return it.next().is_none().then_some(c);
    }
    let t = t.strip_prefix('#').unwrap_or(t);
    if t.len() != 6 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(t, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub(super) struct Palette {
    pub(super) old: Color,
    pub(super) color: Color,
    pub(super) valid: bool,
    pub(super) hsv: Hsv,
    pub(super) drag: u8,
    pub(super) swatches: Vec<Color>,
    pub(super) ramp: Vec<Color>,
}

impl Palette {
    pub(super) fn new(old: Color) -> Self {
        let mut swatches = RECENT.with_borrow(Clone::clone);
        for c in SWATCHES {
            if !swatches.contains(&c) {
                swatches.push(c)
            }
        }
        swatches.truncate(SWATCHES.len());
        let mut p = Self {
            old,
            color: old,
            valid: true,
            hsv: Hsv::from(old),
            drag: 0,
            swatches,
            ramp: Vec::new(),
        };
        p.shade();
        p
    }

    pub(super) fn swatch(&self, id: u32) -> Option<Color> {
        if id == ORIGINAL {
            return Some(self.old);
        }
        self.swatches
            .get(id.checked_sub(FIRST_SWATCH)? as usize)
            .copied()
    }

    fn shade(&mut self) {
        let h = self.hsv.h;
        self.ramp.clear();
        self.ramp.extend((0..180 * 88).map(|i| {
            let s = (i % 180) as f32 / 179.;
            let v = 1. - (i / 180) as f32 / 87.;
            Hsv { h, s, v }.to_rgb()
        }));
    }

    pub(super) fn update(&mut self, c: Color) {
        let old = self.hsv.h;
        self.color = c;
        self.valid = true;
        self.hsv = Hsv::from(c);
        if self.hsv.s == 0. {
            self.hsv.h = old;
        }
        if self.hsv.h != old {
            self.shade();
        }
    }

    pub(super) fn typed(&mut self, text: &str) {
        if let Some(c) = parse(text) {
            self.update(c)
        } else {
            self.valid = false
        }
    }

    pub(super) fn drag(&mut self, which: u8, [px, py]: Pt) {
        let rel = |p: i32, o: i32, s: i32| ((p - o) as f32 / (s - 1) as f32).clamp(0., 1.);
        if which == 1 {
            self.hsv.s = rel(px, PLANE[0], PLANE[2]);
            self.hsv.v = 1. - rel(py, PLANE[1], PLANE[3]);
        } else if which == 2 {
            self.hsv.h = rel(px, HUE[0], HUE[2]);
            self.shade();
        }
        self.color = self.hsv.to_rgb();
        self.valid = true;
    }
}

pub(super) fn draw_palette(dc: HDC, c: &Palette) {
    use std::sync::LazyLock;
    static STRIP: LazyLock<Vec<Color>> = LazyLock::new(|| {
        (0..HUE[2])
            .map(|i| {
                let h = i as f32 / (HUE[2] - 1) as f32;
                Hsv { h, s: 1., v: 1. }.to_rgb()
            })
            .collect()
    });
    image(dc, PLANE, &c.ramp, 180, 88);
    image(dc, HUE, &STRIP, HUE[2], 1);
    let marker = |o: i32, len: i32, value: f32| o + ((len - 1) as f32 * value).round() as i32;
    let x = marker(PLANE[0], PLANE[2], c.hsv.s);
    let y = marker(PLANE[1], PLANE[3], 1. - c.hsv.v);
    frame(dc, [x - 8, y - 8, 16, 16], 8, INK, BG);
    rounded(dc, [x - 5, y - 5, 10, 10], 5, rgb(c.color));
    let x = marker(HUE[0], HUE[2], c.hsv.h);
    frame(dc, [x - 4, HUE[1] - 3, 8, HUE[3] + 6], 3, INK, BG);
    frame(
        dc,
        [20, 321, 250, 42],
        9,
        BOX,
        if c.valid { CONTROL_LINE } else { DANGER },
    );
    label(dc, &tr("Hex / RVB"), [31, 321, 68, 42], 13, 500, SOFT);
    frame(dc, [335, 325, 43, 35], 8, rgb(c.color), CONTROL_LINE);
    mid(dc, &tr("Avant"), [284, 364, 43, 22], 12, 450, SOFT);
    mid(dc, &tr("Après"), [335, 364, 43, 22], 12, 450, SOFT);
    let [r, g, b] = c.color;
    let (hint, ink) = if c.valid {
        let green = if i18n::current() == 0 { "V" } else { "G" };
        (format!("R   {r}      {green}   {g}      B   {b}"), SOFT)
    } else {
        (i18n::text("Entre #12ABEF ou 18, 171, 239."), DANGER)
    };
    label(dc, &hint, [20, 368, 254, 30], 14, 500, ink);
}
