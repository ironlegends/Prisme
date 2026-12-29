//! Les cartes montrent les réglages importés, jamais une mesure de vitesse supposée.
use super::*;
use crate::cooling::{self, Cooling, ROOT};
use serde_json::Value as Json;
mod details;
mod inline;
#[cfg(prisme_live)]
pub(super) fn baseline(p: &Cooler, i: usize) -> Vec<[u16; 2]> {
    let Some(data) = p.data.as_ref().filter(|d| {
        !d.demo && d.current == "userConfig.json" && d.profiles.get(d.selected) == Some(&d.current)
    }) else {
        return vec![];
    };
    let (prefix, channel) = if i >= 4 {
        ("NVApiWrapper/0-GA102-A", i - 4)
    } else {
        ("/lpc/nct6796dr", crate::cooling::replay::direct::HEADERS[i])
    };
    let id = format!("{prefix}/fan/{channel}");
    let cfg = &data.settings[ROOT];
    let Some((_, index)) = crate::cooling::association(cfg, &id).ok().flatten() else {
        return vec![];
    };
    let item = &cfg["Controls"][index];
    if item["Identifier"] != format!("{prefix}/control/{channel}") {
        return vec![];
    }
    let Some(rows) = item["Calibration"].as_array() else {
        return vec![];
    };
    rows.iter()
        .take(101)
        .filter_map(|p| {
            let (pct, rpm) = (p[0].as_u64()?, p[1].as_u64()?);
            (pct <= 100 && rpm <= 30000 && p[2] == false).then_some([pct as u16, rpm as u16])
        })
        .collect()
}
pub(super) mod local;
pub(super) mod reference;
mod simulation;
pub(super) use details::curve_details;
pub(super) use inline::inline_change;
pub(in crate::ui) use simulation::{Plans, Simulation};
pub(super) use simulation::{change, plot as simulation_plot};

fn live(d: &Desk) -> simulation::Live<'_> {
    if d.cooler.data.as_ref().is_some_and(|data| data.demo)
        || d.cooler.view == FanView::Cards && d.cooler.card_step.is_some()
    {
        return None;
    }
    let now = archive::now();
    if now
        .checked_sub(d.last_sample?)
        .is_none_or(|age| age > SENSOR_HISTORY_GAP_S)
    {
        return None;
    }
    Some(simulation::Sample {
        metrics: d.history.back()?,
        now,
        history: &d.history,
        last: d.last_sample?,
    })
}

fn fresh_board(live: simulation::Live<'_>) -> Option<&crate::cooling::readings::Board> {
    let v = live?;
    v.metrics.board.as_ref().filter(|b| b.fresh(v.now))
}

fn prisme_board(live: simulation::Live<'_>) -> Option<&crate::cooling::readings::Board> {
    fresh_board(live).filter(|b| b.source == "Prisme")
}

const CHANNELS: usize = 6;
const CURVES: usize = 4;

#[cfg(test)]
#[test]
fn cooling_demo_is_opt_in_temporary_and_cannot_replace_a_real_profile() {
    let mut desk = Desk::new();
    desk.page = 4;
    desk.preferences.signal_view = false;
    let render = |d: &Desk| {
        let mut sheet = Sheet::new([950, 696], 4);
        fans(&mut sheet, d);
        sheet
    };
    let run = |d: &mut Desk, id| click(std::ptr::null_mut(), d, id).unwrap();
    desk.cooler.issue = "Unavailable".to_owned();
    desk.cooler.busy = true;
    assert!(render(&desk).control(4780).is_none_or(|c| !c.enabled));
    desk.cooler.busy = false;
    let home = render(&desk);
    assert!(home.control(99).unwrap().enabled && home.control(549).unwrap().enabled);
    assert!(home.control(4780).is_some_and(|c| c.enabled));
    run(&mut desk, 4780);
    let demo = desk.cooler.data.as_ref().unwrap();
    assert!(demo.origin().is_err() && demo.exportable.is_empty() && !demo.live);
    assert!(demo.channels.len() >= 2);
    let sheet = render(&desk);
    assert!(sheet.control(4450).is_none_or(|c| !c.enabled));
    run(&mut desk, 4360);
    change(&mut desk.cooler, 4718, 22).unwrap();
    assert!(render(&desk).control(4724).is_none_or(|c| !c.enabled));
    assert!(!desk.cooler.simulations_changed());
    assert!(
        desk.cooler.drafts[&(0, 0)]
            .preview(&desk.cooler, desk.cooler.data.as_ref().unwrap(), 0, None)
            .is_some()
    );
    run(&mut desk, 4781);
    assert!(desk.cooler.data.is_none() && desk.cooler.drafts.is_empty());
    assert_eq!(desk.cooler.issue, "Unavailable");
    desk.cooler.data = Some(Cooling {
        current: "Real.json".to_owned(),
        ..Default::default()
    });
    run(&mut desk, 4780);
    run(&mut desk, 4781);
    assert_eq!(desk.cooler.data.unwrap().current, "Real.json");
}

const SIMULATION_ONLY: &str = "Simulation uniquement. Les vitesses réelles ne changent pas.";
const DEMO_ONLY: &str = "Exemple fictif. Ni enregistrement ni export.";
const LOCAL_ONLY: &str = "Simulation locale uniquement. Aucun réglage envoyé ni exporté.";

impl Cooler {
    fn show_channel(&mut self, i: usize) {
        self.view = FanView::Channel(i);
        self.detail_page.set(0);
    }

    fn channel_click(&mut self, hwnd: HWND, id: u32) {
        let Some(data) = &self.data else { return };
        let current = match self.view {
            FanView::Settings if self.section == details::TRANSFER => self.detail_page.get(),
            FanView::Channel(i) if id == 554 => i,
            _ => return,
        };
        let channel = if id == 4166 {
            (current < data.channels.len()).then_some(current)
        } else {
            let names = data.channels.iter().map(|c| c.name.as_str());
            select_row(hwnd, id, current, names)
        };
        if let Some(i) = channel {
            if id == 554 && self.view == FanView::Settings {
                self.detail_page.set(i);
            } else {
                self.show_channel(i);
            }
        }
    }

    fn visible_curves<'a>(&self, slots: &'a [usize]) -> &'a [usize] {
        page(slots, self.curve_page, CURVES)
    }

    fn turn_page(&mut self, id: u32) {
        let index = match id {
            4160 | 4161 => {
                self.expanded.clear();
                &mut self.channel_page
            }
            4162 | 4163 => &mut self.curve_page,
            _ => self.detail_page.get_mut(),
        };
        *index = index.saturating_add_signed(if id.is_multiple_of(2) { -1 } else { 1 });
    }

    fn simulate(&mut self, i: usize, tab: usize) {
        self.view = FanView::Simulation(i);
        self.sim_tab = tab;
    }

    fn has_curves(&self, data: &Cooling) -> bool {
        !data.curves.is_empty() || self.local.catalog.ids().next().is_some()
    }
}

fn panels(s: &mut Sheet) -> [Area; 2] {
    let [x, y, w, h] = s.work;
    let col = (w - 14) / 2;
    let left = [x, y, col, h];
    let right = [x + col + 14, y, w - col - 14, h];
    [s.inspector(left, 16), s.inspector(right, 16)]
}

pub fn fans(s: &mut Sheet, d: &Desk) {
    let signal = d.preferences.cooling();
    if d.preferences.signal_view
        && let Some(reference) = signal
    {
        reference::draw(s, d, reference);
        return;
    }
    let p = &d.cooler;
    #[cfg(prisme_live)]
    if let Some(t) = &p.tuner {
        return super::tuning::draw(s, t, &p.deck);
    }
    #[cfg(prisme_live)]
    if p.deck.visible() {
        return p.deck.draw(s, p);
    }
    let [x, y, w, h] = s.work;
    let Some(data) = &p.data else {
        s.panel([x, y, w, 172]);
        s.bg = PANEL;
        s.title([x + 18, y + 12, w - 250, 27], "Courbes de ventilation");
        #[cfg(prisme_live)]
        s.btn(6500, [x + w - 346, y + 9, 114, 34], "En direct");
        #[cfg(prisme_live)]
        s.primary(4190, [x + w - 220, y + 9, 202, 34], "Courbes actives")
            .when(!p.busy, "Opération en cours");
        s.hint(
            [x + 18, y + 45, w - 36, 26],
            if p.busy {
                "Import en cours…"
            } else if !p.issue.is_empty() {
                &p.issue
            } else {
                "Aucun profil disponible."
            },
        );
        s.meta(
            [x + 18, y + 73, w - 36, 24],
            "Importe les profils installés ou choisis un fichier JSON.",
        );
        s.btn(99, [x + 18, y + 112, 180, 36], "Relire les profils");
        s.btn(549, [x + 208, y + 112, 180, 36], "Importer un fichier");
        s.btn(4780, [x + 398, y + 112, 260, 36], "Simulation fictive")
            .explain(DEMO_ONLY);
        if p.busy {
            for c in s.controls.iter_mut().rev().take(3) {
                c.enabled = false;
            }
        }
        if signal.is_some() {
            s.link(
                4250,
                [x + 18, y + 187, 320, 36],
                "Ouvrir les courbes SignalRGB",
                "\u{E9D9}",
            );
        }
        return;
    };
    let start = s.controls.len();
    let timed = matches!(p.view, FanView::TimeAverage(..));
    let editor_tab = matches!(p.view, FanView::Editor | FanView::Local);
    let settings_tab = p.view == FanView::Settings;
    s.tab(550, [x, y, 92, 34], "Cartes", !editor_tab && !settings_tab);
    s.tab(548, [x + 96, y, 104, 34], "Éditeur", editor_tab);
    s.tab(551, [x + 204, y, 106, 34], "Réglages", settings_tab);
    let profile = [x + 328, y, w - 620, 34];
    if data.demo {
        s.btn(4781, profile, "Fermer").explain("Simulation fictive");
    } else {
        let name = index_text(&data.profiles, data.selected);
        s.combo(544, profile, "Profil à consulter", name);
    }
    s.link(99, [x + w - 282, y, 141, 34], "Réimporter", "\u{E72C}")
        .explain("Relire les profils installés");
    s.btn(549, [x + w - 135, y, 135, 34], "Fichier JSON…")
        .explain("Importer un profil dans la bibliothèque locale");
    let live = live(d);
    let state = status(d, data, live, timed);
    let active = cfg!(prisme_live) && !data.demo && !timed;
    let reserve = if active { 292 } else { 0 };
    if active {
        s.btn(4190, [x + w - 285, y + 37, 171, 27], "Courbes actives");
        s.primary(6500, [x + w - 108, y + 37, 108, 27], "En direct");
    }
    let tone = if !p.issue.is_empty() || p.modified() {
        GOLD
    } else {
        SOFT
    };
    let status_width = w - 215 - reserve;
    s.text([x, y + 38, status_width, 24], state, 13, 400, tone);
    let right = |offset, height| [x + status_width, y + offset, 215, height];
    if !data.demo && signal.is_some() {
        s.link(4250, right(36, 28), "Référence SignalRGB", "\u{E9D9}")
            .explain("Ouvrir les courbes SignalRGB");
    } else {
        let (name, color) = if data.demo {
            ("Simulation fictive", GOLD)
        } else if prisme_board(live).is_some() {
            ("Prisme · 6/6", SOFT)
        } else {
            ("Configuration importée", MUTED)
        };
        s.right(right(38, 24), name, 13, color);
    }
    let old = s.work;
    s.work = [x, y + 66, w, h - 66];
    match p.view {
        FanView::Cards => cards(s, p, data, live),
        FanView::Editor => editor(s, p, data),
        FanView::Local => local::draw(s, &p.local),
        FanView::Channel(i) => details::channel(s, p, data, i),
        FanView::Simulation(i) | FanView::TimeAverage(i, _) => {
            simulation::draw(s, p, data, i, live)
        }
        FanView::Settings => details::settings(s, p, data, live),
    }
    s.work = old;
    if p.busy || timed {
        for c in &mut s.controls[start..] {
            c.enabled &= !p.busy && matches!(c.id, 4752 | 558 | 559);
        }
    }
}

fn status(d: &Desk, data: &Cooling, live: simulation::Live<'_>, timed: bool) -> String {
    let p = &d.cooler;
    let cards = p.view == FanView::Cards;
    let local_cards = cards && (!p.expanded.is_empty() || !p.drafts.is_empty());
    let state: &str = if p.busy {
        "Import ou opération en cours…"
    } else if timed {
        "Aperçu seul · Lecture seule"
    } else if !data.demo
        && cards
        && !local_cards
        && p.card_step.is_none()
        && !p.modified()
        && (p.issue.is_empty() || p.issue == data.notice)
        && let Some(v) = live
        && let Some(b) = prisme_board(live)
    {
        let cpu = b.cpu_temp_c.unwrap_or_default();
        let gpu = v
            .metrics
            .gpu_temp_c
            .map_or_else(|| "—".to_string(), |t| format!("{t} °C"));
        return format!("Prisme   ·   6/6   ·   CPU {cpu} °C   ·   GPU {gpu}");
    } else if !p.issue.is_empty() {
        &p.issue
    } else if cards && p.card_step.is_some() {
        use crate::i18n::tr;
        return format!(
            "{} → {}   ·   {}",
            tr("Consigne"),
            tr("Vitesse simulée"),
            tr(SIMULATION_ONLY)
        );
    } else if data.demo {
        DEMO_ONLY
    } else if p.view == FanView::Local {
        SIMULATION_ONLY
    } else if p.view == FanView::Editor && p.selected().is_some() && !p.editable() {
        data.export_reason(p.curve)
    } else if matches!(p.view, FanView::Simulation(_)) || local_cards {
        LOCAL_ONLY
    } else if p.modified() {
        "Brouillon local. Tes modifications restent dans l’éditeur."
    } else if cards && let Some(note) = source_note(p, data, live) {
        note
    } else if p.view == FanView::Settings
        && live.is_none()
        && !d.needs_sensors(true, cfg!(feature = "studio-lab"))
    {
        // Sans relevé demandé ici, seul le suivi en arrière-plan alimente la carte mère.
        "Active Suivi en arrière-plan pour lire la carte mère."
    } else if data.profiles.get(data.selected) == Some(&data.current) {
        "Profil actif à l’import. Les vitesses indiquées proviennent de l’étalonnage."
    } else {
        "Aperçu du profil. Les vitesses réelles ne changent pas."
    };
    state.to_owned()
}

fn source_note(p: &Cooler, data: &Cooling, live: simulation::Live<'_>) -> Option<&'static str> {
    let metrics = live?.metrics;
    let mut channels = 0..data.channels.len();
    if fresh_board(live).is_some()
        && channels.clone().any(|i| {
            inline::board_channel(data, i).is_some()
                && inline::reading(data, i, simulation::get(p, data, i), live).is_some()
        })
    {
        return Some("Les tr/min en direct indiquent leur source. Max. vient de l’étalonnage.");
    }
    (metrics.gpu_rpm.is_some()
        && metrics.gpu_fans.len() == 2
        && channels.any(|i| inline::gpu_channel(data, i).is_some()))
    .then_some("NVML indique des consignes (% et tr/min), pas la rotation réelle.")
}

fn channels(data: &Cooling, hidden: bool) -> Vec<usize> {
    data.channels
        .iter()
        .enumerate()
        .filter_map(|(i, c)| (hidden || !c.hidden).then_some(i))
        .collect()
}
fn curves(data: &Cooling, p: &Cooler) -> Vec<usize> {
    (0..data.curves.len())
        .filter(|&i| p.show_hidden || data.settings[ROOT]["FanCurves"][i]["IsHidden"] != true)
        .chain(
            p.local
                .catalog
                .ids()
                .filter(|_| !data.demo)
                .map(|i| data.curves.len() + i),
        )
        .collect()
}

#[cfg(test)]
pub(super) fn texts(sheet: &Sheet) -> impl Iterator<Item = &str> {
    sheet.marks.iter().filter_map(|mark| match mark {
        Mark::Text(_, value, ..) => Some(value.as_str()),
        _ => None,
    })
}

fn page<T>(list: &[T], index: usize, count: usize) -> &[T] {
    list.chunks(count).nth(index).unwrap_or_default()
}

fn pager(s: &mut Sheet, id: u32, [x, y, w, ..]: Area, selected: usize, total: usize) {
    if total <= 1 {
        return;
    }
    s.ico(id, [x + w - 134, y, 32, 32], "Précédent", "\u{E76B}")
        .when(selected > 0, "Première page");
    s.right(
        [x + w - 100, y, 57, 32],
        format!("{} / {total}", selected + 1),
        13,
        SOFT,
    );
    s.ico(id + 1, [x + w - 32, y, 32, 32], "Suivant", "\u{E76C}")
        .when(selected + 1 < total, "Dernière page");
}

fn cards(s: &mut Sheet, p: &Cooler, data: &Cooling, live: simulation::Live<'_>) {
    let [x, y, w, h] = s.work;
    let controls = channels(data, p.show_hidden);
    let graphs = curves(data, p);
    let active = page(&controls, p.channel_page, CHANNELS);
    let visible = p.visible_curves(&graphs);
    let columns = if active.len() > 4 && w < 1530 {
        3
    } else {
        active.len().max(1) as i32
    };
    let rows = active.len().max(1).div_ceil(columns as usize) as i32;
    let expanded_row = p.expanded.first().map(|&slot| slot as i32 / columns);
    let top = y + 38;
    let (get_h, graph_height) = inline::heights(h, rows, expanded_row);
    let row_y = |row| top + (0..row).map(|i| get_h(i) + 10).sum::<i32>();
    let next = row_y(rows);
    s.title([x, y, 140, 31], format!("Contrôles   {}", controls.len()));
    let pages = controls.len().div_ceil(CHANNELS);
    let toggle = x + w - 194 - if pages > 1 { 146 } else { 0 };
    let trial = p.card_step.is_some();
    s.toggle(4782, [x + 144, y, 144, 32], "Simulation", trial)
        .explain(SIMULATION_ONLY);
    if let Some([temp, seconds]) = p.card_step {
        let width = (toggle - x - 392).min(300);
        let temperature = Value::new(temp, 0, 120, " °C");
        let duration = Value::new(seconds, 1, 120, " s");
        s.range(4783, [x + 296, y, width, 32], "Température", temperature);
        s.number(4784, [x + 304 + width, y, 76, 32], "Durée", duration)
            .explain("Durée en secondes");
    }
    s.toggle(552, [toggle, y, 194, 32], "Cartes masquées", p.show_hidden)
        .explain("Afficher aussi les contrôles et les courbes masqués");
    pager(s, 4160, s.work, p.channel_page, pages);
    s.bg = PANEL;
    if active.is_empty() {
        s.hint(
            [x, top, w, 42],
            "Aucun contrôle visible. Affiche les cartes masquées.",
        );
    }
    for (slot, &index) in active.iter().enumerate() {
        let row = slot as i32 / columns;
        let mut card_h = get_h(row);
        if expanded_row == Some(row) && !p.expanded.contains(&slot) {
            card_h = card_h.min(145);
        }
        let col = slot as i32 % columns;
        let area = parts([x, row_y(row), w, card_h], columns, col, 10);
        inline::card(s, p, data, index, slot as u32, area, live);
    }
    s.bg = BG;
    s.title([x, next, 230, 32], format!("Courbes   {}", graphs.len()));
    if graph_height == 0 {
        s.link(
            4350,
            [x + w - 240, next, 240, 32],
            "Afficher les courbes",
            "\u{E70E}",
        );
        return;
    }
    if !data.demo {
        let local = &p.local;
        let draft = local.dirty();
        let label = state_label(draft, "Brouillon", "Ajouter une courbe");
        let reason = state_label(
            local.unavailable,
            "Courbe indisponible.",
            "Limite atteinte.",
        );
        s.link(4450, [x + w - 202, next, 202, 32], label, "\u{E710}")
            .when(!local.unavailable && (draft || !local.full()), reason);
    }
    pager(
        s,
        4162,
        [x, next, w - 214, 32],
        p.curve_page,
        graphs.len().div_ceil(CURVES),
    );
    s.bg = PANEL;
    let row = [x, next + 38, w, graph_height];
    if visible.is_empty() {
        s.hint(
            [x, next + 40, w, 42],
            "Aucune courbe visible dans ce profil.",
        );
    }
    for (slot, &i) in visible.iter().enumerate() {
        let a @ [l, t, cw, ch] = parts(row, visible.len() as i32, slot as i32, 10);
        let header = |s: &mut Sheet, name: &str, source: &str| {
            s.panel(a);
            s.link(
                4140 + slot as u32,
                [l + 6, t + 6, cw - 12, 32],
                name,
                "\u{E9D9}",
            )
            .explain("Consulter la courbe dans l’éditeur");
            s.meta([l + 14, t + 39, cw - 28, 20], source);
        };
        let edit = 4170 + slot as u32;
        let rect = [l + cw - 99, t + 59, 90, 25];
        let count = [l + 14, t + 61, cw - 102, 20];
        let point_count = |n: usize| format!("{n} points");
        let Some(item) = data.curves.get(i) else {
            let id = i - data.curves.len();
            if let Some(points) = p.local.catalog.get(id) {
                header(s, &local::label(id), "Simulation");
                s.meta(count, point_count(points.len()));
                s.quiet(edit, rect, "Modifier");
            }
            continue;
        };
        let cfg = &data.settings[ROOT]["FanCurves"][i];
        header(s, &item.name, details::source(cfg));
        if item.points.is_empty() {
            s.hint([l + 14, t + 60, cw - 28, ch - 74], "Réglages importés");
            continue;
        }
        let state = if p.curve == i && p.modified() {
            "Brouillon"
        } else if data.can_export(&item.name) {
            "Modifier"
        } else {
            "Consulter"
        };
        s.text(count, point_count(item.points.len()), 13, 500, SOFT);
        s.quiet(edit, rect, state).explain("Voir la courbe");
    }
    s.art(row, Surface::Fans);
}

pub(super) fn previews(dc: HDC, row: Area, p: &Cooler, data: &Cooling) {
    let list = curves(data, p);
    let active = p.visible_curves(&list);
    for (slot, &i) in active.iter().enumerate() {
        let [x, y, w, h] = parts(row, active.len() as i32, slot as i32, 10);
        let (points, max_temp) = if i >= data.curves.len() {
            let local = p.local.catalog.get(i - data.curves.len());
            (local.unwrap_or_default(), 120.)
        } else if p.curve == i {
            (p.points.as_slice(), 100.)
        } else {
            (data.curves[i].points.as_slice(), 100.)
        };
        if points.is_empty() {
            continue;
        }
        let area @ [l, t, width, height] = [x + 14, y + 89, w - 28, h - 104];
        let to_screen = |[temp, pct]: [f32; 2]| {
            [
                l + (width as f32 * temp.clamp(0., max_temp) / max_temp).round() as i32,
                t + height - (height as f32 * pct.clamp(0., 100.) / 100.).round() as i32,
            ]
        };
        let path = points.iter().map(|&pt| Some(to_screen(pt)));
        under_curve(dc, area, path, ACCENT);
        for pair in points.windows(2) {
            line(dc, to_screen(pair[0]), to_screen(pair[1]), 2, ACCENT);
        }
        for &pt in points {
            let [u, v] = to_screen(pt);
            rounded(dc, [u - 2, v - 2, 5, 5], 2, INK);
        }
    }
}

fn picker(hwnd: HWND) -> Result<Option<std::path::PathBuf>, String> {
    file_dialog::open(
        hwnd,
        "Importer un fichier",
        "JSON · *.json\0*.json\0",
        None,
        "Chemin incomplet.",
    )
}

fn confirm(hwnd: HWND, prompt: &str) -> bool {
    actions::ask(hwnd, "Prisme · Cooling", prompt)
}

fn discard(hwnd: HWND, p: &Cooler) -> bool {
    !p.modified()
        || confirm(
            hwnd,
            "Quitter cette courbe sans exporter les points modifiés ?",
        )
}
fn open_curve(hwnd: HWND, p: &mut Cooler, index: usize) {
    if index != p.curve {
        if !discard(hwnd, p) {
            return;
        }
        p.curve = index;
        p.reset();
    }
    p.view = FanView::Editor;
}
fn select_row<S: AsRef<str>>(
    hwnd: HWND,
    id: u32,
    current: usize,
    labels: impl Iterator<Item = S>,
) -> Option<usize> {
    native::menu(hwnd, id, &labels.collect::<Vec<_>>(), Some(current))
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    if matches!(d.cooler.view, FanView::TimeAverage(..)) {
        if matches!(id, 558 | 559) {
            d.cooler.view.close_time_average();
        }
        return Ok(());
    }
    if matches!(id, 4780 | 4781) {
        let p = &mut d.cooler;
        if p.busy {
            return Ok(());
        }
        if id == 4780 && p.data.is_none() && p.drafts.is_empty() {
            let mut data =
                Cooling::example(&crate::i18n::tr("Contrôle"), &crate::i18n::tr("Courbe"));
            data.notice = std::mem::take(&mut p.issue);
            p.data = Some(data);
            p.profile_changed();
        } else if id == 4781 && p.data.as_ref().is_some_and(|v| v.demo) {
            if let Some(data) = p.data.take()
                && p.issue.is_empty()
            {
                p.issue = data.notice;
            }
            p.drafts.clear();
            p.profile_changed();
        }
        return Ok(());
    }
    if d.cooler.data.as_ref().is_some_and(|data| data.demo)
        && matches!(id, 544 | 4450..=4459 | 4724)
    {
        return Ok(());
    }
    match id {
        4450..=4459 => return local::click(hwnd, d, id),
        4250..=4255 => return reference::click(hwnd, d, id),
        _ => reject_if(d.cooler.busy, "Opération en cours.")?,
    }
    let p = &mut d.cooler;
    match id {
        4782 if p.view == FanView::Cards && p.data.is_some() => {
            p.card_step = p.card_step.is_none().then_some([40, 15]);
        }
        4700..=4899 => return simulation::action(hwnd, d, id),
        4300..=4425 | 4500..=4645 => return inline::click(hwnd, p, id),
        549 => {
            if let Some(path) = picker(hwnd)?
                && ((!p.modified() && !p.simulations_changed())
                    || confirm(
                        hwnd,
                        "Importer ce fichier et abandonner les brouillons de courbe et de simulation ?",
                    ))
            {
                d.job(Job::ImportFans(path));
            }
        }
        _ => return navigate(hwnd, p, id),
    }
    Ok(())
}

fn curve_choice(hwnd: HWND, p: &Cooler, data: &Cooling, id: u32) -> Result<Option<usize>, String> {
    Ok(match id {
        541 => {
            let labels = data.curves.iter().map(|c| {
                if data.can_export(&c.name) {
                    c.name.clone()
                } else {
                    format!("{}   ·   {}", c.name, crate::i18n::text("Lecture seule"))
                }
            });
            select_row(hwnd, id, p.curve, labels)
        }
        555 => match p.view {
            FanView::Channel(i) => data.curve_for(i),
            _ => None,
        },
        4140..=4159 | 4170..=4173 => {
            let slots = curves(data, p);
            let slot = id - if id >= 4170 { 4170 } else { 4140 };
            Some(
                *p.visible_curves(&slots)
                    .get(slot as usize)
                    .ok_or("Courbe indisponible.")?,
            )
        }
        _ => None,
    })
}

fn navigate(hwnd: HWND, p: &mut Cooler, id: u32) -> Result<(), String> {
    let data = p.data.as_ref().ok_or("Aucun profil disponible.")?;
    match id {
        542 => {
            let labels = p
                .points
                .iter()
                .map(|[t, v]| format!("{t:.1} °C   ·   {v} %").replace('.', ","));
            p.point = select_row(hwnd, id, p.point, labels).unwrap_or(p.point);
        }
        544 => {
            let labels = data.profiles.iter().enumerate().map(|(i, name)| {
                if data.unavailable.contains(&i) {
                    format!("{} · {name}", crate::i18n::text("Incompatible"))
                } else {
                    name.clone()
                }
            });
            if let Some(i) = select_row(hwnd, id, data.selected, labels)
                && i != data.selected
            {
                data.check_profile(i)?;
                if !discard(hwnd, p) {
                    return Ok(());
                }
                p.data.as_mut().ok_or("Profil absent.")?.select(i)?;
                p.profile_changed();
            }
        }
        548 => p.view = FanView::Editor,
        550 => p.view = FanView::Cards,
        551 => {
            p.view = FanView::Settings;
            p.detail_page.set(0);
        }
        552 => {
            p.expanded.clear();
            p.show_hidden = !p.show_hidden;
            p.channel_page = 0;
            p.curve_page = 0;
        }
        553 => {
            if let Some(i) = native::menu(hwnd, id, &details::SECTIONS, Some(p.section)) {
                p.section = i;
                p.detail_page.set(0);
            }
        }
        554 | 4166 => p.channel_click(hwnd, id),
        556..=559 => simulation::click(hwnd, p, id)?,
        4100..=4119 => p.show_channel(inline::slot_index(p, (id - 4100) as usize)?),
        4120..=4139 => {
            let i = inline::slot_index(p, (id - 4120) as usize)?;
            let sim = simulation::get(p, data, i);
            if sim.custom_mode() {
                p.simulate(i, if sim.follows() { 1 } else { 4 });
            } else {
                sim.open(hwnd, p)?;
            }
        }
        4160..=4165 => p.turn_page(id),
        _ => {
            if let Some(i) = curve_choice(hwnd, p, data, id)? {
                if i >= data.curves.len() {
                    return local::open(hwnd, p, i - data.curves.len());
                }
                open_curve(hwnd, p, i);
            }
        }
    }
    Ok(())
}
