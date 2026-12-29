use super::*;

#[test]
fn a_named_rule_keeps_its_name_and_the_panel_offers_to_change_it() {
    let read = |name: &str| {
        serde_json::from_str::<crate::rules::Rule>(&format!(
            r#"{{{name}"trigger":"Clock","value":"18:30","action":"Next","enabled":true}}"#
        ))
    };
    let old = read("").unwrap();
    assert_eq!(rule_name(&old), "Heure locale · 18:30");
    assert!(!serde_json::to_string(&old).unwrap().contains("name"));
    let named = read(r#""name":"Soirée","#).unwrap();
    assert_eq!(rule_name(&named), "Soirée");
    assert_eq!(rule_trigger(&named), rule_name(&old));
    assert!(named.same_steps(&old));
    assert!(read(r#""name":" ","#).is_err());
    let mut d = desk();
    d.rules.managing = true;
    assert!(check(&d).control(5444).is_none());
    d.rules.layers[0].rules.push(named);
    for (code, _) in crate::i18n::LANGUAGES {
        crate::i18n::test_language(code);
        let plan = check(&d);
        assert!(plan.control(5444).is_some() && plan.control(5445).is_some());
    }
    crate::i18n::test_language("en");
}

fn desk() -> Desk {
    let mut d = Desk::new();
    d.rules = Automation {
        layers: vec![Default::default()],
        ..Default::default()
    };
    d.page = 6;
    d.lib = Library::default();
    d
}

fn check(d: &Desk) -> Sheet {
    let plan = pages::compose(d, &View::default(), [MIN_W, MIN_H]);
    layout::assert_page_geometry(&plan, [MIN_W, MIN_H]);
    plan
}

#[test]
fn rules_editor_supports_steps_and_recording_without_activating_a_layer() {
    let mut d = desk();
    let v = View::default();
    let plan = check(&d);
    for id in [
        205, 560, 561, 114, 115, 5400, 5401, 5405, 5406, 5407, 5410, 5419, 5420,
    ] {
        assert!(plan.control(id).is_some(), "{id}");
    }
    fields::click(null_mut(), &mut d, &v, 5401).unwrap();
    let plan = check(&d);
    assert!(plan.control(5402).unwrap().enabled);
    assert!(!plan.control(5403).unwrap().enabled);
    fields::click(null_mut(), &mut d, &v, 5410).unwrap();
    let plan = check(&d);
    assert!(plan.control(5411).is_some());
    assert!(!plan.control(114).is_some_and(|c| c.enabled));
    fields::click(null_mut(), &mut d, &v, 5418).unwrap();
    assert_eq!(check(&d).control(5400).unwrap().title, "Step 2 of 2");
    assert!(!d.rules.active);
    assert!(d.rules.book().rules.is_empty());
}

#[test]
fn rules_saved_steps_can_be_edited_but_require_session_consent_to_test() {
    let mut d = desk();
    d.rules.layers[0]=serde_json::from_str(r#"{"rules":[{"trigger":"Clock","value":"18:30","action":"Next","enabled":true,"program":{"repeat":2,"then":[{"action":{"Level":74},"delay_ms":234}]}}]}"#).unwrap();
    let rule = d.rules.selected().unwrap().clone();
    for _ in 0..4 {
        d.rules.layers[0].rules.push(rule.clone());
    }
    let v = View::default();
    let plan = check(&d);
    assert!(!plan.control(119).unwrap().enabled);
    assert!(fields::click(null_mut(), &mut d, &v, 119).is_err());
    fields::click(null_mut(), &mut d, &v, 565).unwrap();
    fields::click(null_mut(), &mut d, &v, 5404).unwrap();
    let plan = check(&d);
    for (id, n) in [(5405, 234), (5406, 2), (5408, 74)] {
        assert_eq!(plan.control(id).unwrap().range().unwrap().current, n);
    }
    fields::click(null_mut(), &mut d, &v, 569).unwrap();
    assert_eq!(d.rules.selected(), Some(&rule));
    fields::click(null_mut(), &mut d, &v, 5421).unwrap();
    assert!(check(&d).control(5422).is_some());
}

#[test]
fn rules_english_labels_cover_draft_recording_and_layer_management() {
    crate::i18n::test_language("en");
    let mut d = desk();
    let page = check(&d);
    for (id, label) in [
        (5401, "Add step"),
        (5406, "Repeats"),
        (5407, "Always"),
        (5410, "Record steps"),
        (5421, "Manage layer"),
    ] {
        assert_eq!(page.control(id).unwrap().title, label);
    }
    d.rules.draft.record();
    assert_eq!(check(&d).control(5417).unwrap().title, "Use steps");
    d.rules.draft.finish(false);
    d.rules.managing = true;
    assert_eq!(check(&d).control(5426).unwrap().title, "Import layer names");
}

#[test]
fn rules_pause_and_layer_switch_do_not_replay_pending_steps() {
    let mut d = desk();
    let mut view = View::default();
    let saved: crate::rules::Rule = serde_json::from_str(
        r#"{
        "trigger":"Start","value":"game.exe","action":"Next","enabled":true,
        "program":{"repeat":2,"delay_ms":500}
    }"#,
    )
    .unwrap();
    d.rules.layers[0].rules.push(saved.clone());
    d.rules.layers.push(Default::default());
    let now = std::time::Instant::now();
    d.rules.active = true;
    let (scan, reply) = d
        .rules
        .matcher
        .prepare(&d.rules.layers[0], |_| true)
        .unwrap();
    d.stop_aux();
    assert!(reply.send(scan).is_err());
    assert!(d.rules.playback.start(true, 0, &saved, now));
    view.paused = true;
    actions::advance(null_mut(), &mut d, &view);
    assert!(!d.rules.playback.running());
    assert!(d.rules.playback.start(true, 0, &saved, now));
    actions::click(null_mut(), &mut d, &view, 122).unwrap();
    assert!(!d.rules.active);
    assert!(!d.rules.playback.running());
    assert_eq!(d.rules.layer, 1);
}

#[test]
fn light_rules_play_on_a_locked_or_dark_pc_and_the_others_wait() {
    use crate::desktop::{Away, simulate};
    let mut d = desk();
    let mut v = View::default();
    // La première est la règle de l’essai sur l’iPhone : 27 %, puis Aurore boréale.
    d.rules.layers[0] = serde_json::from_str(
        r#"{"rules":[
        {"trigger":"Idle","value":"10","action":{"Level":27},"enabled":true,
         "program":{"then":[{"action":{"Scene":1},"delay_ms":1}]}},
        {"trigger":"Clock","value":"18:30","action":{"Level":50},"enabled":true,
         "program":{"then":[{"action":{"Scene":0},"delay_ms":1}]}},
        {"trigger":"Shortcut","value":"1","action":"Next","enabled":true}]}"#,
    )
    .unwrap();
    d.rules.active = true;
    let wait = || std::thread::sleep(std::time::Duration::from_millis(5));
    let test = |d: &mut Desk, v: &View, rule| {
        d.rules.index = rule;
        actions::click(null_mut(), d, v, 119)
    };
    for (away, reason) in [
        (Away::Locked, "Déverrouille le PC"),
        (Away::Dark, "Rallume l’écran"),
    ] {
        d.look = Default::default();
        simulate(Some(away), || {
            test(&mut d, &v, 0).unwrap();
            wait();
            actions::advance(null_mut(), &mut d, &v);
            assert_eq!((d.look.level, d.look.scene), (27, Scene::Aurora));
            // Une étape sur l’écran suffit : rien ne joue, pas même la lumière qui la précède.
            assert!(test(&mut d, &v, 1).unwrap_err().contains(reason));
            assert_eq!(d.look.level, 27);
            // « Scène suivante » ne tombe jamais sur l’ambiance écran.
            d.look.scene = *studio::SCENES.last().unwrap();
            test(&mut d, &v, 2).unwrap();
            assert_eq!(d.look.scene, Scene::Aurora);
        });
        // Commencée PC réveillé, elle s’arrête avant l’étape sur l’écran.
        simulate(None, || test(&mut d, &v, 1).unwrap());
        simulate(Some(away), || {
            wait();
            actions::advance(null_mut(), &mut d, &v);
        });
        assert!(!d.rules.playback.running());
        assert_eq!((d.look.level, d.look.scene), (50, Scene::Aurora));
    }
    // PC réveillé, la même règle va au bout. Le pilote, lui, n’affiche jamais l’écran.
    simulate(None, || {
        test(&mut d, &v, 1).unwrap();
        wait();
        actions::advance(null_mut(), &mut d, &v);
    });
    let screen = !cfg!(feature = "mobile-studio-pilot");
    assert_eq!(d.look.scene.uses_screen(), screen);
    // Une vraie pause arrête tout, et le dit.
    v.paused = true;
    simulate(Some(Away::Dark), || {
        assert!(
            test(&mut d, &v, 0)
                .unwrap_err()
                .starts_with("Prisme est en pause.")
        );
    });
    assert_eq!(d.look.level, 50);
}

#[test]
fn rules_invalid_numeric_edits_and_stale_changes_cannot_mutate_recordings() {
    let mut d = desk();
    let v = View::default();
    let before = d.look.clone();
    fields::change(&mut d, &v, 5405, 775).unwrap();
    fields::change(&mut d, &v, 5406, 3).unwrap();
    for (id, n) in [(5405, -1), (5405, 60001), (5406, 0), (5406, 17), (5408, 50)] {
        assert!(fields::change(&mut d, &v, id, n).is_err());
    }
    d.rules.draft.record();
    assert!(fields::change(&mut d, &v, 5405, 123).is_err());
    d.rules.draft.finish(false);
    assert_eq!(d.rules.draft.current().delay_ms, 775);
    assert_eq!(d.rules.draft.repeat, 3);
    assert_eq!(d.look, before);
}
