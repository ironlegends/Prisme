//! Tests des pages : largeurs, langues, contrôles sans chevauchement.
use super::*;
#[test]
fn language_changes_neither_page_actions_nor_their_hit_areas() {
    let mut d = Desk::new();
    d.look = Look::default();
    d.lib = Library::default();
    let v = View::default();
    let controls = |s: &Sheet| {
        s.controls
            .iter()
            .map(|b| (b.id, b.pos, b.enabled))
            .collect::<Vec<_>>()
    };
    for page in 0..=19 {
        d.page = page;
        for dims in [[MIN_W, MIN_H], [WIDTH, HEIGHT]] {
            i18n::test_language("fr");
            let original = pages::compose(&d, &v, dims);
            let original_controls = controls(&original);
            for &(code, _) in &i18n::LANGUAGES[1..] {
                i18n::test_language(code);
                let sheet = pages::compose(&d, &v, dims);
                assert_eq!(original_controls, controls(&sheet), "{code} page {page}");
                for id in [20, 21, 23, 24, 25, 29, 176] {
                    if id == 24 && code == "en" {
                        // La page Cooling porte désormais le même nom en français et en anglais.
                        for page in [&original, &sheet] {
                            assert_eq!(
                                page.control(id).unwrap().name().split(" · ").next(),
                                Some("Cooling")
                            );
                        }
                        continue;
                    }
                    assert_ne!(
                        sheet.control(id).unwrap().name(),
                        original.control(id).unwrap().name(),
                        "{code} {id}"
                    );
                }
                assert!(
                    !sheet
                        .controls
                        .iter()
                        .any(|b| b.name().contains(['\0', '�']))
                );
            }
        }
    }
}
#[test]
fn widget_guards_keep_their_target_and_the_latest_reason() {
    i18n::test_language("en");
    let mut sheet = Sheet::new([WIDTH, HEIGHT], 0);
    let pair = sheet.buttons([0, 0, 405, 34], 5, [(1, "A"), (2, "B")]);
    pair[0]
        .explain("Avant")
        .when(false, "Arrêt")
        .when(true, "Retour");
    assert!(!pair[0].enabled);
    assert_eq!(pair[0].help, "Off");
    assert!(pair[1].enabled && pair[1].help.is_empty());
    pair[0].when(false, "Disposition");
    pair[1].explain("Éclairage");
    assert_eq!(pair[0].help, "Layout");
    assert_eq!(pair[1].help, "Lighting");
}

#[test]
fn translated_controls_keep_their_actions_and_user_supplied_names() {
    i18n::test_language("en");
    let mut sheet = Sheet::new([WIDTH, HEIGHT], 0);
    sheet.tab(22, [0; 4], "Disposition", true);
    assert_eq!(sheet.control(22).unwrap().name(), "Layout · Selected");
    sheet.tab(473, [0; 4], "Arrêt", false);
    assert_eq!(sheet.control(473).unwrap().name(), "Off · Inactive");
    sheet.toggle(450, [0; 4], "Isoler", true);
    assert_eq!(sheet.control(450).unwrap().name(), "Isolate · On");
    sheet.add(
        152,
        [0; 4],
        "Paramètres",
        Kind::Profile("Ambiance écran".into(), vec![], false),
    );
    sheet.combo(811, [0; 4], "Plan", "Éclairage");
    assert_eq!(sheet.control(152).unwrap().title, "Paramètres");
    assert_eq!(sheet.control(811).unwrap().title, "Éclairage");
    sheet.verbatim([0; 4], "Retour", 13, 400, INK);
    assert!(matches!(&sheet.marks[0], Mark::Text(_,s,..) if s=="Retour"));
    let v = Value::new(125, 30, 300, " i/s").precision(2);
    assert_eq!(v.show(), "1.25 fps");
    assert_eq!(v.parse(&v.show()), Some(125));
    assert_eq!(v.parse("1,25 i/s"), Some(125));
    assert_eq!(v.parse("1.25 i/sfps"), None);
    sheet.ico(4320, [0; 4], "Choisir la courbe simulée", "");
    assert_eq!(sheet.control(4320).unwrap().title, "Choose simulated curve");
    let w = sheet.add(
        570,
        [0; 4],
        "Premier plan · Éclairage · Paramètres",
        Kind::Row("Active   ·   Profil · Paramètres".into(), false),
    );
    assert_eq!(w.title, "Foreground app · Éclairage · Paramètres");
    assert!(
        matches!(&w.role, Kind::Row(detail, _) if detail == "Enabled   ·   Profile · Paramètres")
    );
    w.explain("Charger le profil 2 · Éclairage · Paramètres");
    assert_eq!(
        sheet.control(570).unwrap().help,
        "Load profile 2 · Éclairage · Paramètres"
    );
}
#[test]
fn player_screen_source_is_reachable_on_every_page_without_a_viewer() {
    let mut d = Desk::new();
    let v = View::default();
    for scene in [Scene::Screen, Scene::Camera, Scene::Aurora] {
        d.look.scene = scene;
        for page in 0..=19 {
            d.page = page;
            let sheet = pages::compose(&d, &v, [MIN_W, MIN_H]);
            let source = sheet.control(406).expect("Source in player");
            assert!(
                source.title.to_ascii_lowercase().contains("source"),
                "{}",
                source.title
            );
            assert!(source.pos[1] >= MIN_H - 80 && source.enabled);
            assert!(sheet.control(19).is_none());
            assert!(sheet.control(419).is_none());
        }
    }
}

#[test]
fn lighting_and_layout_share_one_short_sidebar_and_a_pair_of_tabs() {
    let mut d = Desk::new();
    assert!(!d.studio.grid);
    for page in [0, 2] {
        d.page = page;
        let sheet = pages::compose(&d, &View::default(), [WIDTH, HEIGHT]);
        let nav: Vec<_> = sheet
            .controls
            .iter()
            .filter(|w| matches!(w.role, Kind::Nav(..)))
            .collect();
        assert!(nav.len() <= 9, "{}", nav.len());
        assert_eq!(
            nav.iter()
                .filter(|w| matches!(w.role, Kind::Nav(_, true)))
                .map(|w| w.id)
                .collect::<Vec<_>>(),
            [20]
        );
        let tabs = [920, 22].map(|id| sheet.control(id).unwrap());
        assert_eq!(tabs[0].title, "Effect");
        assert_eq!(tabs[1].title, "Layout");
        assert_eq!(tabs[0].pos[1], tabs[1].pos[1]);
        assert!(tabs[0].pos[0] > WIDTH / 2);
        assert_eq!(tabs[0].role, Kind::Tab(page == 0));
        assert_eq!(tabs[1].role, Kind::Tab(page == 2));
    }
}

#[test]
fn decimal_entry_accepts_french_not_infinite_or_truncated_values() {
    let r = Value::new(125, 30, 300, "").precision(2);
    assert_eq!(r.number(), "1.25");
    crate::i18n::test_language("fr");
    assert_eq!(r.number(), "1,25");
    assert_eq!(r.parse("1.15"), Some(115));
    assert_eq!(r.parse("3,00"), Some(300));
    for bad in ["", "0,299", "-20", "1,592", "NaN", "1e3", "1.5.5", "4"] {
        assert_eq!(r.parse(bad), None);
    }
}
#[test]
fn the_effect_slider_uses_the_available_width_even_at_minimum_size() {
    let d = Desk::new();
    let s = pages::compose(&d, &View::default(), [MIN_W, MIN_H]);
    let w = s.control(410).unwrap();
    let (l, r) = w.range().unwrap().track(w.pos[2]);
    assert!(r - l > 225 && w.pos[3] >= 44);
    assert_eq!(w.range().unwrap().at(l, w.pos[2]), 1);
    assert_eq!(w.range().unwrap().at(r, w.pos[2]), 60);
}
#[test]
fn sliders_map_extremes_and_allow_negative_angles() {
    let r = Value::new(0, -180, 180, "°");
    let (a, b) = r.track(281);
    assert_eq!(r.at(-500, 281), -180);
    assert_eq!(r.at(900, 281), 180);
    assert!(r.at((a + b) / 2, 281).abs() <= 1);
    assert_eq!(r.parse("-65°"), Some(-65))
}
#[test]
fn inline_color_knobs_keep_the_other_pigment_and_recover_a_hue_from_black() {
    let mut d = Desk::new();
    d.page = 0;
    d.look = Look::default();
    d.look.scene = Scene::Aurora;
    let v = View::default();
    let mode = d.mode;
    let second = d.look.colors()[1];
    for size in [[MIN_W, MIN_H], [1344, 836], [1700, 1050]] {
        let plan = pages::compose(&d, &v, size);
        for id in [
            56, 57, 410, 411, 407, 408, 6200, 6201, 6202, 6203, 6204, 6205,
        ] {
            assert!(plan.control(id).is_some(), "missing {id} at {size:?}");
        }
        for id in 6200..=6205 {
            let name = plan.control(id).unwrap().name();
            let color = plan.control(if id < 6203 { 56 } else { 57 }).unwrap();
            assert!(
                name.starts_with(&color.title),
                "{name} must identify {}",
                color.title
            );
        }
    }
    for (id, n) in [(6200, 240), (6201, 100), (6202, 0), (6202, 100)] {
        fields::change(&mut d, &v, id, n).unwrap();
    }
    assert_eq!(d.look.colors(), [[0, 0, 255], second]);
    assert!(fields::change(&mut d, &v, 6200, 360).is_err());
    assert_eq!(d.mode, mode);
    d.look.scene = Scene::Screen;
    assert!(
        pages::compose(&d, &v, [MIN_W, MIN_H])
            .control(6200)
            .is_none()
    );
    assert!(fields::change(&mut d, &v, 6200, 120).is_err());
}
#[test]
fn led_calibration_picks_without_painting_and_reset_keeps_other_leds() {
    let mut d = Desk::new();
    d.look = Look::default();
    d.zone = 0;
    d.page = 15;
    let v = View::default();
    let click = |d: &mut Desk, id| fields::click(std::ptr::null_mut(), d, &v, id).unwrap();
    click(&mut d, 5240);
    let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(s.control(5241).is_some());
    assert!(s.control(462).is_none());
    fields::change(&mut d, &v, 5241, 58).unwrap();
    fields::change(&mut d, &v, 461, 102).unwrap();
    fields::change(&mut d, &v, 5244, 145).unwrap();
    assert!(fields::change(&mut d, &v, 461, 0).is_err());
    assert_eq!(d.look.paint.trim(d.key(), 101).gamma, 145);
    assert!(d.look.paint.color(d.key(), 101).is_none());
    click(&mut d, 5245);
    assert_eq!(d.look.paint.trim(d.key(), 101), Default::default());
    assert_eq!(d.look.paint.trim(d.key(), 0).gain, [58, 100, 100]);
    click(&mut d, 453);
    assert!(
        pages::compose(&d, &v, [MIN_W, MIN_H])
            .control(462)
            .is_some()
    );
}
#[test]
#[cfg_attr(feature = "mobile-studio-pilot", should_panic = "aperçu publiques")]
fn screen_assignment_can_activate_screen_ambience_without_any_output_or_more_permissions() {
    let mut d = Desk::new();
    d.page = 2;
    d.studio.sources = true;
    d.look.scene = Scene::Aurora;
    let v = View::default();
    let before = (d.mode, d.studio.capture_permission);
    for dims in [[MIN_W, MIN_H], [1344, 836]] {
        let sheet = pages::compose(&d, &v, dims);
        let action = sheet.control(5229).expect("Use screen ambience");
        let back = sheet.control(5228).unwrap();
        assert!(action.pos[1] + action.pos[3] <= back.pos[1]);
        assert_ne!(
            sheet.control(406).unwrap().help,
            sheet.control(5222).unwrap().help
        );
    }
    fields::click(null_mut(), &mut d, &v, 5229).unwrap();
    assert_eq!(d.look.scene, Scene::Screen);
    assert!(
        pages::compose(&d, &v, [MIN_W, MIN_H])
            .control(5229)
            .is_none()
    );
    assert_eq!(before, (d.mode, d.studio.capture_permission));
}
#[test]
fn screen_assignment_edits_the_selected_zone_without_output_consent() {
    let mut d = Desk::new();
    d.page = 0;
    d.look = Look::default();
    d.look.scene = Scene::Screen;
    d.zone = 0;
    let v = View::default();
    let mode = d.mode;
    let size = [MIN_W, MIN_H];
    assert!(pages::compose(&d, &v, size).control(5220).is_some());
    fields::click(std::ptr::null_mut(), &mut d, &v, 5220).unwrap();
    assert_eq!(d.page, 2);
    let p = pages::compose(&d, &v, size);
    for id in 5221..=5227 {
        assert!(p.control(id).is_some(), "control {id}");
    }
    fields::change(&mut d, &v, 5224, 240).unwrap();
    fields::change(&mut d, &v, 5227, -27).unwrap();
    fields::click(std::ptr::null_mut(), &mut d, &v, 5226).unwrap();
    assert!(d.look.sampling.hdr);
    assert_eq!(d.look.grade.boost, -27);
    assert_eq!(d.look.sampling.routes["keyboard"].delay_ms, 240);
    assert!(fields::change(&mut d, &v, 5224, 501).is_err());
    assert!(fields::change(&mut d, &v, 5227, -101).is_err());
    assert!(d.look.sampling.permission.is_none());
    assert_eq!(mode, d.mode);
    fields::change(&mut d, &v, 5224, 0).unwrap();
    assert!(d.look.sampling.routes.is_empty());
    fields::click(std::ptr::null_mut(), &mut d, &v, 5221).unwrap();
    assert!(pages::compose(&d, &v, size).control(5220).is_some());
}
#[test]
fn calibration_opens_inside_layout_and_does_not_start_devices() {
    let mut d = Desk::new();
    d.page = 2;
    d.zone = 0;
    d.studio.tones = true;
    let mut v = View::default();
    let mut screen = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(screen.control(5200).is_some());
    assert!(!screen.control(5210).unwrap().enabled);
    v.samples.insert("keyboard".into(), vec![[1; 3]; 110]);
    screen = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(screen.control(5210).unwrap().enabled);
    let previous = d.mode;
    let original = d.look.clone();
    fields::change(&mut d, &v, 5200, 85).unwrap();
    fields::change(&mut d, &v, 5203, 125).unwrap();
    assert_eq!(d.look.balance["keyboard"].gain, [85, 100, 100]);
    assert_eq!(d.look.balance["keyboard"].gamma, 125);
    assert!(fields::change(&mut d, &v, 5203, 0).is_err());
    assert_eq!(d.look.balance["keyboard"].gamma, 125);
    fields::click(std::ptr::null_mut(), &mut d, &v, 5204).unwrap();
    assert_eq!(d.mode, previous);
    assert_eq!(d.look, original);
    v.paused = true;
    let paused = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(!paused.control(5210).unwrap().enabled);
}
#[test]
fn every_page_has_reachable_controls_at_the_width_breakpoints() {
    let mut desk = Desk::new();
    desk.lib = Library::default();
    desk.look = Look::default();
    desk.rules = Automation {
        layers: vec![Default::default()],
        ..Default::default()
    };
    let mut v = View::default();
    for w in [MIN_W, 1000, 1149, 1150, 1232, 1344, 1440, 1920, 2560] {
        for h in [MIN_H, 708, 782, 836, 900, 1440] {
            for (page, zone, scene) in (0..=19)
                .map(|p| (p, 0, Scene::Screen))
                .chain([
                    (2, 16, Scene::Screen),
                    (2, 16, Scene::Solid),
                    (2, 0, Scene::Solid),
                    (15, 16, Scene::Screen),
                ])
                .chain(
                    [
                        Scene::Camera,
                        Scene::Audio,
                        Scene::Timeline,
                        Scene::Solid,
                        Scene::Heat,
                        Scene::Aurora,
                    ]
                    .map(|s| (0, 0, s)),
                )
            {
                desk.page = page;
                desk.studio.tones = page == 2 && scene == Scene::Solid;
                desk.zone = zone;
                desk.look.scene = scene;
                v.mode = if zone == 16 {
                    desk.mode
                } else {
                    Mode::default()
                };
                let plan = pages::compose(&desk, &v, [w, h]);
                assert_page_geometry(&plan, [w, h]);
            }
        }
    }
}
#[test]
fn a_server_check_is_available_before_selecting_openrgb() {
    let mut d = Desk::new();
    d.page = 3;
    let v = View::default();
    let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(s.control(958).is_some_and(|c| c.enabled));
    assert!(!s.control(86).unwrap().enabled);
    assert!(fields::click(null_mut(), &mut d, &v, 86).is_err());
    assert!(!d.mode.sdk);
    d.mode.sdk = true;
    let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert!(s.control(86).unwrap().enabled);
    fields::click(null_mut(), &mut d, &v, 86).unwrap();
    assert!(!d.mode.sdk);
}
#[test]
fn the_graphics_card_has_its_own_choice_beside_openrgb() {
    let mut d = Desk::new();
    d.page = 3;
    let mut v = View::default();
    v.gpu = true;
    for size in [[MIN_W, MIN_H], [1600, 1000]] {
        for sdk in [false, true] {
            d.mode.sdk = sdk;
            let s = pages::compose(&d, &v, size);
            assert_page_geometry(&s, size);
            assert!(s.control(87).is_some_and(|c| c.enabled));
            assert_eq!(s.control(86).is_some(), sdk);
            for id in [847, 857, 958] {
                assert!(s.control(id).is_some_and(|c| c.enabled));
            }
        }
    }
    let before = d.mode;
    fields::click(null_mut(), &mut d, &v, 87).unwrap();
    assert_eq!(
        d.mode,
        Mode {
            gpu: true,
            ..before
        }
    );
}
#[test]
fn the_memory_asks_windows_first_and_openrgb_steps_aside() {
    let mut d = Desk::new();
    d.page = 3;
    let mut v = View::default();
    (v.gpu, v.ram) = (true, true);
    for size in [[MIN_W, MIN_H], [1600, 1000]] {
        for server in [false, true] {
            let s = pages::compose(&d, &v, size);
            assert_page_geometry(&s, size);
            for id in [87, 88, 846, 847, 856, 857] {
                assert_eq!(s.control(id).is_some_and(|c| c.enabled), !server, "{id}");
            }
            assert_eq!(s.control(958).is_some(), server);
            fields::click(null_mut(), &mut d, &v, 962).unwrap();
        }
    }
    v.mode.usb = 1;
    assert!(fields::click(null_mut(), &mut d, &v, 88).is_err());
    v.mode.usb = 0;
    // Sans ce matériel, Windows n’est pas interrogé et rien n’est choisi.
    fields::click(null_mut(), &mut d, &v, 88).unwrap();
    let refused = d.memory.take().unwrap().join().unwrap();
    assert!(refused.unwrap_err().contains(crate::vengeance::NAME));
    assert!(!d.mode.ram);
}
#[test]
fn changing_rope_mode_is_explicit_and_never_starts_a_device() {
    let mut d = Desk::new();
    d.page = 3;
    let mut v = View::default();
    v.rope_profile = true;
    assert!(!v.permits_lamp(LampMode::Solid));
    v.paired = Some(crate::govee::tests::binding());
    v.rope_profile = false;
    assert!(!v.permits_lamp(LampMode::Zones) && v.permits_lamp(LampMode::Solid));
    v.rope_profile = true;
    for (id, mode) in [
        (474, LampMode::Zones),
        (475, LampMode::Solid),
        (473, LampMode::Off),
    ] {
        let plan = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(plan.control(id).is_some_and(|c| c.enabled), "mode {id}");
        fields::click(null_mut(), &mut d, &v, id).unwrap();
        assert_eq!(d.mode.rope, mode);
        assert_eq!(v.mode, Mode::default());
    }
}
#[test]
fn an_empty_selection_allows_stopping_and_a_master_toggle_restores_the_selection() {
    let mut d = Desk::new();
    d.mode = Mode {
        usb: 0b00101,
        ..Mode::default()
    };
    let mut v = View::default();
    v.mode = d.mode;
    actions::click(null_mut(), &mut d, &v, 10).unwrap();
    let s = pages::compose(&d, &v, [MIN_W, MIN_H]);
    assert_eq!(d.mode.usb, 0);
    assert!(
        s.control(15)
            .is_some_and(|c| c.enabled && c.role == Kind::Primary)
    );
    actions::click(null_mut(), &mut d, &v, 10).unwrap();
    assert_eq!(d.mode.usb, v.mode.usb);
}
#[test]
fn invalid_temperature_edits_are_rejected_without_poisoning_the_next_edit() {
    let mut d = Desk::new();
    let before = d.look.cold;
    let high = i32::from(d.look.hot);
    assert!(fields::change(&mut d, &View::default(), 416, high).is_err());
    assert_eq!(d.look.cold, before);
    assert!(d.look.valid());
}
#[test]
fn resume_points_to_the_exact_outputs_only_after_a_deliberate_pause() {
    let mut d = Desk::new();
    let mut v = View::default();
    v.paused = true;
    let title = |d: &Desk, v: &View, id| {
        pages::compose(d, v, [MIN_W, MIN_H])
            .control(id)
            .unwrap()
            .title
            .clone()
    };
    assert_eq!(title(&d, &v, 16), "Resume");
    v.held = d.mode;
    assert_eq!(title(&d, &v, 17), "Resume");
    assert_eq!(title(&d, &v, 16), "Preview");
    d.mode.usb ^= 1;
    assert_eq!(title(&d, &v, 17), "Sync");
    v.held = d.mode;
    v.restoration = Some("Govee".into());
    assert!(
        !pages::compose(&d, &v, [MIN_W, MIN_H])
            .control(17)
            .unwrap()
            .enabled
    );
}
#[test]
fn space_for_each_window_size() {
    for w in [MIN_W, 1040, 1150, 1344, 1440, 1920, 2560] {
        let s = Sheet::new([w, MIN_H], 0);
        let (a, b) = s.stage();
        assert!(a[2] >= 500 && b[2] >= 314 && a[3] >= 500);
        assert_eq!(a[0] + a[2] + GAP, b[0]);
        assert_eq!(
            b[0] + b[2] + s.work[0],
            w + if w >= 1150 { 200 } else { 64 }
        );
    }
}
