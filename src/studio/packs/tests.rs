use super::*;
#[test]
fn packs_cli_routes_the_two_embedded_sources() {
    for (name, layers) in [("Fjord", 2), ("Lanterns", 3)] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("examples/packs/{name}.prisme-pack.json"));
        let summary = crate::cli(&["--check-pack".into(), path.display().to_string()]).unwrap();
        assert_eq!(
            summary,
            json!({"format":"prisme.pack.v1","effects":2,"layers":layers})
        );
    }
}

#[test]
fn packs_documented_recipe_can_be_previewed() {
    let text = include_str!("../../../docs/PACKS.md");
    let recipe = text
        .split("```json")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let pack = Pack::decode(recipe.as_bytes()).unwrap();
    let look = pack.effects[0].apply(&Look::default()).unwrap();
    assert_eq!(look.layers[0].links[0].source, Signal::Triangle);
    assert_eq!(look.scene, Scene::Art(Art::Mist));
}
#[test]
fn packs_cli_reports_only_counts_and_accepts_two_generated_effects() {
    let path = std::env::temp_dir().join(format!(
        "test-{}-valid.prisme-pack.json",
        std::process::id()
    ));
    let source = r#"{"format":"prisme.pack.v1","name":"Private theme","effects":[
            {"name":"Drift","scene":{"Art":"Plasma"},"colors":[[0,11,90],[227,250,251]],"speed":50},
            {"name":"Tide","scene":"Ocean","colors":[[5,12,18],[67,142,182]],"speed":80}
        ]}"#;
    std::fs::write(&path, source).unwrap();
    let result = check(&path);
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        result.unwrap(),
        serde_json::json!({"format":"prisme.pack.v1","effects":2,"layers":0})
    );
}

#[test]
fn packs_extract_creates_a_fresh_single_entry_and_preserves_existing_files() {
    let root = std::env::temp_dir().join(format!("prisme-pack-extract-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let from = root.join("from.prisme-pack.json");
    let to = root.join("to.prisme-pack.json");
    let source = r#"{"format":"prisme.pack.v1","name":"Private theme","effects":[
        {"name":"Drift","scene":{"Art":"Plasma"},"colors":[[0,11,90],[227,250,251]],"speed":50},
        {"name":"Tide","scene":"Ocean","colors":[[5,12,18],[67,142,182]],"speed":80}
    ]}"#;
    std::fs::write(&from, source).unwrap();
    let bad = ["0", "3", "-1", "+1", "all", ""].map(|n| extract(&from, n, &to));
    let first = extract(&from, "2", &to);
    let second = extract(&from, "1", &to);
    let data = std::fs::read(&to).ok();
    let original = std::fs::read_to_string(&from).unwrap();
    if data.is_some() {
        std::fs::remove_file(&to).unwrap();
    }
    std::fs::remove_file(&from).unwrap();
    std::fs::remove_dir(root).unwrap();
    assert!(bad.iter().all(Result::is_err));
    assert!(first.is_ok());
    assert!(second.is_err());
    assert_eq!(original, source);
    let result: serde_json::Value = serde_json::from_slice(&data.unwrap()).unwrap();
    assert_eq!(result["effects"].as_array().unwrap().len(), 1);
    assert_eq!(result["effects"][0]["name"], "Tide");
    assert!(!result.to_string().contains("Drift"));
}

fn example() -> Value {
    json!({"format":"prisme.pack.v1","name":"Mirage","effects":[
        {"name":"Night sky","scene":"Aurora","colors":[[20,20,190],[120,140,255]],"speed":60}
    ]})
}
fn decode(v: &Value) -> Result<Pack, String> {
    Pack::decode(&serde_json::to_vec(v).unwrap())
}

#[test]
fn packs_refuse_untrusted_content_at_any_depth_and_support_only_generated_sources() {
    for scene in [
        "Audio", "Camera", "Game", "Screen", "Heat", "Unknown", "Timeline",
    ] {
        let mut source = example();
        source["effects"][0]["scene"] = json!(scene);
        assert!(decode(&source).is_err(), "{scene}");
    }
    for (field, value) in [
        ("speed", json!(101)),
        ("level", json!(100)),
        ("script", json!("x")),
        ("authorization", json!(true)),
        ("devices", json!([])),
        ("display", json!(1)),
        ("layout", json!({})),
        ("actions", json!([])),
        ("enabled", json!(true)),
        ("layers", json!([{"script":true}])),
        ("timeline", json!({"looping":true,"cues":[]})),
        ("colors", json!([[256, 0, 0], [0, 0, 0]])),
        ("name", json!("x\u{202e}y")),
        ("name", json!("\nraw")),
        ("name", json!("")),
        ("name", json!("x".repeat(33))),
    ] {
        let mut source = example();
        source["effects"][0][field] = value;
        assert!(decode(&source).is_err(), "{field}");
    }
    for field in ["path", "sdk", "url", "permissions", "plugin"] {
        let mut source = example();
        source[field] = json!("unrecognized");
        assert!(decode(&source).is_err(), "{field}");
    }
    let mut source = example();
    source["effects"] = json!([["Trip", "Sweep", [[4, 5, 6], [7, 8, 9]], 20]]);
    assert!(
        decode(&source).is_err(),
        "positional arrays must not substitute for named objects"
    );
    for scene in [json!({"Sweep":null}), json!({"Art":{"Mist":null}})] {
        let mut source = example();
        source["effects"][0]["scene"] = scene;
        assert!(decode(&source).is_err(), "unit names must be strings");
    }
}

#[test]
fn packs_every_generated_scene_can_be_exported_with_its_name() {
    for scene in crate::studio::SCENES {
        if matches!(
            scene,
            Scene::Audio
                | Scene::Camera
                | Scene::Screen
                | Scene::Heat
                | Scene::Game
                | Scene::Timeline
        ) {
            continue;
        }
        let look = Look {
            scene,
            ..Look::default()
        };
        let name = crate::i18n::english(scene.name());
        let pack = Pack::current(name, &look).unwrap_or_else(|e| panic!("{name}: {e}"));
        let decoded = Pack::decode(&serde_json::to_vec(&pack).unwrap()).unwrap();
        assert_eq!(decoded.effects[0].apply(&Look::default()).unwrap(), look);
    }
}

#[test]
fn packs_validate_all_names_sizes_versions_and_nested_sources() {
    let mut source = example();
    let effect = source["effects"][0].clone();
    for n in [0, 1, 24, 25] {
        source["effects"] = Value::Array(
            (0..n)
                .map(|i| {
                    let mut e = effect.clone();
                    e["name"] = json!(format!("Sky {i}"));
                    e
                })
                .collect(),
        );
        assert_eq!(decode(&source).is_ok(), (1..=24).contains(&n));
    }
    source["effects"] = json!([effect, effect]);
    source["effects"][1]["name"] = json!("NIGHT SKY");
    assert!(decode(&source).is_err());
    source = example();
    source["format"] = json!("prisme.pack.v2");
    assert!(decode(&source).is_err());
    let bytes = serde_json::to_vec(&example()).unwrap();
    let mut padded = bytes.clone();
    padded.resize(512 * 1024 + 1, b' ');
    assert!(Pack::decode(&padded).is_err());
    let doubled = String::from_utf8(bytes)
        .unwrap()
        .replace("\"speed\":60", "\"speed\":30,\"speed\":60");
    assert!(Pack::decode(doubled.as_bytes()).is_err());
    for (input, ok) in [
        ("Bass", false),
        ("Peak", false),
        ("Timeline", false),
        ("Cue", false),
        ("Pulse", true),
        ("Brightness", true),
    ] {
        let mut source = example();
        let mut layer = serde_json::to_value(Layer::default()).unwrap();
        layer["links"] = json!([{"source":input,"target":"Opacity"}]);
        source["effects"][0]["layers"] = json!([layer]);
        assert_eq!(decode(&source).is_ok(), ok, "{input}");
    }
}

#[test]
fn packs_round_trip_a_recipe_without_disclosing_or_replacing_local_settings() {
    let mut source = Look {
        scene: Scene::Solid,
        speed: 17,
        vertical: true,
        display: Some(6),
        level: 88,
        overlay: Some(Art::Rain),
        layers: vec![Layer::default()],
        ..Look::default()
    };
    let pack = Pack::current("Night", &source).unwrap();
    let bytes = serde_json::to_value(&pack).unwrap();
    let fields = bytes["effects"][0].as_object().unwrap();
    for name in [
        "display", "level", "sampling", "paint", "places", "grade", "hud", "game", "face", "api",
        "lan", "slots",
    ] {
        assert!(!fields.contains_key(name), "{name}");
    }
    let loaded = decode(&bytes).unwrap();
    let mut base = Look {
        level: 12,
        display: Some(2),
        ..Look::default()
    };
    base.hud.zones[1].enabled = true;
    let mut expected = base.clone();
    expected.scene = source.scene;
    expected.speed = 17;
    expected.vertical = true;
    expected.overlay = source.overlay;
    expected.layers.clone_from(&source.layers);
    assert_eq!(loaded.effects[0].apply(&base).unwrap(), expected);
    assert_ne!(source, expected);
    for scene in [
        Scene::Audio,
        Scene::Camera,
        Scene::Game,
        Scene::Screen,
        Scene::Heat,
        Scene::Timeline,
    ] {
        source.scene = scene;
        assert!(Pack::current("Night", &source).is_err());
    }
}

#[test]
fn legacy_pack_hides_timeline_without_renumbering_portable_effects() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tools/tests/fixtures/legacy-timeline-fixture.test.json"
    ))
    .unwrap();
    let pack = decode(&fixture["pack"]).unwrap();
    assert!(pack.effects[0].apply(&Look::default()).is_err());
    assert!(pack.single(0).is_err());
    let live = pack.single(1).unwrap().effects.remove(0);
    assert_eq!(live.name, "Polar tide");
    assert_eq!(
        pack.report(),
        json!({"format":"prisme.pack.v1","effects":1,"layers":1})
    );
    let visible = pack.visible();
    assert_eq!(visible.effects.len(), 1);
    assert_eq!(
        visible.effects[0].apply(&Look::default()),
        live.apply(&Look::default())
    );
}
