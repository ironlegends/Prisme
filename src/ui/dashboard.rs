//! Tableau de capteurs. Le suivi en arrière-plan ne fait partie d’aucun profil.
use super::*;
use crate::history::Metric;
use crate::studio::Dashboard;
use std::{
    fs::File,
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub const SPANS: [usize; 4] = [0, 60, 360, 1440];

pub fn controls(s: &mut Sheet, d: &Desk, [x, y, w, h]: Area) {
    let cfg = &d.look.dashboard;
    s.meta([x, y, 48, h], "Page");
    let pages = columns([x + 50, y, 170, h], 5, ["1", "2", "3", "4"]);
    for (i, (page, cell)) in pages.enumerate() {
        s.tab(6300 + i as u32, cell, page, usize::from(cfg.page) == i)
            .explain(format!("{} {page}", crate::i18n::tr("Page")));
    }
    s.toggle(6304, [x + 232, y, 129, h], "Compact", cfg.compact);
    let metric = cfg.items[d.focus_card];
    let limit = cfg.limits[d.focus_card];
    let active = limit > 0;
    s.toggle(6305, [x + 371, y, 114, h], "Alerte", active)
        .explain("Signal visuel local sur la carte sélectionnée.");
    let current = if active { limit } else { initial_limit(metric) };
    let range = threshold_range(metric, current as i32);
    let hint = "Active l’alerte pour régler le seuil.";
    s.slider(6306, [x + 495, y, w - 587, h], "Seuil", range)
        .when(active, hint);
    s.btn(6307, [x + w - 84, y, 84, h], "Tester")
        .explain("Afficher un test pendant quatre secondes sans modifier les relevés.")
        .when(active, hint);
}

fn threshold_range(metric: Metric, current: i32) -> Value {
    let unit = match metric.unit() {
        "°C" => " °C",
        "RPM" => " RPM",
        "W" => " W",
        "MHz" => " MHz",
        "MiB" => " MiB",
        _ => " %",
    };
    Value::new(current, 1, metric.max_limit() as i32, unit)
        .precision(u8::from(metric.divisor() == 10))
}

fn initial_limit(metric: Metric) -> u32 {
    match metric {
        Metric::PrismeCpu => 50, // 5,0 % de la capacité totale
        Metric::PrismeRam => 256,
        _ => metric.scale() * 4 / 5,
    }
}

pub fn threshold(d: &mut Desk, n: i32) -> Result<(), String> {
    let cfg = &mut d.look.dashboard;
    let i = d.focus_card;
    if d.page == 5 && cfg.limits[i] != 0 {
        cfg.limits[i] = threshold_range(cfg.items[i], n).current as u32;
    }
    Ok(())
}

pub fn alert(d: &Desk, i: usize, t: u64, at: std::time::Instant) -> Option<&'static str> {
    let cfg = &d.look.dashboard;
    let limit = cfg.limits[i];
    if limit == 0 {
        return None;
    }
    let metric = cfg.items[i];
    if d.alert_test.is_some_and(|(page, card, item, end)| {
        (page, card, item) == (cfg.page, i, metric) && at < end
    }) {
        return Some("Test d’alerte");
    }
    latest(d, t)
        .and_then(|m| metric.live(m, t))
        .filter(|&v| v >= limit)
        .map(|_| "Seuil atteint")
}

pub fn latest(d: &Desk, t: u64) -> Option<&crate::monitor::Metrics> {
    let age = t.checked_sub(d.last_sample?)?;
    d.history.back().filter(|_| age <= SENSOR_HISTORY_GAP_S)
}
// Les largeurs restent lisibles quand une seule carte est réduite au minimum.
pub fn areas(config: &Dashboard) -> [Area; 4] {
    let extra = config.sizes.map(|s| i32::from(s) - 3);
    let weight = extra.iter().sum::<i32>();
    let mut left = 232;
    let mut used = 0;
    std::array::from_fn(|i| {
        used += extra[i];
        let n = i as i32 + 1;
        let right = 232
            + n * 198
            + if weight == 0 {
                n * 48
            } else {
                192 * used / weight
            };
        let area = [left, 94, right - left - 12, 133];
        left = right;
        area
    })
}
fn move_card(config: &mut Dashboard, selected: &mut usize, to: usize) {
    config.items.swap(*selected, to);
    config.limits.swap(*selected, to);
    config.colors.swap(*selected, to);
    config.styles.swap(*selected, to);
    config.sizes.swap(*selected, to);
    *selected = to;
}
pub fn pointer(d: &mut Desk, p: [i32; 2], first: bool) {
    let hit = |grid: &[Area; 4]| grid.iter().position(|&a| inside(a, p));
    if first {
        let grid = areas(&d.look.dashboard);
        d.drag = hit(&grid).map(|i| {
            d.focus_card = i;
            Drag::Card((i, grid))
        });
    } else if let Some(Drag::Card((origin, grid))) = d.drag {
        // Pendant le geste, conserver les quatre cibles initiales. Sortir du
        // tableau annule l’échange et ne déplace aucune carte intermédiaire.
        let i = hit(&grid).unwrap_or(origin);
        if i != d.focus_card {
            move_card(&mut d.look.dashboard, &mut d.focus_card, origin);
            move_card(&mut d.look.dashboard, &mut d.focus_card, i);
        }
    }
}
pub fn click(d: &mut Desk, id: u32) -> Result<(), String> {
    if (6300..=6399).contains(&id) && d.page != 5 {
        return Ok(());
    }
    let config = &mut d.look.dashboard;
    let idx = d.focus_card;
    match id {
        104 => {
            d.history.clear();
            d.sensors.log().clear(std::time::Instant::now());
            d.last_sample = None;
            d.apps.release();
            d.note = "Historique en mémoire effacé. Les fichiers exportés sont conservés.".into();
        }
        340..=343 => config.window = (id - 340) as u8,
        344 | 345 => {
            let list = Metric::ALL;
            let i = list
                .iter()
                .position(|&m| m == config.items[idx])
                .unwrap_or(0);
            let next = list[step(i, id == 345, list.len())];
            set_metric(config, idx, next);
        }
        346 | 347 => {
            let s = &mut config.sizes[idx];
            *s = (if id == 347 { *s + 1 } else { *s - 1 }).clamp(3, 6);
        }
        348 => {
            d.monitor_background = !d.monitor_background;
            d.note = state_label(d.monitor_background, "Relevés actifs, même en mode réduit, jusqu’à l’arrêt du suivi ou la fermeture de Prisme.", "Suivi limité aux vues qui utilisent les capteurs.")
            .into();
        }
        349 => {
            let t = now();
            let csv = d.sensors.log().archive.csv(t);
            reject_if(csv.lines().nth(1).is_none(), "Attends le premier relevé.")?;
            let directory = studio::folder(true)?;
            let name = format!("capteurs-{t}.csv");
            let _dirs = crate::local_file::check(&directory.join(&name), ".csv")
                .map_err(|_| "Dossier local inaccessible.")?;
            let mut output = File::create_new(directory.join(&name))
                .map_err(|_| "Impossible de créer un nouvel export. Réessaie dans une seconde.")?;
            output
                .write_all(csv.as_bytes())
                .and_then(|_| output.sync_all())
                .map_err(|_| "Export incomplet. Vérifie l’espace disponible.")?;
            d.note = format!("Export dans le dossier des profils · {name}");
        }
        350 => {
            config.reset_page();
            d.focus_card = 0;
        }
        6300..=6303 => {
            config.select((id - 6300) as u8);
            d.focus_card = 0;
        }
        6304 => config.compact = !config.compact,
        6305 => {
            config.limits[idx] = if config.limits[idx] == 0 {
                initial_limit(config.items[idx])
            } else {
                0
            };
            d.alert_test = None;
        }
        6307 if config.limits[idx] > 0 => {
            d.alert_test = Some((
                config.page,
                idx,
                config.items[idx],
                std::time::Instant::now() + std::time::Duration::from_secs(4),
            ));
        }
        _ => {}
    }
    Ok(())
}

pub fn set_metric(cfg: &mut Dashboard, idx: usize, metric: Metric) {
    if let Some(j) = cfg.items.iter().position(|&m| m == metric) {
        cfg.items.swap(idx, j);
        cfg.limits.swap(idx, j);
    } else {
        cfg.items[idx] = metric;
        cfg.limits[idx] = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dashboard_inactive_pages_reject_invalid_limits_and_unknown_fields() {
        let mut d = Desk::new();
        d.page = 5;
        click(&mut d, 6301).unwrap();
        click(&mut d, 6305).unwrap();
        threshold(&mut d, 32).unwrap();
        click(&mut d, 6303).unwrap();
        let data = serde_json::to_value(&d.look).unwrap();
        assert_eq!(data["dashboard"]["pages"][1]["limits"][0], 32);
        assert_eq!(
            serde_json::from_value::<Look>(data.clone())
                .unwrap()
                .dashboard,
            d.look.dashboard
        );
        let mut bad = data.clone();
        bad["dashboard"]["pages"][1]["limits"][0] = 1001.into();
        assert!(!serde_json::from_value::<Look>(bad).unwrap().valid());
        let mut bad = data.clone();
        bad["dashboard"]["pages"][1]["watch"] = true.into();
        assert!(serde_json::from_value::<Look>(bad).is_err());
        let mut bad = data.clone();
        bad["dashboard"]["pages"][3] = data["dashboard"]["pages"][1].clone();
        assert!(!serde_json::from_value::<Look>(bad).unwrap().valid());
        let mut bad = data;
        bad["dashboard"]["pages"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::Value::Null);
        assert!(serde_json::from_value::<Look>(bad).is_err());
    }
    #[test]
    fn dashboard_threshold_follows_its_metric_and_resets_for_a_new_unit() {
        let mut cfg = Dashboard {
            limits: [75, 80, 90, 95],
            ..Default::default()
        };
        set_metric(&mut cfg, 0, Metric::Temperature);
        assert_eq!(cfg.limits, [95, 80, 90, 75]);
        set_metric(&mut cfg, 0, Metric::Power);
        assert_eq!(cfg.limits, [0, 80, 90, 75]);
        let mut focus = 1;
        move_card(&mut cfg, &mut focus, 3);
        assert_eq!(cfg.items[3], Metric::Ram);
        assert_eq!(cfg.limits, [0, 75, 90, 80]);
    }
    #[test]
    fn dashboard_alerts_reject_invalid_units_and_never_use_a_missing_or_stale_reading() {
        let mut d = Desk::new();
        d.page = 5;
        click(&mut d, 6305).unwrap();
        let data = serde_json::to_value(&d.look).unwrap();
        assert!(
            data["dashboard"]["limits"][0]
                .as_u64()
                .is_some_and(|n| n > 0)
        );
        for (key, n) in [("page", 4), ("page", 12)] {
            let mut bad = data.clone();
            bad["dashboard"][key] = n.into();
            assert!(!serde_json::from_value::<Look>(bad).unwrap().valid());
        }
        let mut bad = data.clone();
        bad["dashboard"]["limits"][0] = 101.into();
        assert!(!serde_json::from_value::<Look>(bad).unwrap().valid());
        let at = std::time::Instant::now();
        assert_eq!(alert(&d, 0, 90, at), None);
        d.last_sample = Some(90);
        d.history.push_back(crate::monitor::Metrics {
            cpu_pct: Some(80),
            ..Default::default()
        });
        assert_eq!(alert(&d, 0, 90, at), Some("Seuil atteint"));
        assert_eq!(alert(&d, 0, 89, at), None);
        assert_eq!(alert(&d, 0, 94, at), None);
        assert_eq!(alert(&d, 1, 90, at), None);
        d.history.back_mut().unwrap().cpu_pct = None;
        assert_eq!(alert(&d, 0, 90, at), None);
        click(&mut d, 6307).unwrap();
        assert_eq!(alert(&d, 0, 90, at), Some("Test d’alerte"));
        assert_eq!(
            alert(&d, 0, 90, at + std::time::Duration::from_secs(5)),
            None
        );
    }

    #[test]
    fn dashboard_pages_keep_independent_edits_and_never_start_polling() {
        let mut d = Desk::new();
        d.page = 5;
        let original = d.look.dashboard;
        click(&mut d, 6301).unwrap();
        click(&mut d, 347).unwrap();
        click(&mut d, 343).unwrap();
        click(&mut d, 6304).unwrap();
        click(&mut d, 6305).unwrap();
        let custom = d.look.dashboard;
        let saved = serde_json::to_value(&d.look).unwrap();
        assert_eq!(saved["dashboard"]["page"], 1);
        assert_eq!(saved["dashboard"]["compact"], true);
        assert_eq!(saved["dashboard"]["sizes"][0], 5);
        d.look = serde_json::from_value(saved).unwrap();
        assert!(d.look.valid());
        click(&mut d, 6302).unwrap();
        click(&mut d, 346).unwrap();
        click(&mut d, 6300).unwrap();
        assert_eq!(d.look.dashboard.items, original.items);
        assert_eq!(d.look.dashboard.sizes, original.sizes);
        assert_eq!(d.look.dashboard.window, 0);
        click(&mut d, 6301).unwrap();
        assert_eq!(d.look.dashboard.sizes, custom.sizes);
        assert_eq!(d.look.dashboard.window, 3);
        click(&mut d, 350).unwrap();
        click(&mut d, 6302).unwrap();
        assert_eq!(d.look.dashboard.sizes[0], 3);
        assert!(!d.monitor_background);
    }
    #[test]
    fn dashboard_controls_fit_in_both_modes_and_never_enable_background_collection() {
        let mut d = Desk::new();
        d.page = 5;
        let v = View::default();
        let press = |d: &mut Desk, id| fields::click(null_mut(), d, &v, id).unwrap();
        press(&mut d, 6301);
        for size in [[MIN_W, MIN_H], [1150, 696], [1344, 836], [1920, 1080]] {
            for compact in [false, true] {
                if d.look.dashboard.compact != compact {
                    press(&mut d, 6304);
                }
                let sheet = pages::compose(&d, &v, size);
                for id in 6300..=6307 {
                    assert!(sheet.control(id).is_some(), "missing {id}");
                }
                assert_eq!(d.look.dashboard.page, 1);
                assert_eq!(d.look.dashboard.compact, compact);
                layout::assert_control_geometry(&sheet, 6300..=6307);
            }
        }
        press(&mut d, 6305);
        fields::change(&mut d, &v, 6306, 13).unwrap();
        assert_eq!(d.look.dashboard.limits[0], 13);
        let before = d.look.clone();
        press(&mut d, 6307);
        assert_eq!(before, d.look);
        assert!(d.history.is_empty() && d.last_sample.is_none() && !d.monitor_background);
    }
    #[test]
    fn dashboard_swap_does_not_depend_on_pointer_event_frequency() {
        let mut d = Desk::new();
        d.page = 5;
        let mut expected = d.look.dashboard;
        move_card(&mut expected, &mut 0, 3);
        let points = areas(&d.look.dashboard).map(|[x, y, w, h]| [x + w / 2, y + h / 2]);
        pointer(&mut d, points[0], true);
        for &point in &points[1..] {
            pointer(&mut d, point, false);
        }
        assert_eq!(d.look.dashboard, expected);
        assert_eq!(d.focus_card, 3);
        pointer(&mut d, points[0], false);
        assert_eq!(d.look.dashboard, Dashboard::default());
        pointer(&mut d, points[1], false);
        pointer(&mut d, [0, 0], false);
        assert_eq!(d.look.dashboard, Dashboard::default());
        assert_eq!(d.focus_card, 0);
    }
    #[test]
    fn charts_fit_and_follow_the_user_when_moved() {
        let mut settings = Dashboard::default();
        for n in 0..256 {
            settings.sizes = std::array::from_fn(|i| 3 + ((n >> (i * 2)) & 3) as u8);
            let a = areas(&settings);
            assert_eq!(a[0][0], 232);
            assert_eq!(a[3][0] + a[3][2], 1204);
            assert!(a.iter().all(|r| r[2] >= 186));
            assert!(
                a.windows(2)
                    .all(|pair| pair[0][0] + pair[0][2] + 12 == pair[1][0])
            );
        }
        settings.sizes = [6, 4, 3, 5];
        settings.colors[0] = [100, 10, 90];
        settings.styles[0] = studio::ChartStyle::Bars;
        let mut focus = 0;
        move_card(&mut settings, &mut focus, 2);
        assert_eq!(settings.items[2], Metric::Cpu);
        assert_eq!(settings.colors[2], [100, 10, 90]);
        assert_eq!(settings.styles[2], studio::ChartStyle::Bars);
        assert_eq!((settings.sizes, focus), ([3, 4, 6, 5], 2));
    }
}
