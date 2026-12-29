//! La page « Suivi matériel » avec des applications inventées.
use super::*;
use crate::monitor::apps::fictive;

fn desk() -> Desk {
    crate::i18n::test_language("fr");
    let mut d = Desk::new();
    d.page = 5;
    let now = archive::now();
    d.last_sample = Some(now);
    for age in (0..3).rev() {
        d.history.push_back(Metrics {
            sampled_at: Some(now - age),
            cpu_pct: Some(40),
            gpu_pct: Some(20),
            used_mib: Some(16_000),
            total_mib: Some(32_000),
            apps: Some(fictive(age as u32 * 100)),
            ..Default::default()
        });
    }
    d
}
fn sheet(d: &Desk, size: Pt) -> Sheet {
    pages::compose(d, &View::default(), size)
}
fn line(s: &Sheet, id: u32) -> (String, u32) {
    let w = s.control(id).unwrap();
    let Kind::Usage(l) = &w.role else { panic!() };
    (w.title.clone(), l.id)
}
fn press(d: &mut Desk, id: u32) {
    let s = sheet(d, [WIDTH, HEIGHT]);
    let target = matches!(id, 6620..).then(|| line(&s, id).1);
    pick(d, id, target);
}

#[test]
fn every_view_fits_from_the_smallest_window_to_a_large_one() {
    let sizes = [[MIN_W, MIN_H], [1150, 696], [WIDTH, HEIGHT], [1920, 1080]];
    let check = |d: &Desk| {
        for size in sizes {
            let s = sheet(d, size);
            layout::assert_control_geometry(&s, 6600..=6659);
            let [_, top, _, height] = s.work;
            for m in &s.marks {
                if let Mark::Text([_, y, w, h], text, ..) = m {
                    assert!(*w > 40 && y + h <= top + height, "{size:?} {text}");
                }
            }
        }
    };
    let mut d = desk();
    for compact in [false, true] {
        d.look.dashboard.compact = compact;
        for card in 0..4 {
            d.focus_card = card;
            d.apps = Panel::default();
            check(&d);
        }
        for step in [6620, 6612, 6640, 6610, 6610, 6601, 6620, 6612, 6611] {
            press(&mut d, step);
            check(&d);
        }
    }
}

#[test]
fn the_list_names_who_answers_then_goes_down_to_one_process() {
    let mut d = desk();
    let s = sheet(&d, [WIDTH, HEIGHT]);
    assert_eq!(line(&s, 6620).0, "Rendu 3D");
    assert!(s.control(340).is_some());
    press(&mut d, 6620);
    press(&mut d, 6612);
    press(&mut d, 6640);
    let s = sheet(&d, [WIDTH, HEIGHT]);
    assert_eq!(line(&s, 6610).0, "calcul.exe");
    for _ in 0..2 {
        press(&mut d, 6610);
    }
    // Le tableau trie par la mesure choisie et remplace la courbe.
    press(&mut d, 6601);
    press(&mut d, 6616);
    let s = sheet(&d, [WIDTH, HEIGHT]);
    assert!(s.control(340).is_none());
    assert_eq!(line(&s, 6620).0, "Navigateur");
    press(&mut d, 6608);
    let s = sheet(&d, [WIDTH, HEIGHT]);
    assert_eq!(line(&s, 6620).0, "Système (noyau de Windows)");
    d.apps.focus();
    assert!(sheet(&d, [WIDTH, HEIGHT]).control(340).is_some());
}

#[test]
fn a_held_instant_survives_the_curve_and_a_name_stays_literal() {
    let mut d = desk();
    let past = d.history[0].clone();
    d.apps.hold(&past);
    d.history.clear();
    d.last_sample = None;
    let s = sheet(&d, [WIDTH, HEIGHT]);
    assert_eq!(line(&s, 6620).0, "Rendu 3D");
    assert_eq!(s.control(6600).unwrap().title, "Direct");
    crate::i18n::test_language("en");
    let s = sheet(&d, [WIDTH, HEIGHT]);
    assert_eq!(s.control(6600).unwrap().title, "Live");
    assert!((6620..6630).any(|id| s.control(id).is_some_and(|w| w.title == "Mémoire")));
    crate::i18n::test_language("fr");
    press(&mut d, 6600);
    assert!(sheet(&d, [WIDTH, HEIGHT]).control(6620).is_none());
}

#[test]
fn amounts_never_turn_a_missing_value_into_zero() {
    crate::i18n::test_language("fr");
    assert_eq!(value(Measure::Cpu, None), "—");
    assert_eq!(value(Measure::Cpu, Some(0)), "0 %");
    assert_eq!(value(Measure::Cpu, Some(57)), "5,7 %");
    assert_eq!(value(Measure::Gpu, Some(864)), "86 %");
    assert_eq!(value(Measure::Ram, Some(300 << 10)), "300 Mio");
    assert_eq!(value(Measure::Ram, Some(2600 << 10)), "2,5 Gio");
    assert_eq!(value(Measure::Vram, Some(5 << 20)), "≈ 5,0 Gio");
    assert_eq!(value(Measure::Io, Some(1536)), "1,5 Mio/s");
    let mut m = Metrics {
        vram_used_mib: Some(256),
        vram_total_mib: Some(512),
        ..Default::default()
    };
    let vram = |m: &Metrics| total(Measure::Vram, m, &Reading::default());
    assert_eq!(vram(&m), "256 / 512 Mio");
    m.vram_total_mib = Some(8192);
    assert_eq!(vram(&m), "0,2 / 8,0 Gio");
}
