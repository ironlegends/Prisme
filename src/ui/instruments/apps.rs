//! Qui utilise le PC : la liste à côté de la courbe, le tableau complet et le détail.
//! Lecture seule : rien ici ne ferme ni ne modifie une application.
use super::*;
use crate::monitor::{
    Metrics,
    apps::{App, Kind as Group, Measure, Reading},
};
use std::cell::Cell;
use std::sync::Arc;

mod detail;
mod row;
pub(in crate::ui) use row::{Line, draw};

#[derive(Default)]
pub struct Panel {
    /// Le tableau complet prend la place de la courbe.
    full: bool,
    app: Option<u32>,
    process: Option<u32>,
    /// Dans le détail : ses processus plutôt que son origine.
    members: bool,
    sort: usize,
    group: Option<Group>,
    page: Cell<usize>,
    member_page: Cell<usize>,
    /// L’instant figé garde son relevé, même quand il quitte la courbe.
    pin: Option<Metrics>,
}
impl Panel {
    pub(super) fn full(&self) -> bool {
        self.full
    }
    /// Le détail et le tableau ont besoin de hauteur : les cartes se resserrent sur un petit écran.
    pub(super) fn tall(&self) -> bool {
        self.full || self.app.is_some()
    }
    /// Une autre carte montre sa propre mesure, avec sa courbe.
    pub(in crate::ui) fn focus(&mut self) {
        (self.full, self.app, self.process) = (false, None, None);
        self.page.set(0);
    }
    pub(in crate::ui) fn release(&mut self) {
        self.pin = None;
    }
    pub(super) fn hold(&mut self, sample: &Metrics) {
        self.pin = Some(sample.clone());
    }
    pub(super) fn held(&self) -> Option<u64> {
        self.pin.as_ref()?.sampled_at
    }
}

const TITLES: [(&str, &str); 5] = [
    ("Processeur", "Processeur"),
    ("Mémoire", "Mémoire"),
    ("GPU", "GPU"),
    ("Mémoire vidéo", "Mémoire vidéo"),
    ("Lecture et écriture", "Lect. et écr."),
];
const GROUPS: [(&str, Option<Group>); 4] = [
    ("Tout", None),
    ("Ouvertes", Some(Group::Open)),
    ("Arrière-plan", Some(Group::Background)),
    ("Windows", Some(Group::Windows)),
];
const ROW: i32 = 37;

/// La mesure à répartir pour une carte. Une température ou une fréquence n’appartient à personne :
/// on montre alors qui fait travailler la puce.
fn measure(metric: Metric) -> (Measure, Option<[&'static str; 2]>) {
    const HEAT: &str = "Windows ne donne pas la température par application.";
    const OTHER: &str = "Windows ne donne pas cette mesure par application.";
    const GPU: &str = "Voici qui fait travailler le GPU.";
    const CPU: &str = "Voici qui fait travailler le processeur.";
    match metric {
        Metric::Cpu | Metric::PrismeCpu => (Measure::Cpu, None),
        Metric::Ram | Metric::PrismeRam => (Measure::Ram, None),
        Metric::Gpu => (Measure::Gpu, None),
        Metric::Vram => (Measure::Vram, None),
        Metric::Temperature => (Measure::Gpu, Some([HEAT, GPU])),
        Metric::CpuTemperature => (Measure::Cpu, Some([HEAT, CPU])),
        Metric::Power
        | Metric::Fans
        | Metric::GpuClock
        | Metric::MemoryClock
        | Metric::MemoryLoad => (Measure::Gpu, Some([OTHER, GPU])),
        Metric::CpuRpm | Metric::CaseRpm | Metric::PumpRpm => (Measure::Cpu, Some([OTHER, CPU])),
    }
}

fn one_decimal(v: f64) -> String {
    if v > 0. && v < 9.95 {
        format!("{v:.1}").replace('.', decimal())
    } else {
        format!("{v:.0}")
    }
}
fn memory(mib: f64) -> String {
    if mib >= 1000. {
        format!("{:.1} {}", mib / 1024., tr("Gio")).replace('.', decimal())
    } else {
        format!("{} {}", one_decimal(mib), tr("Mio"))
    }
}
pub(super) fn value(measure: Measure, v: Option<u32>) -> String {
    let Some(v) = v.map(f64::from) else {
        return "—".into();
    };
    match measure {
        Measure::Cpu | Measure::Gpu => format!("{} %", one_decimal(v / 10.)),
        Measure::Ram => memory(v / 1024.),
        // Windows compte plusieurs fois les images partagées entre applications.
        Measure::Vram if v >= 1024. => format!("≈ {}", memory(v / 1024.)),
        Measure::Vram => memory(0.),
        Measure::Io => format!("{} {}/s", one_decimal((v / 102.4).round() / 10.), tr("Mio")),
    }
}
/// Longueur de la barre : la part du processeur, de la mémoire du PC ou de la carte.
fn share(measure: Measure, v: Option<u32>, m: &Metrics) -> f32 {
    let v = v.unwrap_or(0) as f32;
    let whole = match measure {
        Measure::Cpu | Measure::Gpu => 1000.,
        Measure::Ram => m.total_mib.unwrap_or(0) as f32 * 1024.,
        Measure::Vram => m.vram_total_mib.unwrap_or(0) as f32 * 1024.,
        Measure::Io => 60. * 1024.,
    };
    if whole > 0. { (v / whole).min(1.) } else { 0. }
}
fn total(measure: Measure, m: &Metrics, r: &Reading) -> String {
    let part = |used: Option<u64>, whole: Option<u64>| {
        used.zip(whole).map(|(u, w)| {
            if w < 1000 {
                format!("{u} / {w} {}", tr("Mio"))
            } else {
                format!("{:.1} / {}", u as f64 / 1024., memory(w as f64)).replace('.', decimal())
            }
        })
    };
    match measure {
        Measure::Cpu => m.cpu_pct.map(|v| format!("{v} %")),
        Measure::Gpu => m.gpu_pct.map(|v| format!("{v} %")),
        Measure::Ram => part(m.used_mib, m.total_mib),
        Measure::Vram => part(m.vram_used_mib, m.vram_total_mib),
        Measure::Io => r
            .total(measure)
            .map(|v| value(measure, Some(v.min(u32::MAX.into()) as u32))),
    }
    .unwrap_or_else(|| "—".into())
}
pub(in crate::ui) fn name(app: &App) -> String {
    if app.main.pid == 4 {
        crate::i18n::text("Système (noyau de Windows)")
    } else {
        app.name.to_string()
    }
}
fn publisher(app: &App) -> String {
    let p = &app.main.file.publisher;
    if p.is_empty() {
        crate::i18n::text("Éditeur non indiqué")
    } else {
        p.clone()
    }
}

/// Le nom à mettre sur une carte ou sur un point de la courbe.
pub(super) fn busiest(m: &Metrics, metric: Metric, count: usize) -> Vec<(String, String)> {
    let measure = measure(metric).0;
    let Some(r) = &m.apps else { return vec![] };
    r.ranked(measure, None)
        .into_iter()
        .take(count)
        .map(|a| (a, a.uses[measure as usize]))
        .filter(|(_, v)| v.is_some_and(|v| v > 0))
        .map(|(a, v)| (name(a), value(measure, v)))
        .collect()
}

/// La courbe à gauche, « Qui l’utilise » à droite.
pub(super) fn split([x, y, w, h]: Area) -> (Area, Area) {
    let right = (w * 42 / 100).clamp(330, 520);
    ([x, y, w - right, h], [x + w - right, y, right, h])
}
fn moment(d: &Desk) -> Option<&Metrics> {
    d.apps
        .pin
        .as_ref()
        .or_else(|| archive::latest(d, archive::now()))
}
fn when(p: &Panel) -> String {
    match p.held() {
        None => "En direct".into(),
        Some(t) => format!("Figé, il y a {} s", archive::now().saturating_sub(t)),
    }
}
fn hold_button(s: &mut Sheet, p: &Panel, a: Area) {
    s.quiet(6600, a, state_label(p.pin.is_some(), "Direct", "Figer"));
}

pub(super) fn compose(s: &mut Sheet, d: &Desk, area: Area) {
    let p = &d.apps;
    let [x, y, w, h] = area;
    let Some((m, r)) = moment(d).and_then(|m| Some((m, m.apps.as_deref()?))) else {
        let side = if p.full { area } else { split(area).1 };
        s.hint(
            [side[0] + 16, y + 10, side[2] - 32, 30],
            "En attente du premier relevé",
        );
        return;
    };
    let app = p.app.and_then(|id| r.app(id));
    match app {
        Some(app) if p.full && w >= 1000 => {
            let side = 470;
            table(s, p, m, r, [x, y, w - side, h]);
            s.fill([x + w - side, y + 12, 1, h - 24], LINE);
            detail::compose(s, p, r, app, [x + w - side, y, side, h]);
        }
        Some(app) => {
            let a = if p.full { area } else { split(area).1 };
            detail::compose(s, p, r, app, a);
        }
        None if p.full => table(s, p, m, r, area),
        None => list(s, d, m, r, split(area).1),
    }
}

/// Les flèches et « 1-7 / 151 ». Renvoie les lignes de la page affichée.
fn pager(
    s: &mut Sheet,
    page: &Cell<usize>,
    count: usize,
    rows: i32,
    [right, y]: Pt,
    id: u32,
) -> std::ops::Range<usize> {
    let rows = rows.clamp(1, 20) as usize;
    let last = count.saturating_sub(1) / rows;
    page.set(page.get().min(last));
    let start = page.get() * rows;
    let range = start..(start + rows).min(count);
    if last > 0 {
        s.ico(id, [right - 62, y, 28, 28], "Page précédente", "\u{E76B}")
            .when(start > 0, "Page précédente");
        s.ico(id + 1, [right - 32, y, 28, 28], "Page suivante", "\u{E76C}")
            .when(page.get() < last, "Page suivante");
        let text = format!("{}-{} / {count}", start + 1, range.end);
        s.right([right - 172, y, 104, 28], text, 13, SOFT);
    }
    range
}

fn list(s: &mut Sheet, d: &Desk, m: &Metrics, r: &Reading, [x, y, w, h]: Area) {
    let p = &d.apps;
    let cfg = &d.look.dashboard;
    let (measure, note) = measure(cfg.items[d.focus_card]);
    s.text([x + 14, y + 6, w - 200, 21], "Qui l’utilise", 14, 600, INK);
    s.text([x + 14, y + 26, w - 200, 18], when(p), 12, 400, SOFT);
    hold_button(s, p, [x + w - 182, y + 9, 76, 30]);
    s.quiet(6601, [x + w - 102, y + 9, 92, 30], "Tout voir");
    let mut top = y + 48;
    if let Some([why, instead]) = note {
        s.text([x + 14, top, w - 28, 18], why, 12, 400, SOFT);
        s.text([x + 14, top + 17, w - 28, 18], instead, 12, 400, SOFT);
        top += 40;
    }
    let ranked = r.ranked(measure, None);
    let foot = y + h - 35;
    let shown = pager(
        s,
        &p.page,
        ranked.len(),
        (foot - top) / ROW,
        [x + w - 6, foot],
        6603,
    );
    let sum = format!("{}   {}", tr("Total"), total(measure, m, r));
    s.verbatim([x + 14, foot, w - 186, 28], sum, 13, 600, INK);
    for (i, app) in ranked[shown].iter().enumerate() {
        let v = app.uses[measure as usize];
        let line = Line {
            cells: vec![(value(measure, v), 0.)],
            widths: vec![82],
            bar: Some((share(measure, v, m), readable(cfg.colors[d.focus_card]))),
            ..Line::new(app)
        };
        let a = [x + 8, top + i as i32 * ROW, w - 16, ROW - 2];
        s.add(6620 + i as u32, a, name(app), Kind::Usage(line.into()));
    }
}

fn table(s: &mut Sheet, p: &Panel, m: &Metrics, r: &Reading, [x, y, w, h]: Area) {
    s.link(6602, [x + 10, y + 9, 100, 30], "Courbe", "\u{E72B}");
    let tabs = [x + w - 90 - 344, y + 9, 336, 30];
    if tabs[0] - x > 330 {
        let a = [x + 124, y + 9, tabs[0] - x - 134, 30];
        s.text(a, "Applications et processus", 15, 600, INK);
    }
    s.tabs(
        tabs,
        4,
        std::array::from_fn::<_, 4, _>(|i| {
            let (title, group) = GROUPS[i];
            (6605 + i as u32, title, p.group == group)
        }),
    );
    hold_button(s, p, [x + w - 86, y + 9, 76, 30]);
    let widths = if w >= 900 {
        [98, 98, 84, 116, 142]
    } else {
        [88, 80, 62, 106, 96]
    };
    let cells = x + w - 14 - widths.iter().sum::<i32>();
    s.text([x + 22, y + 46, 120, 26], "Nom", 13, 500, SOFT);
    let mut left = cells;
    for (i, width) in widths.into_iter().enumerate() {
        let (long, short) = TITLES[i];
        let title = if w >= 900 { long } else { short };
        s.tab(
            6615 + i as u32,
            [left + 4, y + 46, width - 4, 26],
            title,
            p.sort == i,
        );
        left += width;
    }
    let ranked = r.ranked(Measure::ALL[p.sort], p.group);
    let (top, foot) = (y + 78, y + h - 35);
    let shown = pager(
        s,
        &p.page,
        ranked.len(),
        (foot - top) / ROW,
        [x + w - 6, foot],
        6603,
    );
    s.text([x + 22, foot, 260, 28], when(p), 13, 400, SOFT);
    for (i, app) in ranked[shown].iter().enumerate() {
        let cell = |k: Measure| {
            let v = app.uses[k as usize];
            (value(k, v), share(k, v, m))
        };
        let line = Line {
            cells: Measure::ALL.map(cell).into(),
            widths: widths.into(),
            on: p.app == Some(app.id),
            detail: format!(
                "{} · {}",
                publisher(app),
                tr(&format!("{} processus", app.processes))
            ),
            ..Line::new(app)
        };
        let a = [x + 8, top + i as i32 * ROW, w - 16, ROW - 2];
        s.add(6620 + i as u32, a, name(app), Kind::Usage(line.into()));
    }
}

/// Les lignes changent de place chaque seconde : le clic vise ce qui est affiché, pas le rang.
pub(super) fn click(d: &mut Desk, id: u32) {
    let target = match current_sheet().control(id).map(|b| &b.role) {
        Some(Kind::Usage(line)) => Some(line.id),
        _ => None,
    };
    pick(d, id, target);
}
fn pick(d: &mut Desk, id: u32, target: Option<u32>) {
    let now = archive::latest(d, archive::now()).cloned();
    let focused = measure(d.look.dashboard.items[d.focus_card]).0 as usize;
    let p = &mut d.apps;
    let turn = |page: &Cell<usize>, forward: bool| {
        page.set(if forward {
            page.get() + 1
        } else {
            page.get().saturating_sub(1)
        })
    };
    match id {
        6600 => p.pin = if p.pin.is_some() { None } else { now },
        6601 => {
            p.focus();
            (p.full, p.sort, p.group) = (true, focused, None);
        }
        6602 => p.focus(),
        6603 | 6604 => turn(&p.page, id == 6604),
        6605..=6608 => {
            p.group = GROUPS[(id - 6605) as usize].1;
            p.page.set(0);
        }
        6610 if p.process.take().is_some() => p.members = true,
        6610 => p.app = None,
        6611 | 6612 => {
            p.members = id == 6612;
            p.member_page.set(0);
        }
        6613 | 6614 => turn(&p.member_page, id == 6614),
        6615..=6619 => {
            p.sort = (id - 6615) as usize;
            p.page.set(0);
        }
        6620..=6639 if target.is_some() => {
            (p.app, p.process, p.members) = (target, None, false);
            p.member_page.set(0);
        }
        6640..=6659 => p.process = target,
        _ => {}
    }
}

#[cfg(test)]
mod tests;
