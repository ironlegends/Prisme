use super::*;
use crate::{
    i18n,
    lan::{Mapping, Protocol},
};

#[test]
fn network_controls_fit_at_minimum_size_with_no_live_outputs_in_the_lab() {
    let mut session = Session::default();
    let search = Search::default();
    let mut v = View::default();
    let mut s = Sheet::new([MIN_W, MIN_H], 3);
    let work = s.work;
    assert!(!draw(&mut s, &session, &search, &v, work));
    assert!(s.control(5800).is_some_and(|b| b.enabled));
    session.expanded = true;
    let mut unpaired = Sheet::new([MIN_W, MIN_H], 3);
    draw(&mut unpaired, &session, &search, &v, work);
    assert!(unpaired.control(5804).is_none());
    let mut lamp = govee::tests::binding();
    lamp.layout = ZoneMap::Blend(4);
    v.paired = Some(lamp);
    v.original_areas = Some([[0, 0, 1, 1]; 4].into());
    let mut devices = Sheet::new([MIN_W, MIN_H], 3);
    devices::outputs(&mut devices, &Desk::new(), &v);
    for id in [845, 855, 475] {
        assert!(devices.control(id).unwrap().enabled);
    }
    assert!(!devices.control(474).unwrap().enabled);
    for &(lang, _) in i18n::LANGUAGES {
        i18n::test_language(lang);
        for dims in [[MIN_W, MIN_H], [WIDTH, HEIGHT]] {
            let mut s = Sheet::new(dims, 3);
            let [x, y, w, h] = s.work;
            assert!(draw(&mut s, &session, &search, &v, [x, y, w, h]));
            for id in 5801..=5804 {
                assert!(!s.control(id).unwrap().enabled);
            }
            for base in [5810, 5820, 5830, 5840] {
                assert!(s.control(base + 1).unwrap().edit());
                assert!(s.control(base + 2).unwrap().edit());
                assert!(!s.control(base + 5).unwrap().enabled);
                assert!(s.control(base + 4).unwrap().enabled);
            }
            for (index, a) in s.controls.iter().enumerate() {
                let [ax, ay, aw, ah] = a.pos;
                assert!(
                    ax >= x
                        && ay >= y
                        && ax + aw <= x + w
                        && ay + ah <= y + h
                        && aw > 24
                        && ah >= 20,
                    "{lang} {a:?}"
                );
                for b in &s.controls[index + 1..] {
                    let [bx, by, bw, bh] = b.pos;
                    assert!(
                        a.id != b.id
                            && (ax + aw <= bx || bx + bw <= ax || ay + ah <= by || by + bh <= ay),
                        "{a:?} {b:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn confirmation_identifies_the_exact_numeric_destination_and_led_count() {
    i18n::test_language("en");
    for (protocol, name, port) in [
        (Protocol::Wled, "WLED", "21324"),
        (Protocol::Ddp, "DDP", "4048"),
    ] {
        let t = Target::parse("10.2.3.4", protocol, "121", Mapping::Center, false).unwrap();
        let message = i18n::text(consent(t));
        for part in [
            "10.2.3.4",
            name,
            port,
            "121",
            "UDP",
            "session",
            "unencrypted",
        ] {
            assert!(message.contains(part), "{part} missing from {message}");
        }
    }
}

#[test]
fn all_network_messages_are_embedded_for_all_studio_languages() {
    let mut keys = std::collections::HashSet::new();
    for line in include_str!("../../../locales/network.txt")
        .lines()
        .filter(|l| !l.starts_with("//") && !l.is_empty())
    {
        let fields: Vec<_> = line.split('|').collect();
        assert!(keys.insert(fields[0]));
        assert_eq!(fields.len(), i18n::LANGUAGES.len());
        for (&(lang, _), &label) in i18n::LANGUAGES.iter().zip(&fields) {
            i18n::test_language(lang);
            assert!(!label.trim().is_empty());
            assert_eq!(i18n::tr(fields[0]), label, "{lang}");
        }
    }
    assert!(keys.contains("Éclairage réseau"));
}
