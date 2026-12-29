//! Réglages des cartes de contrôle. Toutes les écritures restent dans le brouillon de simulation.
use super::*;
use crate::i18n;
use simulation::get;

const EXPANDED: i32 = 253;
const HEADER: i32 = 100;
const FIELDS: [usize; 6] = [3, 4, 5, 6, 7, 8];

pub(super) fn heights(h: i32, rows: i32, expanded: Option<i32>) -> (impl Fn(i32) -> i32, i32) {
    let graph = if rows == 2 {
        (h * 35 / 100).clamp(134, 263)
    } else {
        (h * 45 / 100).clamp(163, 328)
    };
    let regular = ((h - graph - 90 - (rows - 1) * 10) / rows).clamp(98, 190);
    let compact = regular.clamp(98, 113);
    let height = move |i| match expanded {
        Some(row) if row == i => EXPANDED,
        Some(_) => compact,
        None => regular,
    };
    let available = h - 76 - (0..rows).map(|i| height(i) + 10).sum::<i32>();
    let graph = if available < 128 {
        0
    } else {
        available.min(328)
    };
    (height, graph)
}

fn live_pair<'a>(data: &'a Cooling, index: usize, prefix: &str) -> Option<(&'a str, &'a str)> {
    if data.demo || data.profiles.get(data.selected) != Some(&data.current) {
        return None;
    }
    let fc = &data.settings[ROOT];
    let cfg = &fc["Controls"][index];
    let id = cfg["PairedFanSensor"]["Identifier"].as_str()?;
    let control = cfg["Identifier"].as_str()?;
    if !id.starts_with(prefix) || !control.starts_with(prefix) {
        return None;
    }
    let (_, assigned) = crate::cooling::association(fc, id).ok()??;
    (assigned == index).then_some((id, control))
}

pub(super) fn gpu_channel(data: &Cooling, index: usize) -> Option<usize> {
    data.live.then_some(())?;
    gpu_index(data, index)
}
fn gpu_index(data: &Cooling, index: usize) -> Option<usize> {
    let gpu = "NVApiWrapper/0-GA102-A/";
    let (sensor, control) = live_pair(data, index, gpu)?;
    match (&sensor[gpu.len()..], &control[gpu.len()..]) {
        ("fan/0", "control/0") => Some(0),
        ("fan/1", "control/1") => Some(1),
        _ => None,
    }
}

pub(super) fn board_channel(data: &Cooling, index: usize) -> Option<&str> {
    data.live.then_some(())?;
    live_pair(data, index, "/lpc/").map(|(sensor, _)| sensor)
}

pub(super) struct Reading {
    pub source: &'static str,
    pub rpm: u32,
    duty: Option<u32>,
}

pub(super) fn reading(
    data: &Cooling,
    i: usize,
    sim: Simulation,
    live: simulation::Live<'_>,
) -> Option<Reading> {
    let m = live?.metrics;
    // The protected controller publishes real readings even after uninstall.
    // Cached profiles stay read-only. Only exact qualified pairs get readings.
    let board = fresh_board(live);
    let owned = board.is_some_and(|b| b.source == "Prisme") && data.current == "userConfig.json";
    if let Some(k) = if owned {
        gpu_index(data, i)
    } else {
        gpu_channel(data, i)
    } {
        return Some(Reading {
            source: "NVML ≈",
            rpm: m.gpu_rpm?[k],
            duty: (m.gpu_fans.len() == 2).then(|| m.gpu_fans[k]),
        });
    }
    let id = if owned {
        let (sensor, control) = live_pair(data, i, "/lpc/nct6796dr/")?;
        if sensor.strip_prefix("/lpc/nct6796dr/fan/")?
            != control.strip_prefix("/lpc/nct6796dr/control/")?
        {
            return None;
        }
        sensor
    } else {
        board_channel(data, i)?
    };
    let board = board?;
    let rpm = match sim.probe {
        Some(key) => board.fans.iter().find(|f| f.id == Some(key))?.rpm,
        None => board.paired(id)?,
    };
    Some(Reading {
        source: board.source,
        rpm,
        duty: None,
    })
}

pub(super) fn card(
    s: &mut Sheet,
    p: &Cooler,
    data: &Cooling,
    i: usize,
    slot: u32,
    a @ [x, y, w, h]: Area,
    live: simulation::Live<'_>,
) {
    let ch = &data.channels[i];
    let cfg = &data.settings[ROOT]["Controls"][i];
    let draft = p.drafts.contains_key(&(data.selected, i));
    let sim = get(p, data, i);
    let open = p.expanded.contains(&(slot as usize));
    let height = if open { HEADER } else { h };
    s.panel(a);
    let header = |offset| [x + w - offset, y + 4, 30, 30];
    let title = [x + 5, y + 4, w - 74, 30];
    s.link(4100 + slot, title, &ch.name, "\u{E9D9}")
        .explain("Voir le contrôle, sa sonde et son étalonnage");
    s.ico(4360 + slot, header(68), "Simuler", "\u{E768}")
        .explain("Réglages de simulation");
    s.ico(4310 + slot, header(36), "Options du contrôle", "\u{E712}");
    let t = y + 36;
    let switch = if w < 236 { 89 } else { 101 };
    let enabled = ch.enabled || draft;
    let label = if !enabled {
        "Inactif"
    } else if sim.manual {
        "Manuel"
    } else {
        "Auto"
    };
    let mode = [x + 7, t, switch, 28];
    s.toggle(4330 + slot, mode, label, !sim.manual && enabled)
        .explain(LOCAL_ONLY);
    let l = x + switch + 14;
    let right = x + w - 9;
    if sim.manual {
        let duty = Value::new(sim.values[0], 0, 100, " %");
        s.number(4340 + slot, [l, t, right - l, 28], "Consigne", duty)
            .explain("Vitesse simulée");
    } else {
        if let Some(name) = sim.label(data) {
            s.quiet(4120 + slot, [l, t, right - l - 29, 28], &name)
                .explain("Ouvrir la courbe associée");
        } else {
            s.meta([l, t, right - l - 29, 28], "Sans courbe");
        }
        s.ico(
            4320 + slot,
            [right - 28, t, 28, 28],
            "Choisir la courbe simulée",
            "\u{E70D}",
        )
        .when(p.has_curves(data), "Aucune courbe disponible");
    }
    s.fill([l, t + 27, right - l, 1], CONTROL_LINE);
    if height >= 127 {
        let probe = details::pairing(data, i);
        s.verbatim([x + 13, t + 34, w - 26, 20], probe, 13, 400, SOFT);
    }
    if height >= 158 {
        let start = i18n::tr("Démarrage");
        let stop = i18n::tr("Arrêt");
        let thresholds = format!(
            "{start} {} %   ·   {stop} {} %",
            sim.values[5], sim.values[6]
        );
        s.meta([x + 13, t + 56, w - 26, 22], thresholds);
    }
    let base = y + height - 32;
    let trial = p.card_step.is_some();
    let left = if trial {
        w - 51
    } else {
        (w * 35 / 100).clamp(66, 141)
    };
    let reading = reading(data, i, sim, live);
    let value = if trial {
        sim.preview(p, data, i, None).map_or_else(
            || "—".into(),
            |v| format!("{} % → ≈ {} %", v.base, v.duty()),
        )
    } else if draft {
        sim.preview(p, data, i, live)
            .map_or_else(|| i18n::text("Simulation"), |v| format!("≈ {} %", v.duty()))
    } else if let Some(speed) = reading.as_ref().and_then(|r| r.duty) {
        format!("{speed} %")
    } else {
        // Never display an imported lower bound as a live percentage.
        #[cfg(prisme_live)]
        if reading.is_some()
            && sim.probe.is_none()
            && let Some(live) = &p.deck.live
            && let Some((id, _)) = live_pair(data, i, "/lpc/nct6796dr/")
            && let Some(k) = crate::cooling::replay::direct::HEADERS
                .iter()
                .position(|n| id == format!("/lpc/nct6796dr/fan/{n}"))
        {
            format!("{} %", live.frame.duty[k])
        } else {
            "—".into()
        }
        #[cfg(not(prisme_live))]
        {
            "—".into()
        }
    };
    let tone = if draft || trial { GOLD } else { SOFT };
    s.text([x + 12, base, left, 26], value, 14, 600, tone);
    if !trial {
        let rpm = if let Some(reading) = reading {
            format!("{} {} {}", reading.source, reading.rpm, i18n::tr("tr/min"))
        } else {
            details::max_rpm(cfg).map_or_else(
                || i18n::text("Non étalonné"),
                |n| format!("{} {n} {}", i18n::tr("Max."), i18n::tr("tr/min")),
            )
        };
        s.right([x + left + 11, base, w - left - 49, 26], rpm, 13, INK);
    }
    s.ico(
        4300 + slot,
        [x + w - 36, base, 30, 26],
        state_label(open, "Replier le contrôle", "Déplier le contrôle"),
        if open { "\u{E70E}" } else { "\u{E70D}" },
    );
    if !open {
        return;
    }
    s.fill([x + 12, y + HEADER - 1, w - 24, 1], LINE);
    let col = (w - 30) / 2;
    for (j, &index) in FIELDS.iter().enumerate() {
        let (name, value) = sim.input(index);
        let amount = sim.values[index];
        let l = x + 10 + (j % 2) as i32 * (col + 10);
        let t = y + HEADER + 3 + (j / 2) as i32 * 47;
        let adjust = if col >= 115 { 24 } else { 0 };
        let id = j as u32 + if slot == 0 { 0 } else { 100 + (slot - 1) * 30 };
        s.meta([l, t, col, 18], name);
        s.number(
            4400 + id,
            [l + adjust, t + 19, col - 2 * adjust, 24],
            name,
            value,
        )
        .explain("Cliquer pour saisir une valeur, ou utiliser la molette et les flèches.");
        if adjust != 0 {
            s.quiet(4410 + id, [l, t + 19, 23, 24], "−")
                .explain(format!("−  {}", i18n::tr(name)))
                .when(amount > value.lo, "Minimum");
            s.quiet(4420 + id, [l + col - 23, t + 19, 23, 24], "+")
                .explain(format!("+  {}", i18n::tr(name)))
                .when(amount < value.hi, "Maximum");
        }
        s.fill([l, t + 44, col, 1], CONTROL_LINE);
    }
}

pub(super) fn slot_index(p: &Cooler, slot: usize) -> Result<usize, String> {
    let data = p.data.as_ref().ok_or("Profil absent.")?;
    let slots = channels(data, p.show_hidden);
    page(&slots, p.channel_page, CHANNELS)
        .get(slot)
        .copied()
        .ok_or("Contrôle indisponible.".into())
}

fn field(p: &Cooler, id: u32) -> Result<(usize, usize, i32), String> {
    let (slot, offset) = match id {
        4400..=4425 => (0, id - 4400),
        4500..=4645 => (1 + (id - 4500) as usize / 30, (id - 4500) % 30),
        _ => return Err("Contrôle indisponible.".into()),
    };
    reject_if(!p.expanded.contains(&slot), "Contrôle indisponible.")?;
    let index = *FIELDS
        .get((offset % 10) as usize)
        .ok_or("Contrôle indisponible.")?;
    let delta = match offset / 10 {
        1 => -1,
        2 => 1,
        _ => 0,
    };
    Ok((slot_index(p, slot)?, index, delta))
}

pub(in crate::ui::instruments) fn inline_change(
    p: &mut Cooler,
    id: u32,
    n: i32,
) -> Result<(), String> {
    if p.view != FanView::Cards || p.busy {
        return Ok(());
    }
    let (i, index) = match id {
        4340..=4345 => (slot_index(p, (id - 4340) as usize)?, 0),
        4400..=4405 | 4500..=4645 => {
            let (i, index, delta) = field(p, id)?;
            if delta != 0 {
                return Ok(());
            }
            (i, index)
        }
        _ => return Ok(()),
    };
    simulation::set(p, i, index, n)
}

pub(super) fn click(hwnd: HWND, p: &mut Cooler, id: u32) -> Result<(), String> {
    if p.view != FanView::Cards || p.busy {
        return Ok(());
    }
    if id == 4350 {
        p.expanded.clear();
        return Ok(());
    }
    let data = p.data.as_ref().ok_or("Profil absent.")?;
    if matches!(id,4400..=4425|4500..=4645) {
        let (i, index, delta) = field(p, id)?;
        if delta == 0 {
            return Ok(());
        }
        let next = get(p, data, i).values[index] + delta;
        return simulation::set(p, i, index, next);
    }
    let i = slot_index(p, (id % 10) as usize)?;
    let mut sim = get(p, data, i);
    let key = (data.selected, i);
    match id {
        4300..=4305 => {
            let slot = (id - 4300) as usize;
            // Un groupe de trois reste dans la même rangée à toutes les largeurs.
            p.expanded.retain(|n| n / 3 == slot / 3);
            if !p.expanded.remove(&slot) {
                p.expanded.insert(slot);
            }
        }
        4310..=4315 => {
            let names = [
                "Détails et étalonnage",
                "Réglages de simulation",
                "Réinitialiser la simulation",
            ]
            .map(str::to_string);
            match native::menu(hwnd, id, &names, None) {
                Some(0) => p.show_channel(i),
                Some(1) => p.simulate(i, 0),
                Some(2) => {
                    p.drafts.remove(&key);
                }
                _ => {}
            }
        }
        4360..=4365 => p.simulate(i, 4),
        4320..=4325 if !sim.manual && sim.choose(hwnd, id, p, data) => {
            p.drafts.insert(key, sim);
        }
        4330..=4335 => {
            sim.manual = !sim.manual && (data.channels[i].enabled || p.drafts.contains_key(&key));
            p.drafts.insert(key, sim);
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod rpm_tests {
    use super::*;
    fn sample_rpm(metrics: &crate::monitor::Metrics, data: &Cooling, now: u64) -> Option<u32> {
        let sample = simulation::Sample {
            metrics,
            now,
            last: now,
            history: &Default::default(),
        };
        reading(data, 0, Default::default(), Some(sample)).map(|r| r.rpm)
    }
    #[test]
    fn cached_profile_needs_a_fresh_controller_and_matching_header() {
        let mut data = Cooling {
            profiles: vec!["userConfig.json".into()],
            current: "userConfig.json".into(),
            live: false,
            settings: serde_json::json!({(ROOT):{
                "Controls":[{"Identifier":"/lpc/nct6796dr/control/3","PairedFanSensor":{"Identifier":"/lpc/nct6796dr/fan/3"}}],
                "FanSensors":[{"Identifier":"/lpc/nct6796dr/fan/3"}]}}),
            ..Default::default()
        };
        let m = crate::monitor::Metrics {
            board: Some(crate::cooling::readings::owned(
                100,
                crate::cooling::replay::direct::Frame {
                    cpu: 46,
                    gpu: 45,
                    rpm: [840, 528, 900, 1600, 0, 0],
                    duty: [40, 40, 35, 35, 0, 0],
                },
            )),
            ..Default::default()
        };
        let show = |d: &Cooling, now| sample_rpm(&m, d, now);
        assert_eq!(show(&data, 102), Some(528));
        assert_eq!(show(&data, 104), None);
        data.settings[ROOT]["Controls"][0]["Identifier"] = "/lpc/nct6796dr/control/0".into();
        assert_eq!(show(&data, 101), None);
    }

    #[test]
    fn exact_board_pair_is_required_even_with_an_active_profile_and_fresh_samples() {
        let mut data = Cooling {
            profiles: vec!["Example.json".into(), "Other.json".into()],
            current: "Example.json".into(),
            live: true,
            settings: serde_json::json!({(ROOT):{
                "Controls":[{"Identifier":"/lpc/demo/control/1","PairedFanSensor":{"Identifier":"/lpc/demo/fan/2"}}],
                "FanSensors":[{"Identifier":"/lpc/demo/fan/2"}]
            }}),
            ..Default::default()
        };
        let m=crate::monitor::Metrics{board:crate::cooling::readings::decode(
            br#"{"unix_s":88,"fans":[{"id":"/lpc/demo/fan/1","rpm":512},{"id":"/lpc/demo/fan/2","rpm":0}]}"#,88),..Default::default()};
        let get = |d: &Cooling, now| sample_rpm(&m, d, now);
        assert_eq!(get(&data, 88), Some(0));
        for mode in ["None", "unknown"] {
            data.settings[ROOT]["Controls"][0]["PairedFanSensor"]["Mode"] = mode.into();
            assert_eq!(get(&data, 88), None, "{mode}");
        }
        data.settings[ROOT]["Controls"][0]["PairedFanSensor"]["Mode"] = "Default".into();
        assert_eq!(get(&data, 88), Some(0));
        assert_eq!(get(&data, 92), None);
        data.selected = 1;
        assert_eq!(get(&data, 89), None);
        data.selected = 0;
        data.live = false;
        assert_eq!(get(&data, 89), None);
        data.live = true;
        let sensors = &mut data.settings[ROOT]["FanSensors"];
        let duplicate = sensors[0].clone();
        sensors.as_array_mut().unwrap().push(duplicate);
        assert_eq!(get(&data, 89), None);
    }

    #[test]
    fn only_pairs_live_gpu_channels_with_a_unique_matching_sensor() {
        let mut data = Cooling {
            current: "Bureau.json".into(),
            profiles: vec!["Bureau.json".into(), "Autre.json".into()],
            live: true,
            settings: serde_json::json!({(ROOT): {
                "Controls":[
                    {"Identifier":"NVApiWrapper/0-GA102-A/control/1",
                     "PairedFanSensor":{"Identifier":"NVApiWrapper/0-GA102-A/fan/1"}},
                    {"Identifier":"/lpc/test/control/0",
                     "PairedFanSensor":{"Identifier":"/lpc/test/fan/0"}}
                ],
                "FanSensors":[{"Identifier":"NVApiWrapper/0-GA102-A/fan/1"},{"Identifier":"/lpc/test/fan/0"}]
            }}),
            ..Default::default()
        };
        assert_eq!(gpu_channel(&data, 0), Some(1));
        assert_eq!(gpu_channel(&data, 1), None);
        assert_eq!(board_channel(&data, 0), None);
        assert_eq!(board_channel(&data, 1), Some("/lpc/test/fan/0"));
        for mode in ["None", "unknown"] {
            data.settings[ROOT]["Controls"][0]["PairedFanSensor"]["Mode"] = mode.into();
            assert_eq!(gpu_channel(&data, 0), None);
        }
        data.settings[ROOT]["Controls"][0]["PairedFanSensor"]["Mode"] = "Custom".into();
        assert_eq!(gpu_channel(&data, 0), Some(1));
        let original = data.settings[ROOT]["Controls"][0]["Identifier"].take();
        for wrong in [
            "NVApiWrapper/0-GA102-A/control/0",
            "/lpc/test/control/1",
            "NVApiWrapper/0-GA102-A/control/10",
        ] {
            data.settings[ROOT]["Controls"][0]["Identifier"] = wrong.into();
            assert_eq!(gpu_channel(&data, 0), None);
        }
        data.settings[ROOT]["Controls"][0]["Identifier"] = original;
        data.selected = 1;
        assert_eq!(gpu_channel(&data, 0), None);
        data.selected = 0;
        data.live = false;
        assert_eq!(gpu_channel(&data, 0), None);
        data.live = true;
        let fc = &mut data.settings[ROOT];
        fc["FanSensors"][1] = fc["FanSensors"][0].clone();
        assert_eq!(gpu_channel(&data, 0), None);
    }
}
