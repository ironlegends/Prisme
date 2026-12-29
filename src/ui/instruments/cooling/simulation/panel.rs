//! Simulateur de réponse. Les valeurs d’essai et les tachymètres réels ont des lignes distinctes.
use super::*;
use crate::i18n::{text, tr};
use std::path::PathBuf;

const TABS: [(u32, &str); 5] = [
    (4720, "Réglages"),
    (4721, "Sources"),
    (4722, "Réponse"),
    (4723, "tr/min"),
    (4741, "Courbe"),
];
const TIME_AVERAGE: &str = "Moyenne · Durée";
const INCOMPLETE_HISTORY: &str = "Historique incomplet. Vérifie la source et la durée.";

impl Source {
    const ALL: [Self; 8] = {
        use Source::*;
        [Fixed, Cpu, Gpu, Hottest, Average, Coolest, Sum, Difference]
    };
    fn title(self) -> String {
        match self {
            Self::Fixed => text("Fixe"),
            Self::Cpu => text("Température CPU"),
            Self::Gpu => text("Température GPU"),
            Self::Hottest => format!("CPU + GPU · {}", tr("Maximum")),
            Self::Coolest => format!("CPU + GPU · {}", tr("Minimum")),
            Self::Sum => "CPU + GPU".into(),
            Self::Difference => "CPU − GPU".into(),
            Self::Average => format!("CPU + GPU · {}", tr("Moyenne")),
        }
    }
}
impl Mix {
    const ALL: [Self; 7] = {
        use Mix::*;
        [Single, Max, Min, Mean, Follow, Sum, Difference]
    };
    fn title(self) -> &'static str {
        match self {
            Self::Single => "Courbe",
            Self::Max => "Maximum",
            Self::Min => "Minimum",
            Self::Mean => "Moyenne",
            Self::Follow => "Synchroniser",
            Self::Sum => "A + B + …",
            Self::Difference => "A − B − …",
        }
    }
}
impl CurveRef {
    pub(super) fn title(curve: Option<Self>, data: &Cooling) -> String {
        curve
            .and_then(|c| c.label(data))
            .unwrap_or_else(|| text("Aucune courbe"))
    }
}

pub(in crate::ui::instruments::cooling) fn draw(
    s: &mut Sheet,
    p: &Cooler,
    data: &Cooling,
    i: usize,
    live: Live<'_>,
) {
    let Some(ch) = data.channels.get(i) else {
        return;
    };
    let mut sim = get(p, data, i);
    let duration = p.view.average_duration(i);
    let limit = sim.duration_capacity();
    let capacity_hint = || {
        format!(
            "{} · {} ≤ {SENSOR_HISTORY_CAPACITY} s",
            tr(TIME_AVERAGE),
            tr("Réponse")
        )
    };
    let [[l, t, cw, chh], right] = panels(s);
    s.verbatim([l, t, cw - 160, 34], &ch.name, 17, 600, INK);
    s.toggle(557, [l + cw - 156, t, 156, 34], "Mode manuel", sim.manual);
    let header = |j| parts([l, t + 41, cw, 34], 2, j, 8);
    let mode = curve::mode_title(sim.mode());
    s.combo(4740, header(0), "Courbe simulée", mode)
        .when(!sim.manual, INACTIVE);
    if sim.program.shape == Shape::Graph && !sim.follows() {
        let name = CurveRef::title(sim.first(), data);
        s.combo(556, header(1), "Courbe simulée", name)
            .when(sim.independent() && p.has_curves(data), INACTIVE);
    } else {
        let title = state_label(sim.follows(), "Contrôle associé", "Réglages simulés");
        s.btn(4758, header(1), title).when(!sim.manual, INACTIVE);
    }
    for n in 0..3 {
        slider(s, [l, t + 81 + n as i32 * 37, cw, 34], sim, n);
    }
    sim.slider(s, 4718, [l, t + 192, cw, 34]);
    let caption =
        if duration.is_none() && p.sim_tab == 1 && limit.is_none() && sim.can_average(data) {
            s.meta([l, t + 226, cw, 24], capacity_hint());
            23
        } else {
            0
        };
    let chart = [l, t + 235 + caption, cw, chh - 294 - caption];
    if let Some(view) = sim.preview(p, data, i, live) {
        s.art(chart, Surface::Fans);
        let y = t + chh - 55;
        let rpm = view.rpm.map_or_else(String::new, |rpm| {
            format!("   ·   ≈ {rpm} {}", tr("tr/min"))
        });
        let start = view.trace[0];
        let end = view.duty();
        let duty = format!("{}   {start} %   →   {end} %{rpm}", tr("Simulation"));
        s.text([l, y, cw, 28], duty, 16, 600, ACCENT);
        let temp = view
            .temp
            .map_or_else(String::new, |v| format!("   ·   {v} °C"));
        let hold = match view.wait {
            None => format!("   ·   {}", tr("Hystérésis")),
            Some(n) if n > 0 => format!("   ·   {} {n} s", tr("Délai")),
            _ => String::new(),
        };
        let target = view.target;
        let before = if view.base == target {
            String::new()
        } else {
            format!("{} % → ", view.base)
        };
        let summary = format!(
            "{}   {before}{target} %{temp}{hold}",
            tr("Consigne limitée")
        );
        s.meta([l, y + 30, cw, 24], summary);
    } else {
        let reason = if duration.is_some_and(|w| !sim.fits_duration(w)) {
            capacity_hint()
        } else if duration.is_some_and(|w| !sim.complete_duration(w, live)) {
            text(INCOMPLETE_HISTORY)
        } else if let Some(source) = sim.missing_sensor(p, data, live) {
            format!("{} · {}", tr("En attente du capteur"), source.title())
        } else if sim.program.wave == Wave::History
            && duration.is_none()
            && sim.accepts_temperature()
            && live.is_none_or(|v| {
                v.history.len() < (sim.response.seconds + sim.program.window - 1) as usize
                    || !sim.uses_recorded_input()
            })
        {
            text(INCOMPLETE_HISTORY)
        } else if sim.needs_rpm(data) {
            text("Vérifie le régime cible et l’étalonnage.")
        } else if sim.follows() {
            text("Aucun contrôle associé.")
        } else if duration.is_some() {
            text("Simulation indisponible.")
        } else {
            text("Courbe indisponible.")
        };
        s.fill([l, chart[1], cw, 1], LINE);
        s.hint([l, chart[1] + 16, cw, 29], reason);
        s.meta([l, chart[1] + 48, cw, 26], SIMULATION_ONLY);
    }
    let [l, t, cw, ch] = right;
    let tabs = [4, 0, 1, 2, 3].map(|n| {
        let (id, label) = TABS[n];
        (id, label, p.sim_tab == n)
    });
    s.tabs([l, t, cw, 34], 4, tabs);
    let step = ((ch - 94) / 8).clamp(40, 60);
    let row = |n: i32| [l, t + 47 + n * step, cw, 34];
    let footer = |i| parts([l, t + ch - 38, cw, 36], 3, i, 8);
    if let Some(seconds) = duration {
        s.title(row(0), TIME_AVERAGE);
        s.meta(row(1), "Aperçu seul");
        if let Some(limit) = limit {
            s.slider(4752, row(2), "Moyenne", Value::new(seconds, 1, limit, " s"))
                .when(limit > 1, "Limite atteinte.");
        }
        s.btn(558, footer(0), "Retour");
        s.btn(559, footer(1), "Annuler");
        return;
    }
    match p.sim_tab {
        0 => {
            for n in 3..10 {
                slider(s, row(n as i32 - 3), sim, n);
            }
        }
        1 => sources(s, sim, data, live, row),
        2 => response(s, sim, row),
        4 => curve::draw(s, sim, data, row),
        _ => calibration(s, sim, data, i, live, row),
    }
    s.btn(558, footer(0), "Retour")
        .explain("Retour au contrôle");
    s.btn(559, footer(1), "Réinitialiser")
        .when(
            p.drafts.contains_key(&(data.selected, i)),
            "Aucun réglage simulé à rétablir.",
        )
        .explain("Effacer ce brouillon et reprendre les valeurs importées");
    s.primary(4724, footer(2), "Enregistrer")
        .explain("Enregistrer les simulations de ce profil")
        .when(!data.demo, DEMO_ONLY);
}

fn sources(
    s: &mut Sheet,
    mut sim: Simulation,
    data: &Cooling,
    live: Live<'_>,
    row: impl Fn(i32) -> Area,
) {
    let active = sim.accepts_temperature();
    let automatic = !sim.manual;
    let selectable = active && !data.demo;
    let add = |s: &mut Sheet, id, n, label: &str, value: String, enabled| {
        let [x, y, w, h] = row(n);
        let offset = (w / 3).min(160);
        s.hint([x, y, offset - 8, h], label);
        s.combo(id, [x + offset, y, w - offset, h], label, value)
            .when(enabled, INACTIVE);
    };
    add(s, 4700, 0, "Combinaison", text(sim.mix.title()), automatic);
    if sim.mix == Mix::Follow {
        let name = sim
            .leader_label(data)
            .unwrap_or_else(|| text("Sans contrôle"));
        add(s, 4702, 1, "Contrôle associé", name, automatic);
        sim.slider(s, 4755, row(2)).when(automatic, INACTIVE);
        s.toggle(4756, row(3), "Proportionnel", sim.program.sync_proportional)
            .when(automatic, INACTIVE);
    } else {
        add(s, 4704, 1, "Source A", sim.source.title(), selectable);
        if sim.mix.dual() {
            let second = CurveRef::title(sim.second, data);
            add(s, 4701, 2, "Courbe B", second, active);
            add(s, 4705, 3, "Source B", sim.source_b.title(), selectable);
            sim.slider(s, 4710, row(4))
                .when(active && sim.source_b == Source::Fixed, INACTIVE);
        }
    }
    if active {
        let wave = sim.program.wave;
        add(s, 4751, 5, "Variation", text(wave.title()), true);
        sim.slider(s, 4752, row(6))
            .explain_if(wave == Wave::History, "Moyenne");
    }
    let preview = sim.accepts_file_preview(data);
    if data.demo || preview {
        let slot = if data.demo { 7 } else { 2 };
        s.btn(
            FILE_SENSOR_PREVIEW,
            row(slot),
            format!("{} .sensor…", tr("Aperçu")),
        )
        .explain(SIMULATION_ONLY)
        .when(preview, INACTIVE);
    }
    if data.demo {
        return;
    }
    for (n, input) in [Source::Cpu, Source::Gpu].into_iter().enumerate() {
        let [x, y, w, h] = parts(row(7), 2, n as i32, 10);
        s.meta([x, y, w - 65, h], input.title());
        let value = input
            .temperature(0, live)
            .map_or_else(|| "—".to_owned(), |v| format!("{v} °C"));
        s.right([x + w - 65, y, 65, h], value, 14, INK);
    }
}

fn response(s: &mut Sheet, mut sim: Simulation, row: impl Fn(i32) -> Area) {
    let active = sim.accepts_temperature();
    let band = active && matches!(sim.program.shape, Shape::Graph | Shape::Linear);
    let delay = band || active && sim.program.shape == Shape::Trigger;
    for (n, enabled) in [band, band, delay, delay, active].into_iter().enumerate() {
        sim.slider(s, 4711 + n as u32, row(n as i32))
            .when(enabled, INACTIVE);
    }
    s.toggle(
        4725,
        row(5),
        "Ignorer aux limites",
        sim.response.ignore_limits,
    )
    .when(band, INACTIVE);
    sim.slider(s, 4753, row(6)).when(active, INACTIVE);
    s.toggle(4754, row(7), "Proportionnel", sim.program.proportional)
        .when(active, INACTIVE);
}

fn calibration(
    s: &mut Sheet,
    mut sim: Simulation,
    data: &Cooling,
    i: usize,
    live: Live<'_>,
    row: impl Fn(i32) -> Area,
) {
    let (probes, current) = options(live, sim.probe);
    let title = current.map_or_else(|| text("En attente du capteur"), |n| probes[n].1.clone());
    s.combo(4703, row(0), "Sonde associée", title).when(
        sim.probe.is_some() || (probes.len() > 1 && inline::board_channel(data, i).is_some()),
        "En attente du capteur",
    );
    let live_rpm = inline::reading(data, i, sim, live).map_or_else(
        || "—".into(),
        |m| format!("{}   {} {}", m.source, m.rpm, tr("tr/min")),
    );
    let [x, y, w, h] = row(1);
    s.hint([x, y, w / 3, h], "Direct");
    s.right([x + w / 3, y, w - w / 3, h], live_rpm, 14, INK);
    s.fill([x, y + h + 4, w, 1], LINE);
    let custom = sim.custom.is_some();
    s.toggle(4726, row(2), "Étalonnage personnalisé", custom);
    if custom {
        sim.slider(s, 4716, row(3));
        sim.slider(s, 4717, row(4));
    } else {
        let cfg = &data.settings[ROOT]["Controls"][i];
        let (label, bounds) = details::rpm_summary(cfg);
        s.hint(row(3), label);
        if let Some([min, max]) = bounds {
            let (lo, hi, unit) = (tr("Minimum"), tr("Maximum"), tr("tr/min"));
            s.meta(row(4), format!("{lo} {min}   ·   {hi} {max} {unit}"));
        }
    }
    for (slot, index) in [5, 6].into_iter().enumerate() {
        let (name, value) = sim.input(index);
        s.slider(4730 + slot as u32, row(6 + slot as i32), name, value);
    }
}

type Probe = Option<[u32; 3]>;

fn options(live: Live<'_>, selected: Probe) -> (Vec<(Probe, String)>, Option<usize>) {
    let mut probes = vec![(None, text("Automatique"))];
    if let Some(board) = fresh_board(live) {
        probes.extend(
            board
                .fans
                .iter()
                .enumerate()
                .filter(|(_, fan)| fan.id.is_some())
                .map(|(i, fan)| (fan.id, format!("{} · {}", i + 1, fan.label))),
        );
    }
    let current = probes.iter().position(|(key, _)| *key == selected);
    (probes, current)
}

fn trace(dc: HDC, mut points: impl Iterator<Item = [i32; 2]>, r: i32, color: u32, dot: u32) {
    let Some(mut last) = points.next() else {
        return;
    };
    for next in points {
        line(dc, last, next, 2, color);
        last = next;
    }
    rounded(dc, [last[0] - r, last[1] - r, 2 * r, 2 * r], r, dot);
}

pub(in crate::ui::instruments) fn plot(dc: HDC, [x, y, w, h]: Area, d: &Desk, i: usize) {
    let p = &d.cooler;
    let Ok(data) = profile(p, i) else {
        return;
    };
    let sim = get(p, data, i);
    let Some(view) = sim.preview(p, data, i, super::super::live(d)) else {
        return;
    };
    let x0 = x + 46;
    let y0 = y + 10;
    let temps = &view.temperatures;
    let width = w - if temps.is_empty() { 58 } else { 111 };
    let height = h - 36;
    if width < 1 || height < 1 {
        return;
    }
    let x1 = x0 + width;
    let baseline = y + h - 22;
    let seconds = sim.response.seconds;
    let position = |second: i32, value: i32, low: i32, high: i32| {
        [
            x0 + second * width / seconds,
            y0 + (high - value) * height / (high - low),
        ]
    };
    for pct in [0, 50, 100] {
        let pt = position(0, pct, 0, 100);
        line(dc, pt, [x1, pt[1]], 1, CONTROL_LINE);
        end(dc, &format!("{pct} %"), [x, pt[1] - 10, 39, 20], 12, SOFT);
    }
    if let (Some(&min), Some(&max)) = (temps.iter().min(), temps.iter().max()) {
        // Axe indépendant pour la température filtrée. Les mélanges et les
        // décalages peuvent sortir de l’intervalle 0–100.
        let low = min.min(0);
        let high = max.max(100);
        for (v, y) in [(high, y0), (low, y0 + height)] {
            let area = [x1 + 8, y - 10, 56, 20];
            label(dc, &format!("{v} °C"), area, 12, 500, GOLD);
        }
        let points = temps
            .iter()
            .enumerate()
            .map(|(index, &temp)| position(index as i32 + 1, temp, low, high));
        trace(dc, points, 3, GOLD, GOLD);
    }
    let points = view
        .trace
        .iter()
        .enumerate()
        .map(|(second, &duty)| position(second as i32, duty, 0, 100));
    trace(dc, points, 4, ACCENT, INK);
    label(dc, "0 s", [x0, baseline, 64, 20], 12, 400, SOFT);
    end(
        dc,
        &format!("{seconds} s"),
        [x1 - 66, baseline, 66, 20],
        12,
        SOFT,
    );
}

impl Simulation {
    pub(super) fn missing_sensor(
        self,
        p: &Cooler,
        data: &Cooling,
        live: Live<'_>,
    ) -> Option<Source> {
        let selected = if self.follows() {
            let i = self.leader.filter(|&i| i < data.channels.len())?;
            get(p, data, i)
        } else {
            self
        };
        if !selected.accepts_temperature() {
            return None;
        }
        std::iter::once(selected.source)
            .chain(selected.mix.dual().then_some(selected.source_b))
            .find(|source| source.temperature(0, live).is_none())
    }

    fn accepts_file_preview(&self, data: &Cooling) -> bool {
        // Never combine a one-shot file with a recorded or live second input.
        self.accepts_temperature()
            && self.program.wave != Wave::History
            && (data.demo || self.mix == Mix::Single)
    }
}

fn file_preview(
    p: &Cooler,
    note: &mut String,
    choose: impl FnOnce() -> Result<Option<PathBuf>, String>,
) -> Result<(), String> {
    let FanView::Simulation(i) = p.view else {
        return Ok(());
    };
    let Ok(data) = profile(p, i) else {
        return Ok(());
    };
    let mut sim = get(p, data, i);
    if p.busy || p.sim_tab != 1 || !sim.accepts_file_preview(data) {
        return Ok(());
    }
    let Some(path) = choose()? else {
        return Ok(());
    };
    let c = crate::cooling::readings::file_sensor(&path)
        .ok_or("Fichier incompatible.")?
        .round() as i32;
    sim.source = Source::Fixed;
    sim.values[1] = c;
    let duty = sim
        .preview(p, data, i, None)
        .ok_or("Courbe indisponible.")?
        .duty();
    *note = format!("{} {c} °C · {} {duty} %", tr("Source A"), tr("Simulation"));
    Ok(())
}

fn leaders(p: &Cooler, data: &Cooling, i: usize) -> Vec<usize> {
    if p.drafts.iter().any(|(&(profile, _), draft)| {
        profile == data.selected && draft.leader == Some(i) && draft.mix == Mix::Follow
    }) {
        return Vec::new();
    }
    (0..data.channels.len())
        .filter(|&n| n != i && get(p, data, n).mix != Mix::Follow)
        .collect()
}

fn mix_curves<'a>(p: &'a Cooler, data: &'a Cooling) -> impl Iterator<Item = CurveRef> + 'a {
    let book = &p.local.catalog;
    (0..data.curves.len())
        .map(CurveRef::Imported)
        .filter(move |c| c.usable(data, book))
        .chain(book.ids().filter(move |_| !data.demo).map(CurveRef::Local))
}

fn apply_choice<T>(choice: Option<T>, target: &mut T) -> bool {
    let Some(value) = choice else { return false };
    *target = value;
    true
}

impl Simulation {
    fn toggle(&mut self, id: u32, tab: usize, data: &Cooling, i: usize) -> bool {
        let value = match (id, tab) {
            (4742, 4) if !self.manual && (!self.imported_rpm(data) || self.mix.dual()) => {
                &mut self.program.rpm
            }
            (4754, 2) if self.accepts_temperature() => &mut self.program.proportional,
            (4756, 1) if self.follows() => &mut self.program.sync_proportional,
            (4725, 2) if self.independent() => &mut self.response.ignore_limits,
            (4726, 3) => {
                self.custom = self.custom.is_none().then(|| {
                    let cfg = &data.settings[ROOT]["Controls"][i];
                    let hi = details::max_rpm(cfg).filter(|n| (1..=30000).contains(n));
                    [0, hi.unwrap_or(2000)]
                });
                return true;
            }
            _ => return false,
        };
        *value = !*value;
        true
    }

    fn edit_input(
        &mut self,
        hwnd: HWND,
        id: u32,
        d: &Desk,
        data: &Cooling,
        i: usize,
    ) -> Result<bool, String> {
        let p = &d.cooler;
        Ok(match (id, p.sim_tab) {
            (4701, 1) | (4760..=4761, 4) if !self.manual && self.mix.dual() => {
                let mut curves = Vec::new();
                let target = if id == 4701 {
                    &mut self.second
                } else {
                    curves.push(None);
                    &mut self.extra[(id - 4760) as usize]
                };
                curves.extend(mix_curves(p, data).map(Some));
                reject_if(curves.is_empty(), "Aucune courbe disponible")?;
                let title = |c| CurveRef::title(c, data);
                apply_choice(native::choose(hwnd, id, &curves, *target, title), target)
            }
            (4702, 1) if self.follows() => {
                let ids = leaders(p, data, i);
                reject_if(ids.is_empty(), "Aucun contrôle associé.")?;
                let current = self.leader.unwrap_or(data.channels.len());
                let leader = native::choose(hwnd, id, &ids, current, |k| &data.channels[k].name);
                apply_choice(leader.map(Some), &mut self.leader)
            }
            (4703, 3) => {
                let (probes, current) = options(super::super::live(d), self.probe);
                let selected = probes[current.unwrap_or(0)].0;
                let Some(probe) = native::choose_pair(hwnd, id, &probes, selected) else {
                    return Ok(false);
                };
                if probe.is_some()
                    && (inline::board_channel(data, i).is_none()
                        || p.drafts.iter().any(|(&(profile, ch), s)| {
                            profile == data.selected && ch != i && s.probe == probe
                        }))
                {
                    return Err("Association ambiguë".into());
                }
                self.probe = probe;
                true
            }
            (4704 | 4705, 1) if !data.demo && self.independent() => {
                let source = match id {
                    4704 => &mut self.source,
                    _ => &mut self.source_b,
                };
                let choice = native::choose(hwnd, id, &Source::ALL, *source, Source::title);
                apply_choice(choice, source)
            }
            _ => self.toggle(id, p.sim_tab, data, i),
        })
    }

    fn mix_tab(&self) -> usize {
        if self.mix == Mix::Single { 4 } else { 1 }
    }

    fn choose_mix(&mut self, hwnd: HWND, id: u32, tab: usize) -> Option<usize> {
        if id == 4740 {
            let (shape, mix) =
                native::choose(hwnd, id, &curve::MODES, self.mode(), curve::mode_title)?;
            self.program.shape = shape;
            if !mix.dual() || !self.mix.dual() {
                self.mix = mix;
            }
            return Some(self.mix_tab());
        }
        self.mix = native::choose(hwnd, id, &Mix::ALL, self.mix, |m| text(m.title()))?;
        if self.mix != Mix::Single {
            self.program.shape = Shape::Graph;
        }
        Some(tab)
    }

    fn complete_mix(&mut self, p: &Cooler, data: &Cooling, i: usize) -> Result<(), String> {
        if self.mix == Mix::Follow {
            let ids = leaders(p, data, i);
            self.leader = Some(
                self.leader
                    .filter(|k| ids.contains(k))
                    .or_else(|| ids.first().copied())
                    .ok_or("Aucun contrôle associé.")?,
            );
        } else if self.mix.dual() && self.second.is_none() {
            let imported = self.curve.map(CurveRef::Imported);
            let local = self.local.map(CurveRef::Local);
            self.second = mix_curves(p, data)
                .find(|&c| Some(c) != imported && Some(c) != local)
                .or(imported)
                .or(local);
        }
        Ok(())
    }
}

pub(in crate::ui::instruments::cooling) fn action(
    hwnd: HWND,
    d: &mut Desk,
    id: u32,
) -> Result<(), String> {
    let FanView::Simulation(i) = d.cooler.view else {
        return Ok(());
    };
    if id == FILE_SENSOR_PREVIEW {
        if d.page == 4 {
            file_preview(&d.cooler, &mut d.note, || {
                crate::ui::file_dialog::choose_as(hwnd, false, "Aperçu", "Source A", ".sensor")
            })?;
        }
        return Ok(());
    }
    if let Some(tab) = TABS.iter().position(|&(key, _)| key == id) {
        d.cooler.sim_tab = tab;
        return Ok(());
    }
    if id == 4724 {
        d.cooler.save_simulations(&studio::folder(true)?)?;
        d.note = text("Simulations enregistrées.");
        return Ok(());
    }
    let p = &d.cooler;
    let data = profile(p, i)?;
    let key = (data.selected, i);
    let mut sim = get(p, data, i);
    let mut tab = p.sim_tab;
    let changed = match (id, tab) {
        (4740, _) | (4700, 1) if !sim.manual => {
            let Some(next) = sim.choose_mix(hwnd, id, tab) else {
                return Ok(());
            };
            sim.complete_mix(p, data, i)?;
            tab = next;
            true
        }
        (4751, 1) if sim.accepts_temperature() => {
            let preview = sim.duration_view(data, i, sim.program.window);
            let mut names = Vec::from(Wave::ALL.map(|m| text(m.title())));
            if data.demo {
                names.truncate(3);
            } else if preview.is_some() {
                names.push(text(TIME_AVERAGE));
            }
            let selected = Wave::ALL.iter().position(|&w| w == sim.program.wave);
            let Some(n) = native::menu(hwnd, id, &names, selected) else {
                return Ok(());
            };
            if let Some(view) = preview.filter(|_| n == Wave::ALL.len()) {
                d.cooler.view = view;
                return Ok(());
            }
            sim.program.wave = Wave::ALL[n];
            true
        }
        (4757, 4) if sim.independent() => return sim.open(hwnd, &mut d.cooler),
        (4758, _) if !sim.manual => {
            d.cooler.sim_tab = sim.mix_tab();
            return Ok(());
        }
        _ => sim.edit_input(hwnd, id, d, data, i)?,
    };
    if changed {
        d.cooler.drafts.insert(key, sim);
        d.cooler.sim_tab = tab;
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn render(p: &Cooler) -> Sheet {
    let mut s = Sheet::new([950, 696], 4);
    s.work[1] += 66;
    s.work[3] -= 66;
    draw(&mut s, p, p.data.as_ref().unwrap(), 0, None);
    s
}

#[cfg(test)]
fn sources_fixture() -> Cooler {
    Cooler {
        data: Some(Cooling::example("Virtual fan", "Virtual curve")),
        view: FanView::Simulation(0),
        sim_tab: 1,
        ..Default::default()
    }
}

#[cfg(test)]
#[test]
fn duration_panel_hides_save_and_restores_the_draft_controls() {
    let mut p = sources_fixture();
    let data = p.data.as_mut().unwrap();
    data.demo = false;
    let key = (data.selected, 0);
    let mut sim = get(&p, p.data.as_ref().unwrap(), 0);
    sim.source = Source::Gpu;
    sim.program.wave = Wave::History;
    sim.program.window = 90;
    p.drafts.insert(key, sim);
    let state = |p: &Cooler| {
        let s = render(p);
        let average = s.control(4752).unwrap().range().unwrap();
        (
            s.control(4724).is_some_and(|w| w.enabled),
            average.current,
            average.unit,
        )
    };
    let before = state(&p);
    assert_eq!(before, (true, 90, ""));
    let check_title = |sheet: &Sheet, id, title: &str| {
        assert_eq!(
            sheet.control(id).unwrap().title.as_str(),
            tr(title).as_ref()
        );
    };
    check_title(&render(&p), 4752, "relevés");
    for (response, expected) in [
        (15, Some((76, 76, true))),
        (90, Some((1, 1, false))),
        (91, None),
    ] {
        p.drafts.get_mut(&key).unwrap().response.seconds = response;
        let saved = serde_json::to_vec(&p.drafts[&key]).unwrap();
        let draft = p.drafts[&key];
        let open = draft.duration_view(p.data.as_ref().unwrap(), 0, draft.program.window);
        assert_eq!(
            open.and_then(|view| view.average_duration(0)),
            expected.map(|(w, _, _)| w)
        );
        p.view = open.unwrap_or(FanView::TimeAverage(0, 90));
        super::change(&mut p, 4752, 120).unwrap();
        let view = render(&p);
        assert!(view.control(FILE_SENSOR_PREVIEW).is_none());
        assert_eq!(
            view.control(4752).map(|w| {
                let range = w.range().unwrap();
                assert_eq!(range.unit, " s");
                (range.current, range.hi, w.enabled)
            }),
            expected
        );
        if expected.is_some() {
            let message = tr("Historique incomplet. Vérifie la source et la durée.");
            assert!(texts(&view).any(|value| value == message.as_ref()));
        }
        assert!(view.control(4724).is_none() && view.control(4704).is_none());
        check_title(&view, 559, "Annuler");
        p.view.close_time_average();
        assert_eq!(state(&p), before);
        assert_eq!(serde_json::to_vec(&p.drafts[&key]).unwrap(), saved);
        if response == 91 {
            assert!(texts(&render(&p)).any(|value| value.contains("≤ 90 s")));
        }
    }
}

#[cfg(test)]
#[test]
fn file_sensor_preview_uses_one_explicit_sample_not_the_profile_path() {
    use std::fs;
    let mut p = sources_fixture();
    let control = |p: &Cooler| {
        let s = render(p);
        let c = s.control(FILE_SENSOR_PREVIEW)?;
        layout::assert_no_overlap(&s, c, s.dims);
        Some(c.enabled)
    };
    assert_eq!(control(&p), Some(true), "missing demo file preview");

    let file = std::env::temp_dir().join(format!("prisme-preview-{}.sensor", std::process::id()));
    fs::write(&file, b"0\n91").unwrap();
    let mut note = "Previous simulation".to_owned();
    let sample = |note: &mut String| file_preview(&p, note, || Ok(Some(file.clone())));
    sample(&mut note).unwrap();
    assert!(note.contains("0 °C") && note.ends_with("20 %"), "{note}");
    assert!(p.drafts.is_empty());
    assert_eq!(get(&p, p.data.as_ref().unwrap(), 0).values[1], 55);

    fs::write(&file, b"NaN").unwrap();
    assert!(sample(&mut note).is_err());
    let before = note.clone();
    crate::ui::prepare_click_note(&mut note, FILE_SENSOR_PREVIEW);
    file_preview(&p, &mut note, || Ok(None)).unwrap();
    assert_eq!(note, before);
    use crate::ui::file_dialog::dialog_title;
    for (language, expected) in [
        ("fr", "Prisme · Source A · Aperçu"),
        ("en", "Prisme · Source A · Preview"),
    ] {
        crate::i18n::test_language(language);
        assert_eq!(dialog_title("Source A", "Aperçu"), expected);
    }

    p.sim_tab = 2;
    file_preview(&p, &mut note, || {
        panic!("must not open a picker outside Sources")
    })
    .unwrap();
    p.sim_tab = 1;
    let data = p.data.as_mut().unwrap();
    data.demo = false;
    data.settings[ROOT]["File"] = "never-open.sensor".into();
    let key = (data.selected, 0);
    let mut draft = get(&p, p.data.as_ref().unwrap(), 0);
    draft.source = Source::Cpu;
    p.drafts.insert(key, draft);
    assert_eq!(control(&p), Some(true));
    fs::write(&file, b"55").unwrap();
    file_preview(&p, &mut note, || Ok(Some(file.clone()))).unwrap();
    assert!(note.contains("55 °C") && note.ends_with("45 %"), "{note}");
    assert!(p.drafts[&key].source == Source::Cpu);
    fs::remove_file(file).unwrap();

    for (mix, wave) in [(Mix::Single, Wave::History), (Mix::Mean, Wave::Step)] {
        draft.mix = mix;
        draft.program.wave = wave;
        p.drafts.insert(key, draft);
        assert!(control(&p).is_none_or(|enabled| !enabled));
        file_preview(&p, &mut note, || panic!("incompatible mode")).unwrap();
    }
    crate::ui::prepare_click_note(&mut note, 4720);
    assert!(note.is_empty());
}
