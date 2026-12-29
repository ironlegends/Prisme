//! Tests des cartes de mesures et de l’éditeur de courbes.
use super::*;
use crate::cooling;
pub(super) fn fan_desk() -> Desk {
    let mut d = Desk::new();
    d.page = 4;
    d.cooler.refresh(Ok(cooling::Cooling {
        current: "Test.json".into(),
        profiles: vec!["Test.json".into()],
        channels: (0..9)
            .map(|i| cooling::Channel {
                name: format!("Contrôle {i}"),
                hidden: i >= 6,
                enabled: true,
                curve: "Boîtier".into(),
                ..Default::default()
            })
            .collect(),
        exportable: vec!["Boîtier".into()],
        curves: ["Boîtier", "Extraction", "Avant", "Arrière"]
            .map(|name| cooling::Curve {
                name: name.into(),
                points: vec![[30., 0.], [60., 40.], [75., 100.]],
            })
            .into(),
        ..Default::default()
    }));
    d
}

fn fan_view() -> (Desk, View) {
    (fan_desk(), View::default())
}
#[test]
fn cooling_cards_share_a_step_without_sharing_stop_limits_or_changing_drafts() {
    let (mut d, v) = fan_view();
    let mut data = cooling::Cooling::example("Fan", "Graph");
    data.curves[0].points = vec![[40., 35.], [50., 60.]];
    let second = &mut data.settings[cooling::ROOT]["Controls"][1];
    second["SelectedFanCurve"]["Name"] = "Graph A".into();
    second["SelectedStop"] = 36.into();
    second["SelectedStart"] = 42.into();
    d.cooler.data = Some(data);
    let click = |d: &mut Desk, id| fields::click(null_mut(), d, &v, id).unwrap();
    let sheet = |d: &Desk| pages::compose(d, &v, [MIN_W, MIN_H]);
    let outputs = |d: &Desk| {
        sheet(d)
            .marks
            .into_iter()
            .filter_map(|m| match m {
                Mark::Text(_, s, ..) if s.contains("→ ≈") => Some(s),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(sheet(&d).control(4782).is_some_and(|c| c.enabled));
    click(&mut d, 4782);
    fields::change(&mut d, &v, 4783, 40).unwrap();
    assert_eq!(outputs(&d), ["35 % → ≈ 35 %", "35 % → ≈ 0 %"]);
    fields::change(&mut d, &v, 4783, 50).unwrap();
    fields::change(&mut d, &v, 4784, 1).unwrap();
    assert_eq!(outputs(&d), ["60 % → ≈ 48 %"; 2]);
    d.cooler.data.as_mut().unwrap().channels[1].enabled = false;
    assert_eq!(outputs(&d), ["60 % → ≈ 48 %"]);
    click(&mut d, 4782);
    assert!(outputs(&d).is_empty() && d.cooler.drafts.is_empty());
}

#[test]
fn motherboard_summary_shows_only_current_sensor_values() {
    let mut d = fan_desk();
    d.cooler.view = FanView::Settings;
    let now = archive::now();
    let input = serde_json::json!({"unix_s":now,"cpu_temp_c":54,
        "fans":[{"id":"/lpc/demo/fan/0","role":"cpu","rpm":750},
        {"id":"/lpc/demo/fan/1","role":"case","rpm":0},
        {"id":"/lpc/demo/fan/2","role":"pump","rpm":2400}]});
    let board = cooling::readings::decode(input.to_string().as_bytes(), now);
    d.history.push_back(crate::monitor::Metrics {
        board,
        ..Default::default()
    });
    d.last_sample = Some(now);
    let summary = |d: &Desk| {
        pages::compose(d, &View::default(), [MIN_W, MIN_H])
            .marks
            .into_iter()
            .filter_map(|m| {
                if let crate::ui::layout::Mark::Text(_, s, ..) = m {
                    Some(s)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    let text = summary(&d);
    for value in ["54 °C", "750 ", "0 ", "2400 "] {
        assert!(text.iter().any(|s| s.starts_with(value)));
    }
    assert!(text.iter().any(|s| s.contains("JSON")));
    let hint = crate::i18n::text("Active Suivi en arrière-plan pour lire la carte mère.");
    assert!(!text.contains(&hint));
    d.last_sample = Some(now - 4);
    let stale = summary(&d);
    assert!(!stale.iter().any(|s| s.starts_with("2400 ")));
    assert_eq!(stale.contains(&hint), cfg!(feature = "studio-lab"));
}

#[test]
fn imported_profiles_expose_no_launch_or_switch_action() {
    let (mut d, v) = fan_view();
    for view in [FanView::Cards, FanView::Settings, FanView::Editor] {
        d.cooler.view = view;
        let sheet = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(sheet.control(100).is_none() && sheet.control(103).is_none());
    }
    d.cooler.data = None;
    let sheet = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(sheet.control(100).is_none());
    assert!(sheet.control(549).is_some());
}

#[test]
fn signalrgb_cooling_is_separate_from_imported_profiles_and_exports() {
    let mut d = fan_desk();
    let mut report = crate::signal_import::Report::default();
    report
        .presentation
        .cooling
        .curves
        .push(crate::signal_import::CurveInfo {
            points: vec![[0.2, 0.3, 1.5]; 9],
            relative: true,
        });
    d.preferences.imported = Some(report);
    let v = View::default();
    let sheet = |d: &Desk| pages::compose(d, &v, [MIN_W, MIN_H]);
    let use_button = |d: &mut Desk, id| fields::click(null_mut(), d, &v, id).unwrap();
    assert!(sheet(&d).control(4250).is_some());
    use_button(&mut d, 4250);
    let info = sheet(&d);
    assert!(info.control(4253).is_some());
    assert!(
        info.control(544).is_none() && info.control(98).is_none() && info.control(100).is_none()
    );
    assert!(info.control(4255).unwrap().enabled);
    use_button(&mut d, 4255);
    use_button(&mut d, 4255);
    assert!(!sheet(&d).control(4255).unwrap().enabled);
    use_button(&mut d, 4251);
    assert!(sheet(&d).control(544).is_some());
    assert!(!d.cooler.modified() && !d.cooler.busy);
    assert_eq!(d.cooler.data.unwrap().current, "Test.json");
}
#[test]
fn fan_cards_open_details_and_their_curve_without_switching_or_discarding_edits() {
    let (mut d, v) = fan_view();
    let plan = |d: &Desk| pages::compose(d, &v, [MIN_W, MIN_H]);
    let click = |d: &mut Desk, id| fields::click(null_mut(), d, &v, id).unwrap();
    assert!(plan(&d).control(4105).is_some());
    assert!(plan(&d).control(4106).is_none());
    assert!(plan(&d).control(4143).is_some());
    click(&mut d, 4100);
    assert!(plan(&d).control(554).is_some());
    click(&mut d, 550);
    click(&mut d, 4120);
    assert_eq!(plan(&d).control(541).unwrap().title, "Boîtier");
    click(&mut d, 95);
    click(&mut d, 550);
    click(&mut d, 4140);
    assert!(plan(&d).control(98).unwrap().enabled);
    assert_eq!(d.cooler.points[1], [60., 45.]);
    assert!(!d.cooler.busy);
    d.cooler.refresh(Err("Fichier illisible".into()));
    assert!(d.cooler.modified());
}

#[test]
fn fan_views_fit_at_every_width_with_and_without_hidden_cards() {
    for size in [
        [MIN_W, MIN_H],
        [1150, 708],
        [WIDTH, HEIGHT],
        [1920, 1080],
        [2560, 1440],
    ] {
        let (mut d, v) = fan_view();
        for id in [
            550, 4782, 552, 4300, 4304, 4304, 4100, 558, 4721, 4722, 4723, 4726, 551, 548,
        ] {
            fields::click(null_mut(), &mut d, &v, id).unwrap();
            let sheet = pages::compose(&d, &v, size);
            layout::assert_page_geometry(&sheet, size);
        }
    }
}

#[test]
fn channel_cards_expand_in_place_and_reuse_the_private_simulation_draft() {
    let (mut d, v) = fan_view();
    let plan = |d: &Desk| pages::compose(d, &v, [WIDTH, HEIGHT]);
    let click = |d: &mut Desk, id| fields::click(null_mut(), d, &v, id).unwrap();
    let original = d.cooler.data.as_ref().unwrap().settings.clone();
    assert!(plan(&d).control(4300).is_some());
    assert!(plan(&d).control(4400).is_none());
    click(&mut d, 4300);
    for id in 4400..=4405 {
        assert!(plan(&d).control(id).is_some());
    }
    fields::change(&mut d, &v, 4400, 12).unwrap();
    click(&mut d, 4420);
    assert_eq!(plan(&d).control(4400).unwrap().range().unwrap().current, 13);
    click(&mut d, 4410);
    click(&mut d, 4301);
    assert_eq!(plan(&d).control(4400).unwrap().range().unwrap().current, 12);
    assert_eq!(
        plan(&d).control(4500).unwrap().range().unwrap().current,
        100
    );
    fields::change(&mut d, &v, 4500, 15).unwrap();
    click(&mut d, 4520);
    assert_eq!(plan(&d).control(4500).unwrap().range().unwrap().current, 16);
    assert_eq!(plan(&d).control(4400).unwrap().range().unwrap().current, 12);
    click(&mut d, 4301);
    assert!(plan(&d).control(4500).is_none());
    click(&mut d, 4300);
    assert!(plan(&d).control(4400).is_none());
    click(&mut d, 4100);
    click(&mut d, 558);
    assert_eq!(plan(&d).control(4183).unwrap().range().unwrap().current, 12);
    click(&mut d, 559);
    click(&mut d, 550);
    click(&mut d, 4300);
    assert_eq!(
        plan(&d).control(4400).unwrap().range().unwrap().current,
        100
    );
    assert!(!d.cooler.modified() && !d.cooler.busy);
    assert_eq!(original, d.cooler.data.as_ref().unwrap().settings);
}
#[test]
fn simulation_tabs_edit_independent_settings_without_touching_source_points() {
    let (mut d, v) = fan_view();
    let click = |d: &mut Desk, id| fields::click(null_mut(), d, &v, id).unwrap();
    let plan = |d: &Desk| pages::compose(d, &v, [MIN_W, MIN_H]);
    let points = d.cooler.points.clone();
    click(&mut d, 4100);
    click(&mut d, 558);
    assert!(plan(&d).find(Surface::Fans).is_some());
    assert!(plan(&d).control(4724).is_some());
    click(&mut d, 4721);
    assert!(plan(&d).control(4700).is_some() && plan(&d).control(4704).is_some());
    click(&mut d, 4722);
    fields::change(&mut d, &v, 4713, 23).unwrap();
    click(&mut d, 4723);
    click(&mut d, 4726);
    fields::change(&mut d, &v, 4717, 1700).unwrap();
    assert_eq!(
        plan(&d).control(4717).unwrap().range().unwrap().current,
        1700
    );
    click(&mut d, 4722);
    assert_eq!(plan(&d).control(4713).unwrap().range().unwrap().current, 23);
    assert_eq!(d.cooler.points, points);
    assert!(!d.cooler.busy);
}
#[test]
fn fan_simulation_survives_navigation_and_cannot_modify_the_export() {
    let (mut d, v) = fan_view();
    let plan = |d: &Desk| pages::compose(d, &v, [MIN_W, MIN_H]);
    let click = |d: &mut Desk, id| fields::click(null_mut(), d, &v, id).unwrap();
    let original = d.cooler.points.clone();
    click(&mut d, 4100);
    assert!(plan(&d).control(558).is_some());
    click(&mut d, 558);
    click(&mut d, 557);
    fields::change(&mut d, &v, 4180, 67).unwrap();
    for id in [550, 4100, 558] {
        click(&mut d, id);
    }
    assert_eq!(plan(&d).control(4180).unwrap().range().unwrap().current, 67);
    assert_eq!(d.cooler.points, original);
    assert!(!d.cooler.modified() && !d.cooler.busy);
    click(&mut d, 559);
    assert!(!plan(&d).control(4180).unwrap().enabled);
    click(&mut d, 548);
    assert!(!plan(&d).control(98).unwrap().enabled);
}
#[test]
fn meter_fills_clockwise_and_never_covers_the_reading() {
    for quarter in 0..=4 {
        let pixels = dial(100, quarter as f32 / 4., ACCENT);
        assert_eq!(pixels[5050], PANEL);
        for (i, pos) in [1881, 8181, 8118, 1818].into_iter().enumerate() {
            assert_eq!(pixels[pos] == ACCENT, i < quarter);
        }
    }
}
#[test]
fn shading_preserves_missing_samples_and_handles_shared_columns() {
    let points = [
        Some([10, 20]),
        Some([12, 24]),
        None,
        Some([14, 20]),
        Some([14, 22]),
        Some([16, 20]),
    ];
    assert_eq!(
        curve_heights([10, 20, 6, 8], points.into_iter()),
        [0, 2, 8, 8, 2, 1]
    );
}

#[test]
fn dashboard_process_labels_and_values_keep_the_right_units() {
    let mut d = Desk::new();
    d.page = 5;
    d.look.dashboard.select(1);
    for (lang, name, decimal) in [("en", "Prisme CPU", "2.7"), ("fr", "CPU de Prisme", "2,7")] {
        crate::i18n::test_language(lang);
        let sheet = pages::compose(&d, &View::default(), [MIN_W, MIN_H]);
        assert_eq!(sheet.control(540).unwrap().title, name);
        assert_eq!(reading(Metric::PrismeCpu, 27), decimal);
        assert_eq!(reading(Metric::PrismeRam, 27), "27");
        assert_eq!(reading(Metric::Cpu, 27), "27");
    }
}

#[test]
fn dashboards_cover_all_sensors_without_losing_the_chart_settings() {
    let initial = studio::Dashboard {
        sizes: [3, 4, 5, 6],
        window: 3,
        colors: [[11, 12, 13]; 4],
        styles: [ChartStyle::Bars; 4],
        ..Default::default()
    };
    assert_eq!(preset_index(&initial), Some(0));
    let mut cfg = initial;
    for metric in Metric::ALL {
        assert!(PRESETS.iter().any(|(_, items)| items.contains(&metric)));
    }
    for (i, (_, items)) in PRESETS.iter().enumerate() {
        assert!(
            items
                .iter()
                .enumerate()
                .all(|(j, m)| !items[..j].contains(m))
        );
        choose_preset(&mut cfg, i);
        assert_eq!(preset_index(&cfg), Some(i));
        assert_eq!(
            cfg,
            studio::Dashboard {
                items: *items,
                ..initial
            }
        );
    }
    cfg.items.swap(0, 1);
    assert_eq!(preset_index(&cfg), None);
}

#[test]
fn time_labels_distinguish_estimated_live_samples_from_minute_buckets() {
    assert_eq!(time_label(0, true), "Dernier relevé");
    assert_eq!(time_label(45, true), "≈ −45 s");
    assert_eq!(time_label(0, false), "Maintenant");
    assert_eq!(time_label(15, false), "−15 min");
    assert_eq!(time_label(90, false), "−1 h 30");
    assert_eq!(time_label(720, false), "−12 h");
}

#[test]
fn fan_hover_picks_only_a_nearby_handle_and_follows_the_preview() {
    let a = [82, 137, 574, 249];
    let points = [[30., 0.], [40., 50.], [80., 100.]];
    let [x, y] = graph_point(a, points[1]);
    assert_eq!(fan_hit(a, &points, [x + 22, y]), Some(1));
    assert_eq!(fan_hit(a, &points, [x + 23, y]), None);
    assert_eq!(fan_hit(a, &points, graph_point(a, [40., 30.])), None);
    assert_eq!(fan_hit(a, &[], [x, y]), None);
    assert_eq!(fan_hit(a, &points, graph_point(a, points[2])), Some(2));
}

#[test]
fn fan_help_distinguishes_protected_curves_and_pending_edits() {
    let mut c = Cooler::default();
    c.refresh(Ok(cooling::Cooling {
        curves: vec![cooling::Curve {
            name: "GPU".into(),
            points: vec![[30., 0.], [40., 30.]],
        }],
        ..Default::default()
    }));
    assert!(fan_help(&c)[0].contains("lecture seule"));
    c.data.as_mut().unwrap().exportable.push("GPU".into());
    assert!(fan_help(&c)[0].contains("Glisse"));
    c.set_point(50.);
    assert!(fan_help(&c)[1].contains("copie"));
    c.busy = true;
    assert!(fan_help(&c)[0].contains("en cours"));
}

#[test]
fn pointing_at_chart_uses_the_same_scale_as_the_line() {
    assert_eq!(nearest_sample(140, 140, 810, 90), 0);
    assert_eq!(nearest_sample(950, 140, 810, 90), 89);
    assert_eq!(nearest_sample(545, 140, 810, 90), 45);
    assert_eq!(nearest_sample(0, 140, 810, 1440), 0);
    assert_eq!(nearest_sample(2000, 140, 810, 1440), 1439);
}
#[test]
fn a_single_archived_value_can_be_read_even_at_minimum_width() {
    let mut values = vec![None; 1440];
    for i in 0..values.len() {
        values[i] = Some(0);
        let x = 140 + (745 * i / 1439) as i32;
        assert_eq!(hover_sample(x, 140, 745, &values), i);
        values[i] = None;
    }
    values[10] = Some(42);
    assert_eq!(values[hover_sample(500, 140, 745, &values)], None);
    values[15] = Some(42);
    assert_eq!(values[hover_sample(148, 140, 745, &values)], None);
}
#[test]
fn fan_tooltip_stays_inside_the_plot_and_clear_of_the_handle() {
    for size in [[MIN_W, MIN_H], [1000, 708], [1344, 836], [1440, 900]] {
        let ([x, y, w, h], _) = Sheet::new(size, 4).stage();
        let a = [x, y + 55, w, h - 266];
        let [x, y, w, h] = plot(a);
        for temp in 0..=120 {
            for pct in [0., 50., 100.] {
                let p = graph_point(a, [temp as f32, pct]);
                let [l, t, r, b] = fan_tip_area(a, p);
                assert!(x <= l && l + r <= x + w && y <= t && t + b <= y + h);
                assert!(l >= p[0] + 10 || l + r <= p[0] - 10);
            }
        }
    }
}
