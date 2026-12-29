//! Contrôles d’une page : champs, curseurs, boutons et leur placement.
//! Le rendu et le routage de la souris lisent le même plan en unités Windows à 96 ppp.
use super::*;
use crate::i18n::{self, tr};

pub type Pt = [i32; 2];

pub const MIN_W: i32 = 950;

pub const MIN_H: i32 = 696;

pub const WIDTH: i32 = 1344;

pub const HEIGHT: i32 = 836;

pub const GAP: i32 = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value {
    pub current: i32,
    pub lo: i32,
    pub hi: i32,
    pub unit: &'static str,
    pub decimals: u8,
    pub stacked: bool,
}

// Le modèle fournit la valeur courante. La page choisit sa politique d’écriture
// (validation, limitation ou refus) avant d’appeler le setter typé.
pub(super) struct Binding<T> {
    pub id: u32,
    pub title: &'static str,
    pub value: Value,
    pub raw: i32,
    pub write: fn(&mut T, i32),
}

impl<T> Binding<T> {
    pub fn slider<'a>(&self, s: &'a mut Sheet, area: Area) -> &'a mut Widget {
        s.slider(self.id, area, self.title, self.value)
    }
    pub fn fader<'a>(&self, s: &'a mut Sheet, area: Area) -> &'a mut Widget {
        s.fader(self.id, area, self.title, self.value)
    }
}

// Lecture et écriture portent sur le même champ. Conserver la valeur brute pour l’annulation.
macro_rules! bind {
    ($id:literal, $label:expr, $model:ident.$($field:ident).+, $lo:expr, $hi:expr, $unit:literal $(, $decimals:literal)?) => {{
        let raw = $model.$($field).+.into();
        Binding {
            id: $id,
            title: $label,
            raw,
            value: Value::new(raw, $lo, $hi, $unit)$(.precision($decimals))?,
            write: |row, n| row.$($field).+ = n as _,
        }
    }};
}

pub(super) use bind;

impl Value {
    pub fn new(current: i32, lo: i32, hi: i32, unit: &'static str) -> Self {
        Self {
            current: current.clamp(lo, hi),
            lo,
            hi,
            unit,
            decimals: 0,
            stacked: false,
        }
    }
    pub fn precision(mut self, d: u8) -> Self {
        self.decimals = d;
        self
    }
    pub fn number(self) -> String {
        if self.decimals == 0 {
            return self.current.to_string();
        }
        format!(
            "{:.*}",
            self.decimals as usize,
            f64::from(self.current) / 10f64.powi(self.decimals.into())
        )
        .replace('.', i18n::decimal())
    }
    pub fn show(self) -> String {
        if self.unit == " i/s" {
            format!("{} {}", self.number(), tr("i/s"))
        } else {
            format!("{}{}", self.number(), self.unit)
        }
    }
    pub fn parse(self, s: &str) -> Option<i32> {
        let s = s.trim();
        let unit = self.unit.trim();
        let t = s
            .strip_suffix(tr(unit).as_ref())
            .or_else(|| s.strip_suffix(unit))
            .unwrap_or(s)
            .trim()
            .replace(',', ".");
        if t.is_empty()
            || t.chars()
                .any(|c| !c.is_ascii_digit() && c != '-' && c != '.')
        {
            return None;
        }
        let n = t.parse::<f64>().ok()? * 10f64.powi(self.decimals.into());
        if !n.is_finite()
            || (n - n.round()).abs() > 0.000_001
            || n < self.lo as f64
            || n > self.hi as f64
        {
            return None;
        }
        Some(n.round() as i32)
    }
    pub fn track(self, w: i32) -> (i32, i32) {
        if self.stacked {
            return (18, (w - 18).max(19));
        }
        let reserve = if self.decimals > 0 || self.hi > 999 || self.lo < 0 {
            78
        } else {
            66
        };
        (8, (w - reserve - 14).max(9))
    }
    pub fn at(self, x: i32, w: i32) -> i32 {
        let (a, b) = self.track(w);
        self.lo
            + (((x - a).clamp(0, b - a) as f64 / (b - a) as f64) * f64::from(self.hi - self.lo))
                .round() as i32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Button,
    Primary,
    Quiet,
    Danger,
    Tab(bool),
    Switch(bool),
    Combo,
    Color(Color),
    Swatch(Color),
    Palette(Color, bool),
    Icon(&'static str),
    Nav(&'static str, bool),
    Field,
    Number(Value),
    Hardware(usize, String, bool, Option<bool>),
    Range(Value),
    Hue(Value),
    Pigment(Value, [Color; 2]),
    Tile(usize, bool, bool),
    Player(usize, String),
    Quick(usize),
    Equipment(Option<LampMode>),
    Star(bool),
    Link(&'static str),
    Row(String, bool),
    Device(String, [u32; 10], usize, usize),
    Profile(String, Vec<Color>, bool),
    Usage(Box<instruments::Line>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: u32,
    pub title: String,
    pub pos: Area,
    pub role: Kind,
    pub base: u32,
    pub enabled: bool,
    pub help: String,
    pub linked: bool,
}

impl Widget {
    pub fn explain(&mut self, text: impl Into<String>) -> &mut Self {
        self.help = i18n::text(text);
        self
    }
    pub fn when(&mut self, ok: bool, why: &str) -> &mut Self {
        if !ok {
            self.enabled = false;
            self.help = tr(why).into_owned();
        }
        self
    }
    pub fn explain_if(&mut self, show: bool, text: &str) -> &mut Self {
        if show {
            self.explain(text);
        }
        self
    }
    pub fn require(&mut self, check: Result<(), String>) -> &mut Self {
        if let Err(reason) = check {
            self.when(false, &reason);
        }
        self
    }
    pub fn edit(&self) -> bool {
        matches!(self.role, Kind::Field)
    }
    pub fn name(&self) -> String {
        let value = match &self.role {
            Kind::Hardware(_, sub, _, _) => format!("{} · {sub}", self.title),
            Kind::Hue(r) | Kind::Pigment(r, _) => {
                let name = tr(state_label(self.id < 6203, "Couleur A", "Couleur B"));
                format!("{name} · {} · {}", self.title, r.show())
            }
            Kind::Range(r) | Kind::Number(r) => {
                format!("{} · {}", self.title, r.show())
            }
            Kind::Tab(on) | Kind::Switch(on) | Kind::Row(_, on) => {
                let (yes, no) = if matches!(self.role, Kind::Tab(_)) {
                    ("Sélectionné", "Inactif")
                } else {
                    ("Activé", "Désactivé")
                };
                format!("{} · {}", self.title, tr(if *on { yes } else { no }))
            }
            Kind::Profile(detail, _, _) => format!("{} {} · {detail}", tr("Charger"), self.title),
            Kind::Device(detail, ..) => {
                format!("{} · {detail} · {}", self.title, tr("Disposition"))
            }
            Kind::Usage(line) => line.spoken(&self.title),
            Kind::Tile(_, true, _) => format!("{} · {}", self.title, tr("Scène actuelle")),
            Kind::Palette(c, true) => format!(
                "{} · #{:06X} · {}",
                self.title,
                rgb(*c),
                tr("Palette sélectionnée")
            ),
            Kind::Color(c) | Kind::Swatch(c) | Kind::Palette(c, false) => {
                format!("{} · #{:06X}", self.title, rgb(*c))
            }
            _ => self.title.clone(),
        };
        if !self.help.is_empty() && (matches!(self.role, Kind::Combo) || self.id == 959) {
            format!("{} · {}", self.help, value)
        } else {
            value
        }
    }
    pub fn range(&self) -> Option<Value> {
        if let Kind::Range(r) | Kind::Number(r) | Kind::Hue(r) | Kind::Pigment(r, _) = self.role {
            Some(r)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    Live,
    Placement,
    Pack,
    Paint,
    Grade,
    Layers,
    Transfer,
    Fans,
    Chart,
    Sound,
    Mark,
}

#[derive(Clone, Debug)]
pub enum Mark {
    Block(Area, u32, i32),
    Text(Area, String, i32, i32, u32, bool),
    Art(Area, Surface),
}

#[derive(Default)]
pub struct Sheet {
    pub controls: Vec<Widget>,
    pub marks: Vec<Mark>,
    pub page: u8,
    pub bg: u32,
    pub dims: Pt,
    pub work: Area,
    pub status: Area,
}

impl Sheet {
    pub fn new([w, h]: Pt, page: u8) -> Self {
        let rail = if w >= 1150 { 200 } else { 64 };
        let main = matches!(page, 0 | 2);
        let pad = if main {
            12
        } else if w >= 1150 {
            22
        } else {
            16
        };
        let y = if main { 44 } else { 62 };
        // La largeur utile est partagée entre la scène et son inspecteur, avec une gouttière unique.
        Self {
            page,
            bg: BG,
            dims: [w, h],
            work: [rail + pad, y, w - rail - 2 * pad, h - y - 108],
            ..Default::default()
        }
    }
    pub fn centered(&self, limit: i32) -> Area {
        let [left, y, full, h] = self.work;
        let w = full.min(limit);
        [left + (full - w) / 2, y, w, h]
    }
    pub fn workspace(&self) -> (Area, Area) {
        let [x, y, w, h] = self.work;
        let right = if self.dims[0] >= 1650 { 324 } else { 288 };
        ([x, y, w - right - 12, h], [x + w - right, y, right, h])
    }
    pub fn stage(&self) -> (Area, Area) {
        let [x, y, w, h] = self.work;
        let right = (w * 33 / 100).clamp(314, 400);
        ([x, y, w - right - GAP, h], [x + w - right, y, right, h])
    }
    pub fn panel(&mut self, a: Area) {
        self.marks.push(Mark::Block(a, PANEL, 16))
    }
    pub fn inspector(&mut self, a: Area, padding: i32) -> Area {
        self.panel(a);
        self.bg = PANEL;
        inset(a, padding)
    }
    pub fn fill(&mut self, a: Area, c: u32) {
        self.marks.push(Mark::Block(a, c, 0))
    }
    pub fn dot(&mut self, a: Area, c: u32) {
        self.marks.push(Mark::Block(a, c, a[2] / 2))
    }
    pub fn text(&mut self, a: Area, s: impl Into<String>, size: i32, weight: i32, c: u32) {
        self.verbatim(a, i18n::text(s), size, weight, c)
    }
    /// Nom défini par l’utilisateur ou transmis par un appareil.
    pub fn verbatim(&mut self, a: Area, s: impl Into<String>, size: i32, weight: i32, c: u32) {
        self.marks
            .push(Mark::Text(a, s.into(), size, weight, c, false))
    }
    pub fn right(&mut self, a: Area, s: impl Into<String>, size: i32, c: u32) {
        self.marks
            .push(Mark::Text(a, i18n::text(s), size, 600, c, true))
    }
    pub fn title(&mut self, a: Area, s: impl Into<String>) {
        self.text(a, s, 17, 600, INK)
    }
    pub fn hint(&mut self, a: Area, s: impl Into<String>) {
        self.text(a, s, 14, 400, SOFT)
    }
    pub fn meta(&mut self, a: Area, s: impl Into<String>) {
        self.text(a, s, 13, 400, SOFT)
    }
    pub fn art(&mut self, a: Area, kind: Surface) {
        self.marks.push(Mark::Art(a, kind))
    }
    pub fn find(&self, kind: Surface) -> Option<Area> {
        self.marks.iter().find_map(|m| match m {
            Mark::Art(a, k) if *k == kind => Some(*a),
            _ => None,
        })
    }
    pub fn control(&self, id: u32) -> Option<&Widget> {
        self.control_from(0, id)
    }
    pub fn control_from(&self, start: usize, id: u32) -> Option<&Widget> {
        self.controls[start..].iter().find(|w| w.id == id)
    }
    /// The animation and HWND both follow the old control with the same ID.
    pub fn previous(&self, common: usize, i: usize, id: u32) -> Option<&Widget> {
        if i < common {
            self.controls.get(i)
        } else {
            self.control_from(common, id)
        }
    }
    pub fn add(
        &mut self,
        id: u32,
        a: Area,
        title: impl Into<String>,
        mut role: Kind,
    ) -> &mut Widget {
        let title = title.into();
        let title = if id == 880 && i18n::current() != 0 {
            i18n::text("Mode lecture")
        } else if matches!(id, 570..=574) {
            rule_title(&title)
        } else if title == "Corsair et EVGA" && matches!(role, Kind::Device(..)) {
            i18n::text(title)
        } else if literal_value(id) || matches!(role, Kind::Device(..) | Kind::Hardware(..)) {
            title
        } else {
            i18n::text(title)
        };
        match &mut role {
            Kind::Row(s, ..) if matches!(id, 570..=574) => {
                if let Some((state, action)) = s.split_once("   ·   ") {
                    *s = format!("{}   ·   {}", tr(state), tr(action));
                }
            }
            Kind::Device(s, ..)
            | Kind::Hardware(_, s, ..)
            | Kind::Row(s, ..)
            | Kind::Player(_, s)
            | Kind::Profile(s, ..) => {
                *s = i18n::text(std::mem::take(s));
            }
            _ => (),
        }
        self.controls.push_mut(Widget {
            id,
            title,
            pos: a,
            role,
            base: self.bg,
            enabled: true,
            help: String::new(),
            linked: false,
        })
    }
    pub fn buttons<const N: usize>(
        &mut self,
        a: Area,
        gap: i32,
        items: [(u32, &str); N],
    ) -> &mut [Widget] {
        let start = self.controls.len();
        for ((id, title), cell) in columns(a, gap, items) {
            self.btn(id, cell, title);
        }
        &mut self.controls[start..]
    }
    pub fn tabs<const N: usize>(
        &mut self,
        a: Area,
        gap: i32,
        items: [(u32, &str, bool); N],
    ) -> &mut [Widget] {
        let start = self.controls.len();
        for ((id, title, on), cell) in columns(a, gap, items) {
            self.tab(id, cell, title, on);
        }
        &mut self.controls[start..]
    }
    pub fn sliders<const N: usize>(
        &mut self,
        row: impl Fn(i32) -> Area,
        items: [(u32, &str, Value); N],
    ) {
        for (i, (id, title, value)) in items.into_iter().enumerate() {
            self.slider(id, row(i as i32), title, value);
        }
    }
    pub fn btn(&mut self, id: u32, a: Area, s: impl Into<String>) -> &mut Widget {
        self.add(id, a, s, Kind::Button)
    }
    pub fn primary(&mut self, id: u32, a: Area, s: impl Into<String>) -> &mut Widget {
        self.add(id, a, s, Kind::Primary)
    }
    pub fn quiet(&mut self, id: u32, a: Area, s: impl Into<String>) -> &mut Widget {
        self.add(id, a, s, Kind::Quiet)
    }
    pub fn danger(&mut self, id: u32, a: Area, s: impl Into<String>) -> &mut Widget {
        self.add(id, a, s, Kind::Danger)
    }
    pub fn link(
        &mut self,
        id: u32,
        a: Area,
        s: impl Into<String>,
        glyph: &'static str,
    ) -> &mut Widget {
        self.add(id, a, s, Kind::Link(glyph))
    }
    pub fn number(&mut self, id: u32, a: Area, s: impl Into<String>, value: Value) -> &mut Widget {
        self.add(id, a, s, Kind::Number(value))
    }
    pub fn combo(&mut self, id: u32, a: Area, name: &str, value: impl Into<String>) -> &mut Widget {
        self.add(id, a, value, Kind::Combo).explain(name)
    }
    pub fn toggle(&mut self, id: u32, a: Area, s: impl Into<String>, on: bool) -> &mut Widget {
        self.add(id, a, s, Kind::Switch(on))
    }
    pub fn tab(&mut self, id: u32, a: Area, s: impl Into<String>, on: bool) -> &mut Widget {
        self.add(id, a, s, Kind::Tab(on))
    }
    pub fn field(&mut self, id: u32, [x, y, w, h]: Area, name: &str) -> &mut Widget {
        self.marks.push(Mark::Block([x, y, w, h], BOX, 9));
        let (pad, label) = match id {
            207 => (99, "Chercher"),
            206 | 209 => (72, "Nom"),
            _ => (11, ""),
        };
        if !label.is_empty() {
            self.hint([x + 13, y, pad - 22, h], label);
            self.fill([x + pad - 10, y + 9, 1, h - 18], CONTROL_LINE);
        }
        self.add(
            id,
            [x + pad, y + (h - 22) / 2, w - pad - 11, 22],
            name,
            Kind::Field,
        )
    }
    pub fn fader(&mut self, id: u32, a: Area, name: &str, r: Value) -> &mut Widget {
        self.range(id, a, name, Value { stacked: true, ..r })
    }
    pub fn range(&mut self, id: u32, a: Area, name: &str, r: Value) -> &mut Widget {
        self.add(id, a, name, Kind::Range(r))
    }
    pub fn slider(&mut self, id: u32, [x, y, w, h]: Area, name: &str, r: Value) -> &mut Widget {
        let left = if w >= 320 { 116 } else { 99 };
        self.hint([x, y, left - 4, h], name);
        self.range(id, [x + left, y, w - left, h], name, r)
    }
    pub fn color(&mut self, id: u32, a: Area, name: &str, col: Color) -> &mut Widget {
        self.add(id, a, name, Kind::Color(col))
    }
    pub fn ico(&mut self, id: u32, a: Area, name: &str, glyph: &'static str) -> &mut Widget {
        self.add(id, a, name, Kind::Icon(glyph)).explain(name)
    }
}

// Les titres et choix provenant de profils ou de périphériques restent littéraux,
// même lorsqu’un nom personnalisé coïncide exactement avec une commande.
pub fn literal_value(id: u32) -> bool {
    matches!(
        id,
        152 | 155 | 158 | 541 | 544 | 554 | 556 | 590 | 811 | 4100..=4159 | 4200 | 4701..=4703 | 4902 | 6010..=6013 | 6610 | 6620..=6659
    )
}

pub fn rule_title(title: &str) -> String {
    title.split_once(" · ").map_or_else(
        || title.to_string(),
        |(trigger, value)| format!("{} · {value}", tr(trigger)),
    )
}

#[cfg(test)]
fn assert_distinct_controls(sheet: &Sheet, check: impl Fn(&Widget)) {
    for (i, c) in sheet.controls.iter().enumerate() {
        check(c);
        for other in &sheet.controls[..i] {
            assert_ne!(c.id, other.id, "page {}: {c:?} {other:?}", sheet.page);
            assert_separate(c, other, sheet.dims);
        }
    }
}

#[cfg(test)]
fn assert_separate(c: &Widget, other: &Widget, size: Pt) {
    let [x, y, w, h] = c.pos;
    let [l, t, a, b] = other.pos;
    assert!(
        x + w <= l || l + a <= x || y + h <= t || t + b <= y,
        "{size:?}: {c:?} {other:?}"
    );
}

#[cfg(test)]
pub(super) fn assert_no_overlap(sheet: &Sheet, c: &Widget, size: Pt) {
    for other in sheet.controls.iter().filter(|o| o.id != c.id) {
        assert_separate(c, other, size);
    }
}

#[cfg(test)]
pub(super) fn assert_fits(c: &Widget, size: Pt, page: u8) {
    let [x, y, w, h] = c.pos;
    assert!(
        w >= 22 && h >= 22 && x >= 0 && y >= 0 && x + w <= size[0] && y + h <= size[1],
        "page {page} at {size:?}: {c:?}"
    );
}

#[cfg(test)]
pub(super) fn assert_page_geometry(sheet: &Sheet, size: Pt) {
    assert_distinct_controls(sheet, |c| assert_fits(c, size, sheet.page));
}

#[cfg(test)]
pub(super) fn assert_control_geometry(sheet: &Sheet, confined: std::ops::RangeInclusive<u32>) {
    let [left, top, width, height] = sheet.work;
    assert_distinct_controls(sheet, |c| {
        if confined.contains(&c.id) {
            let [x, y, w, h] = c.pos;
            assert!(
                x >= left && x + w <= left + width && y >= top && y + h <= top + height,
                "{c:?}"
            );
        }
    });
}

pub fn columns<T, const N: usize>(
    a: Area,
    gap: i32,
    items: [T; N],
) -> impl Iterator<Item = (T, Area)> {
    items
        .into_iter()
        .enumerate()
        .map(move |(i, t)| (t, parts(a, N as i32, i as i32, gap)))
}

pub fn parts([x, y, w, h]: Area, n: i32, i: i32, gap: i32) -> Area {
    let a = (w + gap) * i / n;
    let b = (w + gap) * (i + 1) / n;
    [x + a, y, b - a - gap, h]
}

pub fn inset([x, y, w, h]: Area, p: i32) -> Area {
    [x + p, y + p, w - p * 2, h - p * 2]
}

pub fn adapt([px, py]: Pt, [x, y, w, h]: Area, [u, v, r, b]: Area) -> Pt {
    [
        u + ((px - x) as f32 * r as f32 / w.max(1) as f32).round() as i32,
        v + ((py - y) as f32 * b as f32 / h.max(1) as f32).round() as i32,
    ]
}

pub const fn state_label(active: bool, on: &'static str, off: &'static str) -> &'static str {
    if active { on } else { off }
}

pub fn pct(n: u8) -> Value {
    Value::new(n.into(), 0, 100, " %")
}

pub fn index_text<T: AsRef<str>>(items: &[T], n: usize) -> String {
    items
        .get(n)
        .map(|s| s.as_ref().to_string())
        .unwrap_or_else(|| "—".into())
}

#[cfg(test)]
mod tests;
