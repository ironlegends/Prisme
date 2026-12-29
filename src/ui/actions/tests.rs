//! Tests des actions et des automatismes.
use super::*;
use crate::rules::Trigger;
#[test]
fn rules_reserve_profiles_used_only_in_later_steps() {
    let mut lib = Library::default();
    let mut automation = Automation::default();
    automation.layers.push(
        serde_json::from_str(
            r#"{"rules":[
           {"trigger":"Clock","value":"17:00","action":"Next","enabled":false,
            "program":{"then":[{"action":{"Saved":0}},{"action":{"Saved":1}}]}}
        ]}"#,
        )
        .unwrap(),
    );
    assert_eq!(new_slot(&mut lib, &automation), 2);
}

#[test]
fn rules_insert_different_sequences_but_refuse_the_same_program_twice() {
    let mut book = Book::default();
    let mut a: Rule = serde_json::from_str(
        r#"{"trigger":"Clock","value":"17:00","action":"Next","enabled":true}"#,
    )
    .unwrap();
    assert_eq!(save_draft(&mut book, None, a.clone()).unwrap(), 0);
    a.program.repeat = 2;
    assert_eq!(save_draft(&mut book, None, a.clone()).unwrap(), 1);
    assert!(save_draft(&mut book, None, a).is_err());
}
#[test]
fn changing_a_rule_preserves_disabled_state_and_rejects_duplicates() {
    let mut b = Book::default();
    let mut rule = Rule {
        name: String::new(),
        trigger: Trigger::Idle,
        value: "15".into(),
        action: Action::Pause,
        enabled: false,
        program: Default::default(),
    };
    b.rules.push(rule.clone());
    rule.enabled = true;
    assert!(save_draft(&mut b, None, rule.clone()).is_err());
    rule.value = "16".into();
    assert_eq!(save_draft(&mut b, None, rule.clone()).unwrap(), 1);
    assert!(save_draft(&mut b, Some(0), rule.clone()).is_err());
    rule.value = "17".into();
    assert_eq!(save_draft(&mut b, Some(0), rule.clone()).unwrap(), 0);
    assert_eq!(b.rules.len(), 2);
    assert!(!b.rules[0].enabled);
    assert_eq!(b.rules[0].value, "17");
    let before = b.clone();
    rule.value = "invalid".into();
    assert!(save_draft(&mut b, Some(1), rule).is_err());
    assert_eq!(b, before)
}
#[test]
fn retired_source_fixtures_keep_legacy_slots_without_scheduling_any_part_of_a_hidden_rule() {
    let fixtures = [
        (
            Scene::Game,
            15,
            include_str!("../../../tools/tests/fixtures/legacy-game-fixture.test.json"),
        ),
        (
            Scene::Camera,
            13,
            include_str!("../../../tools/tests/fixtures/legacy-camera-fixture.test.json"),
        ),
        (
            Scene::Timeline,
            16,
            include_str!("../../../tools/tests/fixtures/legacy-timeline-fixture.test.json"),
        ),
    ];
    for (scene, index, fixture) in fixtures {
        let fixture: serde_json::Value = serde_json::from_str(fixture).unwrap();
        let mut d = Desk::new();
        d.lib = serde_json::from_value(fixture["collections"].clone()).unwrap();
        d.rules.layers = serde_json::from_value(fixture["macros"].clone()).unwrap();
        d.rules.active = true;

        assert_eq!(scene.index(), index);
        assert_eq!(d.lib.startup.as_deref().unwrap().scene, scene);
        assert!(d.lib.profile(0).unwrap().look.valid());
        assert_eq!(d.lib.profiles().map(|(i, _)| i).collect::<Vec<_>>(), [1]);
        assert_eq!(d.ready().collect::<Vec<_>>(), [1]);
        assert_eq!(d.rules.visible_selected(&d.lib).unwrap().0, 1);
        assert!(
            d.rules
                .book()
                .rules
                .iter()
                .all(|r| r.valid() && r.profiles_available(&d.lib))
        );
        assert!(schedule(&mut d, 0).is_err());
        assert!(schedule(&mut d, 2).is_err());
        assert!(!d.rules.playback.running());
        assert!(schedule(&mut d, 1).is_ok());
        assert!(d.rules.playback.running());

        let mut view = View::default();
        view.scene = scene;
        view.paused = true;
        assert!(view.blocks(&Command::Preview));
    }
}

#[test]
fn saving_a_new_profile_cannot_reactivate_orphaned_macros() {
    let mut lib = Library::default();
    let mut a = Automation::default();
    a.layers.push(Book {
        name: String::new(),
        rules: vec![Rule {
            name: String::new(),
            trigger: Trigger::Idle,
            value: "30".into(),
            action: Action::Saved(0),
            enabled: true,
            program: Default::default(),
        }],
    });
    assert_eq!(new_slot(&mut lib, &a), 1);
    lib.set(1, "Bureau", Look::default()).unwrap();
    lib.set(2, "Salon", Look::default()).unwrap();
    assert_eq!(new_slot(&mut lib, &a), 3);
    assert_eq!(lib.slots.len(), 6);
}
#[test]
fn rules_and_playlists_exclude_sensitive_inputs() {
    let mut lib = Library::default();
    for (i, scene) in [Scene::Camera, Scene::Audio, Scene::Gradient]
        .into_iter()
        .enumerate()
    {
        let mut l = Look::default();
        l.scene = scene;
        lib.set(i, "Test", l).unwrap();
    }
    let a = Automation::default();
    let choices = a.actions(&lib);
    for blocked in [
        Action::Scene(12),
        Action::Scene(13),
        Action::Saved(0),
        Action::Saved(1),
    ] {
        assert!(!choices.contains(&blocked));
    }
    assert!(choices.contains(&Action::Saved(2)));
}
