//! Active channels use only the qualified controller's readbacks. Imported
//! devices and simulation drafts live in their own view.
use super::*;
use crate::cooling::replay::direct::{
    Routing, Source,
    run::{calibration::Request, owner},
    sweep::{Failure, Scan, Table},
};
use std::{
    fs::File,
    thread::JoinHandle,
    time::{Duration, Instant},
};
#[cfg(feature = "mobile-trust-rgb-owner")]
mod phone;
mod restart;
const RESTART: u32 = 6508;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Pane {
    #[default]
    Profiles,
    Home,
    Measure(usize),
}

#[derive(Default)]
pub(in crate::ui) struct Deck {
    pane: Pane,
    pub(super) live: Option<owner::Status>,
    request: Option<(Request, File)>,
    pending: Option<(Routing, u64)>,
    error: bool,
    save_results: bool,
    restart: Option<JoinHandle<restart::Result>>,
    feedback: Option<(Instant, restart::Result)>,
    /// Dernière modification de chaque courbe par le téléphone : avant, puis après.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    undo: [Option<[Vec<[f32; 2]>; 2]>; 3],
}

pub(super) const NAMES: [&str; 6] = [
    "2F + 1R",
    "1B + 2S",
    "Radiateur",
    "Pompe",
    "RTX 3080 · 3",
    "RTX 3080 · 2+1",
];
pub(super) const GROUPS: [&str; 3] = ["Boîtier", "AiO", "RTX 3080"];
const COLORS: [u32; 3] = [ACCENT, SKY, 0xc3aaff];
pub(super) fn source(s: Source) -> &'static str {
    match s {
        Source::Cpu => "CPU",
        Source::Gpu => "GPU",
        Source::Max => "Max (CPU, GPU)",
    }
}
pub(super) fn rpm(n: u16, i: usize) -> String {
    format!("{}{} {}", if i >= 4 { "≈ " } else { "" }, n, tr("tr/min"))
}
fn thresholds([start, stop]: [u8; 2]) -> String {
    format!(
        "{}  {start} %     ·     {}  {stop} %",
        tr("Démarrage"),
        tr("Arrêt")
    )
}
fn failure(f: Failure) -> &'static str {
    match f {
        Failure::Heat => "Température élevée",
        Failure::Rotation => "Rotation absente",
        Failure::Unstable => "Régime instable",
        Failure::Save => "Échec de l’enregistrement",
        Failure::Cancelled => "Calibrage annulé",
        Failure::Sensor => "Relevé indisponible",
    }
}
fn recommended(table: &Table) -> Option<[u8; 2]> {
    let stop = table.stop?.saturating_add(2).max(36);
    Some([table.start?.max(stop), stop])
}

impl Deck {
    pub(in crate::ui) fn activate(&mut self) {
        self.pane = Pane::Home;
        self.poll();
    }
    pub(in crate::ui) fn poll(&mut self) {
        if self.restart.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = self.restart.take()
        {
            self.feedback = Some((Instant::now(), job.join().unwrap_or(Err(restart::FAILED))));
        }
        let now = crate::cooling::readings::unix_now().unwrap_or_default();
        if let Some(s) = owner::live(now) {
            if let Some((req, _)) = &self.request {
                if s.calibration.request == Some(*req) {
                    if let Some(i) = s.calibration.active {
                        self.pane = Pane::Measure(i);
                    } else {
                        self.request = None;
                    }
                } else if now.saturating_sub(req.sent) > 5 || req.pid != s.pid {
                    self.request = None;
                    self.error = true;
                }
            }
            if let Some((r, at)) = self.pending {
                if r == s.routing {
                    self.pending = None;
                } else if now.saturating_sub(at) > 4 {
                    self.pending = None;
                    self.error = true;
                }
            }
            self.live = Some(s);
        } else if self
            .live
            .as_ref()
            .is_none_or(|s| now.checked_sub(s.unix_s).is_none_or(|n| n > 3))
        {
            self.live = None;
            self.request = None;
            self.pending = None;
        }
    }
    pub(in crate::ui) fn running(&self) -> bool {
        self.restart.is_some()
            || self.request.is_some()
            || self
                .live
                .as_ref()
                .is_some_and(|s| s.calibration.active.is_some())
    }
    pub(super) fn routing(&self) -> Routing {
        self.pending
            .map(|(r, _)| r)
            .or_else(|| self.live.as_ref().map(|s| s.routing))
            .unwrap_or_default()
    }
    pub(super) fn sensor(&self, s: &mut Sheet, area: Area, group: usize, separator: &str) {
        let probe = source(self.routing().source[group]);
        let label = format!("{}{separator}{probe}", tr("Sonde"));
        s.combo(6560 + group as u32, area, "Sonde de température", label)
            .when(self.enabled(), "Contrôle indisponible.");
    }
    pub(super) fn enabled(&self) -> bool {
        !self.running() && self.live.as_ref().is_some_and(|s| s.profile_ok)
    }
    // A popup can hold the desktop message loop while the controller restarts.
    // Reject a different owner or an unrelated edit instead of overwriting its other channels.
    fn can_edit(&self, now: &owner::Status, disk: Routing) -> bool {
        self.enabled()
            && now.profile_ok
            && now.calibration.active.is_none()
            && disk == self.routing()
            && self.live.as_ref().is_some_and(|before| {
                before.pid == now.pid
                    && before.tick <= now.tick
                    && (before.routing == now.routing || now.routing == disk)
            })
    }
    fn save(&mut self, r: Routing) -> Result<(), String> {
        if !self.enabled() || self.routing() == r {
            return Ok(());
        }
        let dir = crate::studio::folder(true)?;
        let fresh = crate::cooling::readings::unix_now().and_then(owner::live);
        if !fresh.is_some_and(|s| Routing::read(&dir).is_ok_and(|disk| self.can_edit(&s, disk))) {
            self.poll();
            return Err(crate::i18n::text("Relevé indisponible"));
        }
        self.error = r.save(&dir).is_err();
        if self.error {
            return Err(crate::i18n::text("Échec de l’enregistrement"));
        }
        self.pending = Some((r, crate::cooling::readings::unix_now().unwrap_or_default()));
        Ok(())
    }
    pub(super) fn manual(&mut self, i: usize, n: i32) -> Result<(), String> {
        let mut r = self.routing();
        if r.manual[i].is_some() {
            r.manual[i] = Some(n.clamp(i32::from(Routing::MIN[i]), 100) as u8);
            self.save(r)?;
        }
        Ok(())
    }
    fn start(&mut self, channel: usize) -> Result<(), String> {
        if !self.enabled() || self.pending.is_some() {
            return Ok(());
        }
        let s = self.live.as_ref().unwrap();
        Scan::ready(s.frame).map_err(|e| crate::i18n::text(failure(e)))?;
        let req = Request {
            pid: s.pid,
            tick: s.tick,
            sent: s.unix_s,
            save: self.save_results,
            channel,
        };
        let file = req
            .begin(&crate::studio::folder(true)?)
            .map_err(|_| crate::i18n::text("Contrôle indisponible."))?;
        self.request = Some((req, file));
        self.save_results = false;
        self.error = false;
        Ok(())
    }
    pub(in crate::ui) fn visible(&self) -> bool {
        self.pane != Pane::Profiles
    }
    fn progress(&self, i: usize) -> Option<&Table> {
        let c = &self.live.as_ref()?.calibration;
        if c.active == Some(i) {
            Some(&c.partial)
        } else {
            c.tables[i].as_ref()
        }
    }
    pub(super) fn draw(&self, s: &mut Sheet, p: &Cooler) {
        let [x, y, w, h] = s.work;
        let busy = self.running();
        let measure = matches!(self.pane, Pane::Measure(_));
        s.tab(6500, [x, y, 106, 35], "En direct", !measure)
            .when(!busy, "Opération en cours");
        s.tab(6501, [x + 112, y, 166, 35], "Étalonnage", measure)
            .when(self.restart.is_none(), "Opération en cours");
        s.tab(6502, [x + 284, y, 212, 35], "Profils et simulation", false)
            .when(!busy, "Opération en cours");
        if let Some(l) = &self.live {
            let temperatures = format!("CPU   {} °C       GPU   {} °C", l.frame.cpu, l.frame.gpu);
            s.right([x + w - 261, y, 261, 35], temperatures, 15, INK);
        } else {
            s.right([x + w - 270, y, 270, 35], "Moteur hors ligne", 14, GOLD);
        }
        let a = [x, y + 48, w, h - 48];
        if let Pane::Measure(i) = self.pane {
            self.measure(s, a, i, p)
        } else {
            self.home(s, a)
        }
    }
}

pub(super) fn click(hwnd: HWND, p: &mut Cooler, id: u32) -> Result<(), String> {
    if id == 6505 {
        p.deck.request = None;
        return Ok(());
    }
    if p.deck.running() {
        return Ok(());
    }
    let d = &mut p.deck;
    let mut r = d.routing();
    match id {
        RESTART if d.pane == Pane::Home && d.pending.is_none() => {
            let previous = d.live.as_ref().map(|s| s.pid);
            d.restart = Some(
                std::thread::Builder::new()
                    .name("prisme-restart".into())
                    .spawn(move || restart::run(previous))
                    .map_err(|_| crate::i18n::text(restart::FAILED))?,
            );
            d.feedback = None;
            d.error = false;
        }
        6507 if matches!(d.pane, Pane::Measure(_)) => d.save_results = !d.save_results,
        6500 | 6502 => {
            d.pane = if id == 6500 {
                Pane::Home
            } else {
                Pane::Profiles
            };
            d.save_results = false;
        }
        6501 => d.pane = Pane::Measure(0),
        6510..=6515 | 6570..=6575 => d.pane = Pane::Measure(id as usize % 10),
        6503 | 6504 | 6506 => {
            let Pane::Measure(i) = d.pane else {
                return Ok(());
            };
            if id != 6506 {
                return d.start(if id == 6503 { 6 } else { i });
            }
            if i == 1 {
                r.limits[i] = if r.limits[i].is_some() {
                    None
                } else {
                    d.progress(i).and_then(recommended)
                };
                return d.save(r);
            }
        }
        6540..=6542 if d.enabled() => {
            let g = (id - 6540) as usize;
            tuning::click(p, 4190)?;
            tuning::click(p, 4191 + g as u32)?;
        }
        6560..=6562 if d.enabled() => {
            let g = (id - 6560) as usize;
            if let Some(v) = native::choose(
                hwnd,
                id,
                &[Source::Cpu, Source::Gpu, Source::Max],
                r.source[g],
                source,
            ) {
                r.source[g] = v;
                return d.save(r);
            }
        }
        6550..=6555 if d.enabled() => {
            let i = (id - 6550) as usize;
            r.manual[i] = if r.manual[i].is_some() {
                None
            } else {
                Some(d.live.as_ref().unwrap().frame.duty[i].max(Routing::MIN[i]))
            };
            return d.save(r);
        }
        6520..=6525 if d.enabled() => {
            let i = (id - 6520) as usize;
            if let Some(v) =
                native::menu(hwnd, id, &GROUPS.map(crate::i18n::text), Some(r.curve[i]))
            {
                r.curve[i] = v;
                return d.save(r);
            }
        }
        _ => {}
    }
    Ok(())
}
fn channel_area([x, y, w, h]: Area, i: usize) -> Area {
    let row = ((h - 100) * 32 / 100).clamp(124, 194);
    parts(
        [x, y + 34 + i as i32 / 3 * (row + 12), w, row],
        3,
        i as i32 % 3,
        12,
    )
}
fn curves_area(a: Area) -> Area {
    let [_, y, _, h] = channel_area(a, 5);
    let top = y + h + 47;
    [a[0], top, a[2], a[1] + a[3] - top]
}
fn fan_icon(dc: HDC, x: i32, y: i32, color: u32, pump: bool) {
    frame(
        dc,
        [x - 12, y - 12, 25, 25],
        12,
        tint(PANEL, color, 0.12),
        tint(PANEL, color, 0.48),
    );
    if pump {
        for dy in -7i32..=5 {
            let w = if dy < 2 {
                (dy + 8) * 2 / 3
            } else {
                6 - (dy - 2) * (dy - 2) / 3
            };
            line(dc, [x - w, y + dy], [x + w + 1, y + dy], 1, color);
        }
        line(dc, [x - 3, y + 1], [x - 2, y + 3], 2, PANEL);
    } else {
        for i in 0..5 {
            let angle = i as f32 * std::f32::consts::TAU / 5.;
            let p = |r: f32, a: f32| {
                [
                    x + (r * (angle + a).cos()).round() as i32,
                    y + (r * (angle + a).sin()).round() as i32,
                ]
            };
            line(dc, p(3., 0.), p(8., 0.36), 3, color);
            line(dc, p(6., 0.25), p(7., 0.65), 2, color);
        }
        rounded(dc, [x - 2, y - 2, 5, 5], 2, color);
    }
}

impl Deck {
    fn home(&self, s: &mut Sheet, a @ [x, y, w, _]: Area) {
        let r = self.routing();
        let on = self.enabled();
        s.title([x, y, 220, 26], format!("{}   ·   6", tr("Contrôles")));
        let (message, tone) = if self.restart.is_some() {
            ("Redémarrage en cours", ACCENT)
        } else if let Some((_, result)) = self
            .feedback
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(8))
        {
            match result {
                Ok(()) if self.live.is_some() => ("Moteur redémarré", SKY),
                Ok(()) => ("Relevé indisponible", GOLD),
                Err(reason) => (reason, GOLD),
            }
        } else if self.error {
            ("Échec de l’enregistrement", GOLD)
        } else if self.pending.is_some() {
            ("Application en cours", ACCENT)
        } else if self.live.as_ref().is_some_and(|l| !l.profile_ok) {
            ("Courbe indisponible.", GOLD)
        } else if self.live.is_some() {
            ("Appliqué et enregistré", SKY)
        } else {
            ("Relevé indisponible", GOLD)
        };
        s.right([x + 222, y, w - 460, 26], message, 13, tone);
        s.link(
            RESTART,
            [x + w - 226, y - 3, 226, 32],
            "Redémarrer le moteur",
            "\u{E72C}",
        )
        .when(
            !self.running() && self.pending.is_none(),
            "Opération en cours",
        );
        s.bg = PANEL;
        for (i, name) in NAMES.iter().enumerate() {
            let id = i as u32;
            let card @ [l, t, c, h] = channel_area(a, i);
            let g = r.curve[i];
            let accent = COLORS[g];
            let auto = r.manual[i].is_none();
            s.panel(card);
            s.text([l + 48, t + 6, c - 157, 30], *name, 16, 600, INK);
            s.toggle(6550 + id, [l + c - 105, t + 5, 94, 31], "Auto", auto)
                .when(on, "Contrôle indisponible.");
            let frame = self.live.as_ref().map(|live| &live.frame);
            let (pct, speed) = match frame {
                Some(f) => (format!("{} %", f.duty[i]), rpm(f.rpm[i], i)),
                None => ("—".into(), "—".into()),
            };
            let gap = (h - 124) / 6;
            let top = t + 34 + gap;
            s.text([l + 15, top, c / 2 - 14, 35], pct, 26, 600, accent);
            s.right([l + c / 2, top, c / 2 - 16, 35], speed, 18, INK);
            let track = [l + 16, top + 38 + gap, c - 32, 5];
            s.marks.push(Mark::Block(track, SELECTED, 3));
            if let Some(n) = frame.map(|f| f.duty[i]).filter(|&n| n > 0) {
                let mut fill = track;
                fill[2] = fill[2] * i32::from(n) / 100;
                s.marks.push(Mark::Block(fill, accent, 3));
            }
            if h >= 151 {
                let details = match r.thresholds(i) {
                    [0, _] => format!("{}  {} %", tr("Min."), Routing::MIN[i]),
                    limits => thresholds(limits),
                };
                s.meta(
                    [l + 16, track[1] + 9, c - 32, h - (track[1] - t) - 53],
                    details,
                );
            }
            let row = [l + 12, t + h - 42, c - 62, 32];
            if let Some(n) = r.manual[i] {
                s.text([row[0] + 4, row[1], 90, 32], "Manuel", 14, 600, GOLD);
                let duty = Value::new(n.into(), Routing::MIN[i].into(), 100, " %");
                let input = [row[0] + 92, row[1], row[2] - 92, 32];
                s.number(6530 + id, input, "Consigne", duty)
                    .when(on, "Contrôle indisponible.");
            } else {
                let name = format!("{}    ·    {}", tr(GROUPS[g]), source(r.source[g]));
                s.combo(6520 + id, row, "Courbe", name)
                    .when(on, "Contrôle indisponible.");
            }
            s.ico(
                6510 + id,
                [l + c - 44, t + h - 42, 32, 32],
                "Détails et étalonnage",
                "\u{E713}",
            );
        }
        let row = curves_area(a);
        s.bg = BG;
        s.title([x, row[1] - 37, w - 260, 30], "Courbes et sources");
        s.link(
            4190,
            [x + w - 214, row[1] - 39, 214, 32],
            "Courbes actives",
            "\u{E70F}",
        )
        .when(on, "Contrôle indisponible.");
        s.bg = PANEL;
        for (i, name) in GROUPS.iter().enumerate() {
            let card @ [l, t, c, h] = parts(row, 3, i as i32, 12);
            s.panel(card);
            s.text([l + 15, t + 7, c - 150, 29], *name, 16, 600, INK);
            let temp = self.live.as_ref().map_or_else(
                || "—".into(),
                |s| format!("{} °C", r.source[i].temperature(s.frame)),
            );
            s.right([l + c - 135, t + 7, 76, 29], temp, 16, COLORS[i]);
            s.ico(
                6540 + i as u32,
                [l + c - 44, t + 5, 32, 30],
                "Modifier",
                "\u{E70F}",
            )
            .when(on, "Contrôle indisponible.");
            self.sensor(s, [l + 12, t + h - 43, c - 24, 32], i, "     ·     ");
        }
        s.art(a, Surface::Fans);
    }
    pub(super) fn art(&self, dc: HDC, a: Area, p: &Cooler) {
        let r = self.routing();
        if let Pane::Measure(i) = self.pane {
            return self.plot(dc, a, i, &cooling::baseline(p, i));
        }
        for i in 0..6 {
            let [x, y, ..] = channel_area(a, i);
            fan_icon(dc, x + 26, y + 21, COLORS[r.curve[i]], i == 3);
        }
        let Some(live) = &self.live else { return };
        for (i, points) in live.profile.0.iter().enumerate() {
            let [x, y, w, h] = parts(curves_area(a), 3, i as i32, 12);
            let graph @ [l, t, width, height] = [x + 18, y + 44, w - 36, h - 98];
            let col = COLORS[i];
            let pos = |temp: f32, v: f32| {
                [
                    l + (width as f32 * ((temp - 20.) / 60.).clamp(0., 1.)).round() as i32,
                    t + height - (v * height as f32 / 100.).round() as i32,
                ]
            };
            let path = std::iter::once(pos(20., points[0][1]))
                .chain(points.iter().map(|p| pos(p[0], p[1])));
            under_curve(dc, graph, path.clone().map(Some), col);
            for pct in [0., 50., 100.] {
                line(dc, pos(20., pct), pos(80., pct), 1, tint(PANEL, col, 0.15));
            }
            for (p, q) in path.clone().zip(path.skip(1)) {
                line(dc, p, q, 2, col);
            }
            for [temp, pct] in points {
                let [u, v] = pos(*temp, *pct);
                rounded(dc, [u - 2, v - 2, 5, 5], 2, col);
            }
            let temp = r.source[i].temperature(live.frame) as f32;
            let val = points
                .windows(2)
                .find(|p| temp <= p[1][0])
                .map_or(100., |p| {
                    let [[x, v], [x2, v2]] = [p[0], p[1]];
                    v + (v2 - v) * ((temp - x) / (x2 - x)).clamp(0., 1.)
                });
            let [u, v] = pos(temp, val);
            line(dc, [u, t], [u, t + height], 1, tint(PANEL, col, 0.58));
            rounded(dc, [u - 6, v - 6, 13, 13], 6, INK);
            rounded(dc, [u - 3, v - 3, 7, 7], 3, col);
        }
    }
}
impl Deck {
    fn measure_header(&self, s: &mut Sheet, [x, y, w, _]: Area, busy: bool) -> bool {
        let live = self.live.as_ref();
        let cal = live.map(|l| &l.calibration);
        let ready = live.and_then(|l| Scan::ready(l.frame).err());
        let allowed = self.enabled() && ready.is_none() && self.pending.is_none();
        s.title([x, y, w - 430, 36], "Calibrage automatique");
        if busy {
            s.danger(6505, [x + w - 192, y, 192, 36], "Annuler");
        } else {
            s.btn(6504, [x + w - 422, y, 201, 36], "Calibrer cette voie")
                .when(allowed, "Contrôle indisponible.");
            s.primary(6503, [x + w - 211, y, 211, 36], "Calibrer les six voies")
                .when(allowed, "Contrôle indisponible.");
        }
        let saving = if busy {
            self.request.as_ref().is_some_and(|(req, _)| req.save)
        } else {
            self.save_results
        };
        s.toggle(
            6507,
            [x + w - 256, y + 48, 256, 35],
            "Enregistrer les résultats",
            saving,
        )
        .when(!busy, "Opération en cours");
        let (note, tone) = if busy {
            let restarting = cal.is_some_and(|c| c.restarting);
            (
                state_label(restarting, "Recherche du démarrage", "Opération en cours"),
                ACCENT,
            )
        } else if let Some(reason) = ready.or_else(|| cal.and_then(|c| c.failure)) {
            (failure(reason), GOLD)
        } else if self.error {
            ("Échec de l’enregistrement", GOLD)
        } else if cal.is_some_and(|c| c.request.is_some()) {
            ("Calibrage terminé", SOFT)
        } else {
            (
                "Les vitesses vont varier. Tes courbes restent intactes.",
                SOFT,
            )
        };
        let caption = if !saving && (!busy || self.request.is_some()) {
            format!("{}   ·   {}", tr("Essai sans enregistrement"), tr(note))
        } else {
            crate::i18n::text(note)
        };
        s.text([x, y + 43, w - 270, 23], caption, 14, 500, tone);
        s.meta(
            [x, y + 68, w - 270, 23],
            "Laisse le PC au repos. La pompe et le radiateur restent en rotation.",
        );
        allowed
    }

    fn measure(&self, s: &mut Sheet, area @ [x, y, w, h]: Area, i: usize, p: &Cooler) {
        let busy = self.running();
        let allowed = self.measure_header(s, area, busy);
        let live = self.live.as_ref();
        let active = live.and_then(|v| v.calibration.active);
        let r = self.routing();
        let left = (w * 30 / 100).clamp(236, 320);
        let top = y + 105;
        let height = h - 105;
        for (j, name) in NAMES.iter().enumerate() {
            let l = top + height * j as i32 / 6;
            let row = height * (j + 1) as i32 / 6 - height * j as i32 / 6 - 6;
            s.tab(6570 + j as u32, [x, l, left, row - 21], *name, i == j)
                .when(!busy, "Opération en cours");
            if let Some(v) = live {
                let y = l + row - 21;
                let duty = format!("{} %", v.frame.duty[j]);
                let speed = rpm(v.frame.rpm[j], j);
                s.text([x + 8, y, 67, 21], duty, 14, 600, COLORS[r.curve[j]]);
                s.right([x + 80, y, left - 88, 21], speed, 13, SOFT);
            }
        }
        let [l, t, c, b] = s.inspector([x + left + 16, top, w - left - 16, height], 16);
        let name = tr(NAMES[i]);
        s.title([l, t, c - 198, 29], name.to_string());
        let table = self.progress(i);
        if let Some(v) = live {
            let text = if active == Some(i) {
                if v.calibration.request.is_some_and(|r| r.channel == 6) {
                    format!("{} / 6     ·     {} %", i + 1, v.target[i])
                } else {
                    format!("{} %", v.target[i])
                }
            } else if table.is_some() {
                "Prisme".into()
            } else if !cooling::baseline(p, i).is_empty() {
                crate::i18n::text("Réglages importés")
            } else {
                crate::i18n::text("Non étalonné")
            };
            s.right([l + c - 190, t, 190, 29], text, 15, ACCENT);
        }
        s.art([l, t + 36, c, b - 155], Surface::Fans);
        let lower = t + b - 111;
        let limits = r.thresholds(i);
        if limits[0] == 0 {
            let min = Routing::MIN[i];
            let probe = source(r.source[r.curve[i]]);
            let info = format!(
                "{}   {min} %     ·     {}     ·     {probe}",
                tr("Min."),
                tr("Sonde")
            );
            s.meta([l, lower, c, 23], info);
        } else {
            let found = |pct: Option<u8>| {
                if table.is_none() || (pct.is_none() && busy) {
                    "—".into()
                } else {
                    pct.map_or_else(|| crate::i18n::text("Non détecté"), |v| format!("{v} %"))
                }
            };
            let pair = [
                ("Arrêt détecté", table.and_then(|v| v.stop)),
                ("Démarrage détecté", table.and_then(|v| v.start)),
            ];
            for (k, (label, pct)) in pair.into_iter().enumerate() {
                let [p, _, width, _] = parts([l, lower, c, 50], 2, k as i32, 10);
                s.meta([p, lower, width, 21], label);
                s.text([p, lower + 21, width, 26], found(pct), 17, 600, INK);
            }
        }
        if i == 1 && !busy && (r.limits[i].is_some() || table.and_then(recommended).is_some()) {
            let label = if r.limits[i].is_some() {
                "Seuils d’origine"
            } else {
                "Appliquer les seuils"
            };
            s.btn(6506, [l + c - 195, t + b - 37, 195, 36], label)
                .when(allowed, "Contrôle indisponible.");
        }
        let line = if limits[0] > 0 {
            thresholds(limits)
        } else {
            crate::i18n::text("Courbe") + "   ·   " + tr(GROUPS[r.curve[i]]).as_ref()
        };
        s.meta([l, t + b - 40, c - 201, 27], line);
        if i >= 4 {
            s.meta(
                [l, t + b - 19, c, 21],
                format!("NVML   ·   {}", tr("Indication du pilote")),
            );
        }
    }
    fn plot(&self, dc: HDC, [x, y, w, h]: Area, i: usize, reference: &[[u16; 2]]) {
        let table = self.progress(i);
        let current = table.map_or(&[][..], |t| t.points.as_slice());
        let max = current
            .iter()
            .chain(reference)
            .map(|p| i32::from(p[1]))
            .max()
            .unwrap_or(0)
            .max(self.live.as_ref().map_or(0, |v| i32::from(v.frame.rpm[i])));
        let ceiling = ((max / 500 + 1) * 500).max(1000);
        let [l, t, c, b] = [x + 49, y + 24, w - 70, h - 51];
        let pos = |pct: i32, n: i32| [l + c * pct / 100, t + b - b * n / ceiling];
        let color = COLORS[self.routing().curve[i]];
        for j in 0..=4 {
            let speed = ceiling * j / 4;
            let point = pos(0, speed);
            line(dc, point, pos(100, speed), 1, SELECTED);
            end(dc, &speed.to_string(), [x, point[1] - 10, 39, 20], 12, SOFT);
            let [p, q] = pos(j * 25, 0);
            let label = format!("{} %", j * 25);
            mid(dc, &label, [p - 21, q + 4, 42, 21], 12, 500, SOFT);
        }
        for (points, col) in [(reference, MUTED), (current, color)] {
            let mut prev = None;
            for &[v, n] in points {
                let p = pos(v.into(), n.into());
                if let Some(q) = prev {
                    line(dc, q, p, 2, col);
                }
                rounded(dc, [p[0] - 3, p[1] - 3, 7, 7], 3, col);
                prev = Some(p);
            }
        }
        label(dc, &tr("tr/min"), [x, y - 7, 62, 21], 12, 500, MUTED);
        if !reference.is_empty() {
            end(dc, &tr("Référence"), [l, y - 7, c, 21], 12, MUTED);
            line(dc, [l + c - 110, y + 3], [l + c - 78, y + 3], 2, MUTED);
        }
        if !current.is_empty() {
            end(dc, "Prisme", [l, y - 7, c - 138, 21], 12, color);
            line(dc, [l + c - 220, y + 3], [l + c - 190, y + 3], 2, color);
        }
        if let Some(s) = &self.live {
            let [u, v] = pos(s.frame.duty[i].into(), s.frame.rpm[i].into());
            frame(dc, [u - 6, v - 6, 13, 13], 6, color, INK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cooling::replay::direct::{Frame, Profile};

    #[test]
    fn a_stale_menu_cannot_replace_another_controllers_routing() {
        let mut d = fixture();
        let panel = &mut d.cooler.deck;
        let mut other = fixture().cooler.deck.live.unwrap();
        let original = other.routing;
        let mut change = original;
        change.source[0] = Source::Max;
        assert!(panel.can_edit(&other, original));
        other.pid += 1;
        assert!(!panel.can_edit(&other, original));
        other.pid -= 1;
        other.routing = change;
        assert!(!panel.can_edit(&other, change));
        assert!(!panel.can_edit(&other, original));
        other.routing = original;
        assert!(!panel.can_edit(&other, change));
        panel.pending = Some((change, 100));
        assert!(panel.can_edit(&other, change));
        other.calibration.active = Some(2);
        assert!(!panel.can_edit(&other, change));
    }
    fn fixture() -> Desk {
        let mut d = super::super::tests::fan_desk();
        d.cooler.deck.pane = Pane::Home;
        d.cooler.deck.live = Some(owner::Status {
            unix_s: 100,
            pid: 55,
            tick: 2,
            frame: Frame {
                cpu: 45,
                gpu: 42,
                rpm: [816, 461, 920, 1712, 0, 0],
                duty: [44, 43, 39, 39, 0, 0],
            },
            target: [45, 45, 40, 40, 0, 0],
            profile: Profile::default(),
            profile_ok: true,
            routing: Routing::default(),
            calibration: Default::default(),
            healthy: true,
        });
        d
    }

    #[test]
    fn active_cards_show_readbacks_with_accessible_sensor_choices_even_without_a_profile() {
        let mut d = fixture();
        d.cooler.data = None;
        let v = View::default();
        for size in [[MIN_W, MIN_H], [1150, 696], [WIDTH, HEIGHT], [1920, 1080]] {
            let s = pages::compose(&d, &v, size);
            layout::assert_page_geometry(&s, size);
            let texts: Vec<_> = cooling::texts(&s).collect();
            assert!(!texts.iter().any(|v| v.contains("Min 0")));
            for name in ["44 %", "43 %", "39 %"] {
                assert!(texts.contains(&name));
            }
            for id in (6510..6516)
                .chain(6520..6526)
                .chain(6550..6556)
                .chain(6560..6563)
            {
                assert!(s.control(id).is_some_and(|c| c.enabled), "missing {id}");
            }
        }
        fields::click(null_mut(), &mut d, &v, 6513).unwrap();
        assert_eq!(d.cooler.deck.pane, Pane::Measure(3));
        assert!(d.cooler.deck.request.is_none());
        fields::click(null_mut(), &mut d, &v, 6500).unwrap();
        assert_eq!(d.cooler.deck.pane, Pane::Home);
        d.cooler.deck.live = None;
        let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(!s.control(6550).is_some_and(|c| c.enabled));
        assert!(!cooling::texts(&s).any(|text| text == "0 %"));
    }
    #[test]
    fn an_imported_calibration_is_identified_before_a_prisme_scan() {
        let mut d = fixture();
        let id = "/lpc/nct6796dr/fan/0";
        let data = d.cooler.data.as_mut().unwrap();
        data.current = "userConfig.json".into();
        data.profiles = vec![data.current.clone()];
        data.settings = serde_json::json!({(crate::cooling::ROOT):{
            "FanSensors":[{"Identifier":id}],
            "Controls":[{"Identifier":"/lpc/nct6796dr/control/0",
                "PairedFanSensor":{"Identifier":id},"Calibration":[[50,850,false]]}]
        }});
        for (i, label) in [(0, "Réglages importés"), (1, "Non étalonné")] {
            d.cooler.deck.pane = Pane::Measure(i);
            let s = pages::compose(&d, &View::default(), [WIDTH, HEIGHT]);
            let expected = crate::i18n::text(label);
            assert!(cooling::texts(&s).any(|text| text == expected));
        }
    }

    #[test]
    fn active_cards_isolate_imported_drafts_and_prevent_changes_during_calibration() {
        let mut d = fixture();
        let v = View::default();
        let old = d.cooler.points.clone();
        let click = |d: &mut Desk, id| fields::click(null_mut(), d, &v, id).unwrap();
        click(&mut d, 6502);
        let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(s.control(4782).is_some() && s.control(6500).is_some());
        // Seuls les profils importés ouvrent le moniteur et sa mémoire.
        assert!(d.needs_sensors(true, false));
        for id in [6500, 6501] {
            click(&mut d, id);
            assert!(!d.needs_sensors(true, false));
        }
        for i in 0..6 {
            click(&mut d, 6570 + i);
            for size in [[MIN_W, MIN_H], [WIDTH, HEIGHT]] {
                let s = pages::compose(&d, &v, size);
                assert!(s.control(6503).is_some_and(|c| c.enabled));
                assert!(matches!(s.control(6507).unwrap().role, Kind::Switch(false)));
                layout::assert_page_geometry(&s, size);
            }
        }
        d.cooler.deck.live.as_mut().unwrap().calibration.active = Some(4);
        let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(s.control(6503).is_none_or(|c| !c.enabled));
        assert!(s.control(6505).is_some());
        let panel = &mut d.cooler.deck;
        panel.live.as_mut().unwrap().calibration.partial.points = vec![[60, 800], [80, 1000]];
        assert_eq!(panel.progress(4).unwrap().points.len(), 2);
        assert!(panel.progress(0).is_none());
        assert_eq!(d.cooler.points, old);
    }
}
