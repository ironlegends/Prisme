//! Contrôles des séquences et de leur fichier. Tests seulement.
use super::*;

fn parse(suffix: &str) -> Result<Rule, serde_json::Error> {
    serde_json::from_str(&format!(
        r#"{{"trigger":"Clock","value":"18:30","enabled":true,"action":"Next"{suffix}}}"#
    ))
}

#[test]
fn rules_reject_unknown_commands_and_invalid_steps_anywhere() {
    for extra in [
        r#","script":"unknown""#,
        r#","program":{"then":[{"action":{"Scene":12}}]}"#,
        r#","program":{"then":[{"action":{"Scene":999}}]}"#,
        r#","program":{"then":[{"action":{"Level":101}}]}"#,
        r#","program":{"then":[{"action":{"Media":0}}]}"#,
        r#","program":{"then":[{"action":"Next","script":"unsupported"}]}"#,
        r#","program":{"then":[{"action":"Pause"},{"action":"Previous"}]}"#,
        r#","program":{"condition":"Unknown"}"#,
        r#","program":{"delay_ms":60001}"#,
        r#","program":{"repeat":0}"#,
        r#","program":{"repeat":17}"#,
        r#","program":{"delay_ms":60000,"repeat":11}"#,
    ] {
        assert!(!parse(extra).is_ok_and(|rule| rule.valid()), "{extra}");
    }
}

#[test]
fn rules_preserve_checked_steps_and_legacy_files() {
    for i in [13, 15, 16] {
        let extra =
            r#","program":{"then":[{"action":{"Scene":INDEX}}]}"#.replace("INDEX", &i.to_string());
        let rule = parse(&extra).unwrap();
        assert!(rule.valid() && rule.retired(&Default::default()));
    }
    let legacy = parse("").unwrap();
    assert!(legacy.valid());
    let mut data = serde_json::to_value(&legacy).unwrap();
    assert!(data.get("program").is_none());
    data["program"] = serde_json::json!({
        "repeat": 2,
        "then": [{"delay_ms": 100, "action": {"Level": 72}, "condition": "PlaylistOn"}]
    });
    let rule: Rule = serde_json::from_value(data.clone()).unwrap();
    assert!(rule.valid());
    let result = serde_json::to_value(rule).unwrap();
    assert_eq!(result["program"]["then"], data["program"]["then"]);
    assert_eq!(result["program"]["repeat"], 2);
}

#[test]
fn rules_limit_program_cost_before_execution() {
    for (count, repeat, valid) in [(31, 8, true), (32, 1, false), (31, 9, false)] {
        let steps = vec![r#"{"action":"Next"}"#; count].join(",");
        let data = format!(r#","program":{{"repeat":{repeat},"then":[{steps}]}}"#);
        assert_eq!(
            parse(&data).is_ok_and(|rule| rule.valid()),
            valid,
            "{count} + first, ×{repeat}"
        );
    }
    for extra in [
        r#","program":{"delay_ms":1}"#,
        r#","program":{"repeat":2}"#,
        r#","program":{"then":[{"action":"Next"}]}"#,
    ] {
        let source = format!(
            r#"{{"trigger":"Shortcut","value":"1","enabled":true,"action":{{"Media":1}}{extra}}}"#
        );
        assert!(!serde_json::from_str::<Rule>(&source).is_ok_and(|rule| rule.valid()));
    }
}

#[test]
fn rules_layer_labels_are_bounded_and_never_hide_commands() {
    for layer in [
        r#"{"name":"a\nb","rules":[]}"#,
        r#"{"name":"   ","rules":[]}"#,
        r#"{"name":"Longer than the allowed length of a local layer name","rules":[]}"#,
        r#"{"name":"Macro","onLoad":"run","rules":[]}"#,
    ] {
        assert!(serde_json::from_str::<Book>(layer).is_err(), "{layer}");
    }
}

use std::time::{Duration, Instant};

#[test]
fn rules_repeat_on_deadlines_and_check_conditions_at_each_step() {
    let rule = parse(r#","program":{"delay_ms":100,"repeat":2,"then":[{"delay_ms":250,"action":{"Level":75},"condition":"PlaylistOn"}]}"#).unwrap();
    let t = Instant::now();
    let at = |ms| t + Duration::from_millis(ms);
    let mut p = Playback::default();
    assert!(!p.start(false, 0, &rule, t));
    assert!(!p.running());
    assert!(p.start(true, 0, &rule, t));
    assert!(!p.start(true, 0, &rule, at(50)));
    assert_eq!(p.take(at(99), false, 50), None);
    assert_eq!(p.take(at(100), false, 50), Some(Action::Next));
    assert_eq!(p.take(at(349), true, 50), None);
    assert_eq!(p.take(at(350), true, 50), Some(Action::Level(75)));
    assert_eq!(p.take(at(450), false, 50), Some(Action::Next));
    assert_eq!(p.take(at(700), false, 50), None);
    assert!(!p.running());
}

#[test]
fn rules_stop_clears_delays_pause_cancels_peers_and_disabled_rules_never_run() {
    let mut rule = parse(r#","program":{"delay_ms":100}"#).unwrap();
    let pause = Rule {
        action: Action::Pause,
        ..parse("").unwrap()
    };
    let t = Instant::now();
    let later = t + Duration::from_secs(120);
    let mut p = Playback::default();
    assert!(p.start(true, 1, &rule, t));
    p.stop();
    assert_eq!(p.take(later, true, 0), None);
    assert!(p.start(true, 1, &rule, t));
    assert!(p.start(true, 2, &pause, t));
    assert_eq!(p.take(t, false, 50), Some(Action::Pause));
    assert!(!p.running());
    assert_eq!(p.take(later, true, 0), None);
    rule.enabled = false;
    assert!(!p.start(true, 1, &rule, t));
    rule.enabled = true;
    rule.program.repeat = 0;
    assert!(!p.start(true, 1, &rule, t));
}

#[test]
fn rules_one_step_per_clock_tick_even_if_late() {
    let rule = parse(r#","program":{"repeat":2,"delay_ms":20,"condition":"BelowHalf","then":[{"action":"Previous","delay_ms":40,"condition":"AtLeastHalf"}]}"#).unwrap();
    let t = Instant::now();
    let at = |ms| t + Duration::from_millis(ms);
    let mut p = Playback::default();
    for id in 0..32 {
        assert!(p.start(true, id, &rule, t));
    }
    assert!(!p.start(true, 32, &rule, t));
    p.stop();
    assert!(p.start(true, 0, &rule, t));
    assert_eq!(p.take(at(500), true, 49), Some(Action::Next));
    assert_eq!(p.take(at(539), false, 50), None);
    assert_eq!(p.take(at(540), false, 50), Some(Action::Previous));
    assert_eq!(p.take(at(560), true, 50), None);
    assert_eq!(p.take(at(600), false, 49), None);
    assert!(!p.running());
}

#[test]
fn rules_shortcuts_match_digits_and_canonical_function_keys_only() {
    let mut r = parse("").unwrap();
    r.trigger = Trigger::Shortcut;
    for value in ["1", "9", "F1", "F11"] {
        r.value = value.into();
        assert!(r.valid(), "{value}");
    }
    for value in ["0", "10", "F12", "F13", "F0", "F01", "f1", "Alt+F3", "1+2"] {
        r.value = value.into();
        assert!(!r.valid(), "{value}");
    }
}

#[test]
fn rules_preflight_refuses_missing_or_sensitive_profiles_even_at_the_end() {
    use crate::studio::{Library, Look, Scene};
    let mut lib = Library::default();
    let rule = parse(r#","program":{"then":[{"action":{"Saved":1}}]}"#).unwrap();
    assert!(!rule.profiles_available(&lib));
    for scene in [Scene::Camera, Scene::Audio, Scene::Aurora] {
        let mut look = Look::default();
        look.scene = scene;
        lib.set(1, "Example", look).unwrap();
        assert_eq!(rule.profiles_available(&lib), scene != Scene::Audio);
        assert_eq!(rule.retired(&lib), scene == Scene::Camera);
    }
}

#[test]
fn rules_export_round_trip_disables_imported_entries_and_preserves_session_file() {
    let folder = std::env::temp_dir().join(format!("prisme-rules-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let rule =
        parse(r#","program":{"repeat":3,"then":[{"action":"Previous","delay_ms":80}]}"#).unwrap();
    let book = Book {
        name: "Studio".into(),
        rules: vec![rule],
    };
    let first = files::export(&folder, &book).unwrap();
    let next = files::export(&folder, &book).unwrap();
    assert_ne!(first, next);
    assert_eq!(files::names(&folder).unwrap().len(), 2);
    files::save(&folder, std::slice::from_ref(&book)).unwrap();
    assert_eq!(files::load(&folder).unwrap(), std::slice::from_ref(&book));
    let mut inactive = book.clone();
    inactive.rules[0].enabled = false;
    assert_eq!(
        files::import(&folder, &first, &Default::default()).unwrap(),
        [inactive]
    );
    assert_eq!(files::load(&folder).unwrap(), [book]);
    for name in [&first, &next, "macros.json"] {
        std::fs::remove_file(folder.join(name)).unwrap();
    }
    std::fs::remove_dir(folder).unwrap();
}

#[test]
fn rules_files_reject_paths_oversize_and_unknown_commands_without_repair() {
    let folder = std::env::temp_dir().join(format!("prisme-bad-rules-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join("macros.json");
    let original = br#"[{"rules":[],"launch":"unknown"}]"#;
    std::fs::write(&path, original).unwrap();
    assert!(files::load(&folder).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let file = "candidate.prisme-macros.json";
    let lib = crate::studio::Library::default();
    std::fs::write(folder.join(file), br#"[{"rules":[]}]"#).unwrap();
    assert!(files::import(&folder, file, &lib).is_ok());
    for bad in [
        r#".\candidate.prisme-macros.json"#,
        "../candidate.prisme-macros.json",
        "macros.json",
        "x:payload.prisme-macros.json",
    ] {
        assert!(files::import(&folder, bad, &lib).is_err());
    }
    for extra in [
        r#","program":{"then":[{"action":{"Saved":1}}]}"#,
        r#","program":{"then":[{"action":{"Scene":12}}]}"#,
    ] {
        let rule = parse(extra).unwrap();
        let json = serde_json::to_vec(&[Book {
            name: String::new(),
            rules: vec![rule],
        }])
        .unwrap();
        std::fs::write(folder.join(file), json).unwrap();
        assert!(files::import(&folder, file, &lib).is_err());
    }
    std::fs::File::create(folder.join(file))
        .unwrap()
        .set_len(4_194_305)
        .unwrap();
    assert!(files::import(&folder, file, &lib).is_err());
    std::fs::remove_file(folder.join(file)).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(folder).unwrap();
}

#[test]
fn rules_edit_all_steps_without_changing_saved_order_until_commit() {
    let rule =
        parse(r#","program":{"repeat":3,"then":[{"action":"Previous","delay_ms":80}]}"#).unwrap();
    let mut edit = Editor::from_rule(&rule);
    assert_eq!(edit.rule(Trigger::Clock, "18:30".into()), rule);
    assert!(!edit.move_by(-1));
    assert!(edit.move_by(1));
    assert_eq!(edit.current().action, Action::Next);
    assert_eq!(
        edit.rule(Trigger::Clock, "18:30".into()).action,
        Action::Previous
    );
    assert_eq!(rule.action, Action::Next);
    edit.remove();
    assert_eq!(edit.current().delay_ms, 80);
    edit.remove();
    assert_eq!(edit.current().action, Action::Previous);
    for _ in 1..32 {
        assert!(edit.insert());
    }
    assert!(!edit.insert());
    assert_eq!(edit.steps.len(), 32);
}

#[test]
fn rules_pad_stores_only_consenting_mapped_actions_and_can_be_discarded() {
    let t = Instant::now();
    let mut edit = Editor::default();
    assert!(!edit.press(true, 0, t));
    edit.record();
    assert!(!edit.press(false, 0, t));
    assert!(!edit.press(true, 99, t));
    assert!(edit.press(true, 0, t));
    assert!(edit.press(true, 1, t + Duration::from_millis(348)));
    assert_eq!(edit.steps.len(), 1);
    edit.finish(false);
    assert!(!edit.press(true, 0, t));
    assert_eq!(edit.steps.len(), 1);
    edit.record();
    assert!(edit.press(true, 0, t));
    assert!(edit.press(true, 1, t + Duration::from_millis(348)));
    edit.finish(true);
    assert_eq!(edit.steps.len(), 2);
    assert_eq!(edit.steps[0].action, Action::Next);
    assert_eq!(edit.steps[1].action, Action::Previous);
    assert_eq!(edit.steps[1].delay_ms, 348);
    edit.record();
    for i in 0..32 {
        assert!(edit.press(true, 0, t + Duration::from_millis(i)));
    }
    assert!(!edit.press(true, 0, t + Duration::from_millis(33)));
    edit.finish(true);
    assert_eq!(edit.steps.len(), 32);
}

#[test]
fn rules_signal_layer_conversion_has_no_actions_and_refuses_unrecognized_data() {
    let clean = files::signal_layer("Ambient", 0, 1).unwrap();
    assert_eq!(clean.name, "Ambient");
    assert!(clean.rules.is_empty());
    assert!(files::signal_layer("Ambient", 1, 1).is_err());
    assert!(files::signal_layer("Ambient", 0, 2).is_err());
    assert!(files::signal_layer("Invalid\n", 0, 1).is_err());
}

#[test]
fn rules_pair_conditions_at_execution_and_share_only_the_session_counter() {
    let rule = parse(r#","program":{
        "repeat":2,"condition":{"Pass":1},"join":{"And":"PlaylistOff"},"counter":{"Set":99},
        "then":[
            {"action":"Previous","delay_ms":50,"condition":{"CounterAtLeast":99},"join":{"Or":"PlaylistOn"},"counter":"Increment"},
            {"action":{"Level":20},"condition":{"CounterAtLeast":100},"join":{"And":{"BrightnessBelow":41}}},
            {"action":{"Level":80},"condition":{"CounterBelow":100},"counter":"Decrement"}
        ]}"#).unwrap();
    assert!(rule.valid());
    let mut edit = Editor::from_rule(&rule);
    assert!(edit.move_by(1));
    assert!(edit.move_by(-1));
    assert_eq!(edit.rule(Trigger::Clock, "18:30".into()), rule);
    let mut player = Playback::default();
    let t = Instant::now();
    let t1 = t + Duration::from_millis(50);
    let t2 = t1 + Duration::from_millis(50);
    assert!(player.start(true, 0, &rule, t));
    assert_eq!(player.take(t, false, 40), Some(Action::Next));
    assert_eq!(player.take(t, false, 40), None);
    assert_eq!(player.take(t1, false, 40), Some(Action::Previous));
    assert_eq!(player.take(t1, false, 41), None);
    assert_eq!(player.take(t1, false, 40), None);
    assert_eq!(player.take(t1, false, 40), None);
    assert_eq!(player.take(t2, false, 40), Some(Action::Previous));
    assert_eq!(player.take(t2, false, 40), Some(Action::Level(20)));
    assert_eq!(player.take(t2, false, 40), None);
    assert!(!player.running());
    let other =
        parse(r#","program":{"condition":{"CounterAtLeast":100},"join":{"Or":"PlaylistOn"}}"#)
            .unwrap();
    assert!(player.start(true, 1, &other, t2));
    assert_eq!(player.take(t2, false, 40), Some(Action::Next));
    player.stop();
    assert!(player.start(true, 1, &other, t2));
    assert_eq!(player.take(t2, false, 40), None);
    assert!(player.start(true, 1, &other, t2));
    assert_eq!(player.take(t2, true, 40), Some(Action::Next));
}

#[test]
fn rules_never_accept_unknown_or_out_of_bounds_counter_operations() {
    for program in [
        r#"{"condition":{"Pass":0}}"#,
        r#"{"condition":{"Pass":2}}"#,
        r#"{"variable":"E"}"#,
        r#"{"condition":{"Pass":17}}"#,
        r#"{"condition":{"CounterAtLeast":101}}"#,
        r#"{"condition":{"BrightnessBelow":0}}"#,
        r#"{"counter":{"Set":101}}"#,
        r#"{"counter":{"Run":"file"}}"#,
        r#"{"join":{"Xor":"Always"}}"#,
        r#"{"then":[{"action":"Next","join":{"And":{"BrightnessAtLeast":101}}}]}"#,
    ] {
        assert!(
            !parse(&format!(r#","program":{program}"#)).is_ok_and(|r| r.valid()),
            "{program}"
        );
    }
}

#[test]
fn rules_import_lighting_sheet_converts_all_layers_and_rejects_unsafe_content() {
    let folder = std::env::temp_dir().join(format!("prisme-lighting-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let name = "example.prisme-macros.json";
    let file = folder.join(name);
    let lib = crate::studio::Library::default();
    let import = |data: &str| {
        std::fs::write(&file, data).unwrap();
        files::import(&folder, name, &lib)
    };
    let sheet = r#"{"format":"prisme-lighting-v1","layers":[
        {"name":"Focus","rules":[{"on":"Foreground","value":"draw.exe","repeat":2,
        "steps":[{"action":{"Scene":1},"condition":"PlaylistOff","counter":"Increment"},
        {"delay_ms":250,"action":{"Level":75},"condition":{"CounterAtLeast":2}}]}]},
        {"name":"Night","rules":[{"on":"Clock","value":"22:00","steps":[{"action":"Next"}]}]}
    ]}"#;
    let result = import(sheet);
    let media = import(
        r#"[{"rules":[{"trigger":"Shortcut","value":"1","enabled":true,"action":{"Media":1}}]}]"#,
    );
    let mut accepted = vec![];
    for (from, to) in [
        ("prisme-lighting-v1", "prisme-lighting-v2"),
        (r#""action":"Next""#, r#""action":"Next","exec":"bad""#),
        ("draw.exe", "folder/draw.exe"),
        (r#""Level":75"#, r#""Saved":2"#),
        (r#""Level":75"#, r#""Scene":12"#),
        (r#""Level":75"#, r#""Media":1"#),
        (r#"[{"action":"Next"}]"#, "[]"),
        (r#"[{"action":"Next"}]"#, r#"[["Next"]]"#),
        (r#""action":"Next""#, r#""action":{"Next":null}"#),
        (r#""repeat":2"#, r#""repeat":2,"repeat":1"#),
        (r#""repeat":2"#, r#""repeat":null"#),
        (
            r#""on":"Foreground""#,
            r#""on":"Foreground","enabled":true"#,
        ),
        ("draw.exe", r"draw\u202e.exe"),
    ] {
        if import(&sheet.replace(from, to)).is_ok() {
            accepted.push(to);
        }
    }
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(folder).unwrap();
    assert!(accepted.is_empty(), "{accepted:?}");
    let layers = result.unwrap();
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0].name, "Focus");
    assert!(layers.iter().flat_map(|b| &b.rules).all(|r| !r.enabled));
    let rule = &layers[0].rules[0];
    assert_eq!(rule.trigger, Trigger::Foreground);
    assert_eq!(rule.action, Action::Scene(1));
    assert_eq!(rule.program.repeat, 2);
    assert_eq!(rule.program.then[0].delay_ms, 250);
    assert_eq!(rule.program.then[0].action, Action::Level(75));
    assert!(media.is_err());
}

#[test]
fn rules_power_triggers_require_explicit_valid_values() {
    for (trigger, value, ok) in [
        ("Power", "AC", true),
        ("Power", "DC", true),
        ("Power", "unknown", false),
        ("BatteryBelow", "15", true),
        ("BatteryBelow", "0", false),
        ("BatteryBelow", "101", false),
        ("BatteryBelow", "+25", false),
    ] {
        let rule = format!(
            r#"{{"trigger":"{trigger}","value":"{value}","action":"Next","enabled":true}}"#
        );
        assert_eq!(
            serde_json::from_str::<Rule>(&rule).is_ok_and(|r| r.valid()),
            ok,
            "{rule}"
        );
    }
}

#[test]
fn rules_export_refuses_a_nonportable_media_shortcut_without_writing() {
    let mut rule = parse("").unwrap();
    rule.trigger = Trigger::Shortcut;
    rule.value = "F1".into();
    rule.action = Action::Media(1);
    let book = Book {
        name: String::new(),
        rules: vec![rule],
    };
    let folder = std::env::temp_dir().join(format!("prisme-media-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let result = files::export(&folder, &book);
    let empty = files::names(&folder).unwrap().is_empty();
    if let Ok(name) = &result {
        std::fs::remove_file(folder.join(name)).unwrap();
    }
    std::fs::remove_dir(folder).unwrap();
    assert!(result.is_err() && empty);
}

#[test]
fn rules_isolate_variables_and_capture_brightness_before_the_step() {
    let r = parse(
        r#","program":{"variable":"D","counter":"Brightness","then":[
        {"action":"Next","variable":"B","counter":"Decrement","condition":{"CounterBelow":1}},
        {"action":"Previous","variable":"D","condition":{"CounterAtLeast":63}},
        {"action":"Next","variable":"D","condition":{"CounterAtLeast":64}},
        {"action":"Next","condition":{"CounterAtLeast":1}}
    ]}"#,
    )
    .unwrap();
    assert_eq!(
        Editor::from_rule(&r).rule(Trigger::Clock, "18:30".into()),
        r
    );
    let mut player = Playback::default();
    let t = Instant::now();
    assert!(player.start(true, 0, &r, t));
    assert_eq!(player.take(t, false, 63), Some(Action::Next));
    assert_eq!(player.take(t, false, 80), Some(Action::Next));
    assert_eq!(player.take(t, false, 80), Some(Action::Previous));
    assert_eq!(player.take(t, false, 80), None);
    assert_eq!(player.take(t, false, 80), None);
}

#[test]
fn rules_documented_lighting_example_runs_only_after_explicit_enable() {
    let source = include_str!("../../docs/MACROS.md")
        .split("```json")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let folder = std::env::temp_dir().join(format!("prisme-doc-{}", std::process::id()));
    let name = "evening.prisme-macros.json";
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(name), source).unwrap();
    let result = files::import(&folder, name, &Default::default());
    std::fs::remove_file(folder.join(name)).unwrap();
    std::fs::remove_dir(folder).unwrap();
    let mut layers = result.unwrap();
    let rule = &mut layers[0].rules[0];
    let mut player = Playback::default();
    let t = Instant::now();
    let at = |ms| t + Duration::from_millis(ms);
    assert!(!player.start(true, 0, rule, t));
    rule.enabled = true;
    assert!(!player.start(false, 0, rule, t));
    assert!(player.start(true, 0, rule, t));
    assert_eq!(player.take(t, false, 60), Some(Action::Scene(1)));
    assert_eq!(player.take(at(1499), false, 30), None);
    assert_eq!(player.take(at(1500), false, 30), Some(Action::Level(35)));
    assert_eq!(player.take(at(1500), false, 35), None);
    assert_eq!(player.take(at(3000), true, 35), None);
    assert!(!player.running());
}
