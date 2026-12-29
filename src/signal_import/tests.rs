use super::*;
use crate::{profile::Zone, studio::Scene};
use archive::{Effect, Kind};
use serde_json::json;
use std::collections::BTreeMap;

fn sample() -> Snapshot {
    let zone = Zone {
        x: -8.,
        y: 12.,
        sx: 1.,
        sy: 2.,
        degrees: 90.,
        enabled: true,
        count: 40,
    };
    Snapshot {
        version: 1,
        profile: Profile {
            fps: 72,
            display: 2,
            brightness: 42,
            smoothing: 30,
            blur: 8,
            zones: BTreeMap::from([("argb1".into(), zone)]),
            warnings: vec![],
        },
        archive: {
            let mut archive = Archive::default();
            archive.effects = vec![Effect {
                selected: true,
                kind: Kind::Solid,
                color: Some([4, 15, 23]),
                ..Default::default()
            }];
            archive
        },
    }
}

fn sample_json() -> serde_json::Value {
    serde_json::to_value(sample()).unwrap()
}

fn keyboard_json() -> serde_json::Value {
    let mut raw = sample_json();
    raw["profile"]["zones"]["keyboard"] = raw["profile"]["zones"]["argb1"].clone();
    raw["profile"]["zones"]["keyboard"]["count"] = 0.into();
    raw
}

fn permissions_json() -> serde_json::Value {
    let mut raw = sample_json();
    raw["archive"]["settings"] = json!({
        "video":{"display":2,"framerate":72},
        "layouts":{"brightness":42},
        "Macroblocks":{"KeyboardHookAllowed":true},
        "UI":{"Locale":"de_DE"}
    });
    raw
}

fn decode(raw: &impl Serialize) -> Result<Snapshot, String> {
    Snapshot::decode(&serde_json::to_vec(raw).unwrap())
}

fn snapshot_from(raw: &impl Serialize) -> Snapshot {
    decode(raw).unwrap()
}

#[test]
fn incompatible_effect_controls_remain_reference_only_instead_of_claiming_a_conversion() {
    let mut raw = sample_json();
    raw["archive"]["effects"][0]["settings"] = json!({
        "speed":12,"horizontal":true,"intensity":110,"color1":[101,14,15],"audio_reactive":true
    });
    let rows = snapshot_from(&raw).compare(None);
    for name in [
        "speed",
        "horizontal",
        "Intensité",
        "color1",
        "audio_reactive",
    ] {
        assert!(
            rows.iter()
                .any(|r| r.name == name && r.fidelity == Fidelity::Reference),
            "{name}"
        );
    }
    raw["archive"]["effects"][0]["kind"] = "Screen".into();
    raw["archive"]["effects"][0]["settings"] = json!({
        "gamma":0, "hue":450, "blur_amount":21, "motion_smoothing":-1, "audio_reactive":true,
    });
    let snap = snapshot_from(&raw);
    assert!(snap.look().grade.neutral());
    let rows = snap.compare(None);
    for name in ["Gamma", "Teinte", "Flou", "Lissage", "audio_reactive"] {
        assert!(
            rows.iter()
                .any(|r| r.name == name && r.fidelity == Fidelity::Reference),
            "{name}"
        );
    }
}

#[test]
fn public_report_counts_each_fidelity_without_leaking_the_local_comparison() {
    let raw = permissions_json();
    let report = serde_json::to_value(snapshot_from(&raw).report()).unwrap();
    let counts = &report["coverage"]["fidelity"];
    for key in ["exact", "approximate", "reference", "missing"] {
        assert!(counts[key].as_u64().is_some_and(|n| n > 0), "{key}");
    }
    for secret in ["KeyboardHookAllowed", "de_DE", "argb1", "#040F17", "-8.0"] {
        assert!(!report.to_string().contains(secret));
    }
}

#[test]
fn comparison_shows_actual_values_limits_defaults_and_reference_only_permissions() {
    let mut raw = permissions_json();
    raw["archive"]["settings"]["layouts"]["gridSize"] = 200.into();
    let snap = snapshot_from(&raw);
    let mut profile = snap.profile.clone();
    profile.display = 0;
    profile.fps = 33;
    let look = Look::default();
    let rows = snap.compare(Some(&Before {
        look: &look,
        profile: Some(&profile),
        live: None,
        interval: 50,
        grid: Some(20),
        expanded: true,
        hidden: 0,
        favorites: &[],
        after_favorites: &snap.imported_favorites(),
    }));
    let row = |name: &str| rows.iter().find(|r| r.name == name).unwrap();
    use Fidelity::{Approximate, Exact, Missing, Reference};
    for (name, was, src, now, status) in [
        ("Moniteur", Some("0"), Some("2"), Some("2"), Exact),
        ("Cadence", Some("33"), Some("72"), Some("60"), Approximate),
        ("Lissage", Some("30"), None, Some("30"), Missing),
        ("KeyboardHookAllowed", None, Some("Oui"), None, Reference),
        (
            "Grille de placement",
            Some("20"),
            Some("200"),
            None,
            Reference,
        ),
        (
            "Couleur A",
            Some("#34D6F0"),
            Some("#040F17"),
            Some("#040F17"),
            Exact,
        ),
    ] {
        let r = row(name);
        assert_eq!(
            (
                r.before.as_deref(),
                r.source.as_deref(),
                r.after.as_deref(),
                r.fidelity
            ),
            (was, src, now, status),
            "{name}"
        );
    }
    assert!(row("Moniteur").changed());
    assert!(!row("Lissage").changed());
    assert!(!row("KeyboardHookAllowed").changed());
}

#[test]
fn preview_and_loaded_profile_agree_when_the_live_controller_disables_a_saved_zone() {
    let snap = sample();
    let mut live = snap.profile.clone();
    live.zones.get_mut("argb1").unwrap().enabled = false;
    let look = Look::default();
    let rows = snap.compare(Some(&Before {
        look: &look,
        profile: Some(&snap.profile),
        live: Some(&live),
        interval: 30,
        grid: None,
        expanded: true,
        hidden: 0,
        favorites: &[],
        after_favorites: &snap.imported_favorites(),
    }));
    let row = rows.iter().find(|r| r.name == "Activé").unwrap();
    assert_eq!(row.after.as_deref(), Some("Non"));
    assert!(row.changed());
    assert!(!snap.checked_profile(&live).zones["argb1"].enabled);
}

#[test]
#[ignore = "read the local registry without writes or output"]
fn installed_import_coverage() -> Result<(), String> {
    let snap = read_current()?;
    let report = snap.report();
    assert!(snap.look().valid() && !snap.look().scene.needs_consent());
    eprintln!("{}", report.summary());
    eprintln!("{}", serde_json::to_string(&report.coverage).unwrap());
    Ok(())
}

#[test]
fn visible_canvas_preferences_follow_unique_links_and_never_disable_a_zone() {
    let mut raw = keyboard_json();
    let archive = &mut raw["archive"];
    archive["endpoints"] = json!([{}, {}]);
    archive["links"] = json!({"keyboard":{"endpoint":0}});
    archive["layout_views"] = json!([{"endpoint":0, "hidden":true}, {"endpoint":1, "hidden":true}]);
    let snap = snapshot_from(&raw);
    assert!(snap.profile.zones["keyboard"].enabled);
    let report = serde_json::to_value(snap.report()).unwrap();
    assert_eq!(report["coverage"]["hidden_zones"], 1);
    raw["archive"]["layout_views"][1]["endpoint"] = 0.into();
    raw["archive"]["layout_views"][1]["hidden"] = false.into();
    let report = serde_json::to_value(snapshot_from(&raw).report()).unwrap();
    assert_eq!(report["coverage"]["hidden_zones"], 0);
}

#[test]
fn decimal_preferences_keep_endpoint_priority_and_do_not_activate_audio() {
    let mut raw = keyboard_json();
    let archive = &mut raw["archive"];
    archive["devices"] =
        json!([{"settings":{"brightness":70,"hue":-30, "saturation":120.5}, "channels":{}}]);
    archive["endpoints"] = json!([{"brightness":0.2, "hue":270}]);
    archive["links"] = json!({"keyboard":{"endpoint":0,"device":0}});
    let effect = &mut archive["effects"][0];
    effect["kind"] = "Breathe".into();
    effect["settings"] = json!({"intensity":61.5, "speed":20.25, "audio_reactive":true});
    let look = snapshot_from(&raw).look();
    assert_eq!(look.scene, Scene::Breathe);
    assert_eq!((look.speed, look.level), (20, 62));
    let tint = look.calibration["keyboard"];
    assert_eq!((tint.brightness, tint.hue, tint.saturation), (0, -90, 121));
    assert!(look.valid() && !look.scene.needs_consent());
    raw["archive"]["endpoints"][0]["brightness"] = 101.into();
    raw["archive"]["effects"][0]["kind"] = "Screen".into();
    raw["archive"]["effects"][0]["settings"] = json!({"gamma":1.35, "intensity":-1, "hue":1.0e9});
    let look = snapshot_from(&raw).look();
    assert_eq!(look.calibration["keyboard"].brightness, 70);
    assert_eq!(
        (look.grade.gamma, look.level, look.grade.tint.hue),
        (135, 100, 0)
    );
    assert!(look.valid());
    let rows = snapshot_from(&raw).compare(None);
    assert!(
        rows.iter()
            .any(|r| r.fidelity == Fidelity::Reference && r.source.as_deref() == Some("101"))
    );
    assert!(rows.iter().any(|r| r.name == "Luminosité"
        && r.source.as_deref() == Some("70")
        && r.after.as_deref() == Some("70")));
}

#[test]
fn unmatched_layout_views_and_range_rejections_remain_accounted_for() {
    let mut raw = sample_json();
    raw["archive"]["layout_views"] = json!([{"hidden":true,"expanded":false}]);
    raw["archive"]["foreign"] = json!({"effects":7,"endpoints":0,"devices":0});
    let rows = snapshot_from(&raw).compare(None);
    assert!(rows.iter().any(|r| r.fidelity == Fidelity::Reference
        && r.name == "hidden"
        && r.source.as_deref() == Some("Oui")));
    assert!(rows.iter().any(|r| r.fidelity == Fidelity::Missing
        && r.scope == "Champs non importés"
        && r.source.as_deref() == Some("7")));
}

#[test]
fn v05_snapshot_stays_readable_without_invented_links_or_a_foreign_field_count() {
    let mut old = sample_json();
    let archive = old["archive"].as_object_mut().unwrap();
    archive.remove("links");
    archive.remove("foreign");
    archive["effects"].as_array_mut().unwrap().push(json!({
        "kind":"Other","selected":false,"previous":true,"favorite":null,
        "color":null,"corrections":[null,null,null,null],"settings":{"color1":[1,2,3],"color2":[8,9,10]}
    }));
    let restored = snapshot_from(&old);
    let report = restored.report();
    assert_eq!(restored.look(), sample().look());
    assert_eq!(report.coverage.linked_zones, 0);
    assert!(report.coverage.foreign_fields.is_none());
    assert_eq!(report.coverage.compatible_effects, 1);
    assert_eq!(report.coverage.incompatible_effects, 1);
}

#[test]
fn choosing_an_effect_keeps_its_own_settings_and_rejects_incompatible_variants() {
    let mut snap = sample();
    for (kind, color) in [
        (Kind::Solid, Some([99, 55, 11])),
        (Kind::Other, Some([4; 3])),
        (Kind::SideToSide, None),
        (Kind::Screen, None),
    ] {
        snap.archive.effects.push(Effect {
            kind,
            color,
            ..Default::default()
        });
    }
    assert_eq!(
        snap.variants(),
        [
            (0, Scene::Solid, true),
            (1, Scene::Solid, false),
            (4, Scene::Screen, false)
        ]
    );
    snap.select(1).unwrap();
    for bad in [2, 3, usize::MAX] {
        assert!(snap.select(bad).is_err());
        assert_eq!(snap.look().first, [99, 55, 11]);
    }
    let saved = snapshot_from(&snap);
    assert_eq!(saved.look().first, [99, 55, 11]);
    assert_eq!(saved.profile, sample().profile);
    snap.select(4).unwrap();
    assert_eq!(snap.look().scene, Scene::Screen);
}

#[test]
fn multiple_copies_are_independent_private_and_never_replaced_by_a_reimport() {
    let temp = std::env::temp_dir().join(format!("prisme-layout-copy-test-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let result = std::panic::catch_unwind(|| -> Result<(), String> {
        let mut source = sample();
        source.write(&temp)?;
        let witness = temp.join("profile.json");
        fs::write(&witness, b"private original").unwrap();
        let mut shelf = copies::Shelf::read(&temp)?;
        assert!(shelf.names().is_empty());
        assert!(shelf.save(&temp, "  ", &source).is_err());
        assert!(shelf.save(&temp, "..\\profile.json", &source).is_err());
        assert!(shelf.save(&temp, "too\nlong", &source).is_err());
        let first = shelf.save(&temp, "Jour", &source)?;
        source.profile.zones.get_mut("argb1").unwrap().x = 11.;
        source.write(&temp)?;
        assert!(shelf.save(&temp, " jour ", &source).is_err());
        let second = shelf.save(&temp, "Soir", &source)?;
        assert_ne!(first, second);
        assert_eq!(shelf.snapshot(first)?.profile.zones["argb1"].x, -8.);
        assert_eq!(shelf.snapshot(second)?.profile.zones["argb1"].x, 11.);
        assert_eq!(read(&temp)?.unwrap().profile.zones["argb1"].x, 11.);
        let exported = shelf.export(&temp, first)?;
        let saved = fs::read(temp.join(&exported)).unwrap();
        assert!(!String::from_utf8_lossy(&saved).contains("Jour"));
        assert_eq!(
            copies::import(&temp.join(&exported))?.look().first,
            [4, 15, 23]
        );
        let another = shelf.export(&temp, second)?;
        assert_ne!(another, exported);
        assert_eq!(fs::read(temp.join(exported)).unwrap(), saved);
        assert!(copies::import(&witness).is_err());
        let ordinary = temp.join("other.prisme.json");
        fs::write(&ordinary, &saved).unwrap();
        assert!(copies::import(&ordinary).is_err());
        let hostile = temp.join("import.signalrgb.json");
        let mut injected = serde_json::to_value(&source).unwrap();
        injected["archive"]["settings"]["UI"] = json!({"Locale":"private text"});
        fs::write(&hostile, serde_json::to_vec(&injected).unwrap()).unwrap();
        assert!(copies::import(&hostile).is_err());
        remove(&temp)?;
        let mut reopened = copies::Shelf::read(&temp)?;
        assert_eq!(reopened.names(), ["Jour", "Soir"]);
        let mut stale = copies::Shelf::read(&temp)?;
        reopened.delete(&temp, first)?;
        assert_eq!(reopened.names(), ["Soir"]);
        reopened.save(&temp, "Nouvelle", &source)?;
        assert!(stale.current(&temp, first).is_err());
        assert!(reopened.current(&temp, 1).is_ok());
        assert!(stale.delete(&temp, first).is_err());
        assert_eq!(copies::Shelf::read(&temp)?.names(), ["Nouvelle", "Soir"]);
        let broken = temp.join("signalrgb-copy-03.json");
        fs::write(&broken, b"unreadable").unwrap();
        let mut reopened = copies::Shelf::read(&temp)?;
        assert!(reopened.has_invalid());
        for n in 4..=16 {
            reopened.save(&temp, &format!("Layout {n}"), &source)?;
        }
        assert!(reopened.full());
        assert!(reopened.save(&temp, "Overflow", &source).is_err());
        assert_eq!(fs::read(&broken).unwrap(), b"unreadable");
        assert!(read(&temp)?.is_none());
        assert_eq!(fs::read(witness).unwrap(), b"private original");
        Ok(())
    });
    for entry in fs::read_dir(&temp).unwrap() {
        fs::remove_file(entry.unwrap().path()).unwrap();
    }
    fs::remove_dir(temp).unwrap();
    result.unwrap().unwrap();
}

#[test]
fn side_to_side_maps_two_colors_speed_and_axis_without_starting_an_input() {
    let mut raw = sample_json();
    let effect = &mut raw["archive"]["effects"][0];
    effect["kind"] = "SideToSide".into();
    effect["favorite"] = true.into();
    effect["settings"] = json!({
        "color1": [2, 3, 5], "color2": [7, 11, 13],
        "speed": 87, "vertical": true, "audio_reactive": true
    });
    let data = snapshot_from(&raw);
    let look = data.look();
    assert!(look.valid() && !look.scene.needs_consent());
    assert_eq!(look.scene, Scene::Sweep);
    assert_eq!((look.first, look.second), ([2, 3, 5], [7, 11, 13]));
    assert_eq!((look.speed, look.vertical), (87, true));
    assert_eq!(data.report().presentation.favorites, [Scene::Sweep]);
    assert!(
        data.report()
            .mapped
            .iter()
            .any(|row| row.contains("Side To Side") && row.contains(Scene::Sweep.name()))
    );
}

#[test]
fn checked_device_and_endpoint_settings_merge_only_on_linked_zones() {
    let mut raw = keyboard_json();
    raw["archive"]["devices"] = json!([
        {"settings":{"brightness":45, "saturation":130, "conflictBypass":true, "endpoint":0}, "channels":{}}
    ]);
    raw["archive"]["endpoints"] = json!([{"brightness":72, "hue":-30, "mirror":true}]);
    raw["archive"]["links"] = json!({"keyboard":{"device":0, "endpoint":0}});
    let snap = snapshot_from(&raw);
    let look = snap.look();
    assert!(look.valid() && !look.scene.needs_consent());
    assert_eq!(look.calibration.len(), 1);
    let tint = look.calibration["keyboard"];
    assert_eq!((tint.brightness, tint.hue, tint.saturation), (72, -30, 130));
    assert!(look.mirrored.contains("keyboard"));
    assert!(!look.mirrored.contains("argb1"));
    let report = serde_json::to_value(snap.report()).unwrap();
    assert_eq!(report["coverage"]["calibrated_zones"], 1);
    assert_eq!(report["coverage"]["mirrored_zones"], 1);
    assert_eq!(report["coverage"]["linked_zones"], 1);
    assert!(!report.to_string().contains("keyboard"));
    raw["archive"]["links"]["keyboard"]["endpoint"] = 1.into();
    assert!(decode(&raw).is_err());
}

#[test]
fn only_safe_wiring_is_linked_and_foreign_fields_are_counted_without_disclosing_values() {
    let mut raw = sample_json();
    raw["archive"]["endpoints"] = json!([{}]);
    raw["archive"]["devices"] = json!([{
        "settings":{"enabled":true},
        "channels":{"1":[{"endpoint":0,"wiring":{
            "Width":40,"Height":1,"LedCount":40,
            "LedCoordinates":(0..40).map(|n|[n,0]).collect::<Vec<_>>(),
            "LedMapping":(0..40).rev().collect::<Vec<_>>()
        }}]}
    }]);
    raw["archive"]["links"] = json!({"argb1":{"device":0,"endpoint":0,"channel":1}});
    raw["archive"]["foreign"] = json!({"devices":2,"effects":7,"endpoints":3});
    let snap = snapshot_from(&raw);
    let counts = &serde_json::to_value(snap.report()).unwrap()["coverage"];
    assert_eq!(counts["channels"], 1);
    assert_eq!(counts["linked_channels"], 1);
    assert_eq!(counts["reversed_channels"], 1);
    assert_eq!(counts["foreign_fields"], 12);
    let mut duplicated = raw.clone();
    duplicated["profile"]["zones"]["board1"] = raw["profile"]["zones"]["argb1"].clone();
    duplicated["archive"]["links"]["board1"] = raw["archive"]["links"]["argb1"].clone();
    assert!(decode(&duplicated).is_err());
    for (pointer, value) in [
        ("/archive/links/argb1/channel", json!(2)),
        (
            "/archive/devices/0/channels/1/0/wiring/LedMapping/0",
            json!(38),
        ),
        ("/archive/devices/0/settings/enabled", json!(false)),
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(decode(&bad).is_err());
    }
}

#[test]
fn files_cannot_smuggle_private_text_through_the_archive_field_maps() {
    let mut raw = sample_json();
    for (name, value) in [
        ("custom account", json!(24)),
        ("picture_mode", json!("private value")),
        ("color2", json!("C:\\private\\script.js")),
        ("speed", json!(false)),
    ] {
        raw["archive"]["effects"][0]["settings"] = json!({name:value});
        assert!(decode(&raw).is_err(), "{name}");
    }
    for (key, input) in [
        ("settings", json!({"Unknown":{}})),
        ("settings", json!({"UI":{"Locale":"private"}})),
        ("skipped", json!({"private":1})),
        ("endpoints", json!([{"id":"private"}])),
        ("layout_views", json!([{"endpoint":0}])),
        ("device_views", json!([{"device":0}])),
        (
            "devices",
            json!([{"settings":{"endpoint":0},"channels":{}}]),
        ),
    ] {
        let mut raw = sample_json();
        raw["archive"][key] = input;
        assert!(decode(&raw).is_err(), "{key}");
    }
}

#[test]
fn converts_solid_without_dimming_twice_or_enabling_capture_sources() {
    let mut imported = sample();
    let look = imported.look();
    assert!(look.valid());
    assert_eq!(look.scene, Scene::Solid);
    assert_eq!(look.first, [4, 15, 23]);
    assert_eq!(look.level, 100);
    assert_eq!((look.display, look.fps), (Some(2), Some(60)));
    assert_eq!((look.smoothing, look.blur), (Some(30), Some(8)));
    imported.archive.effects[0].kind = Kind::Other;
    assert_eq!(imported.look().scene, Scene::Screen);
    assert!(!imported.report().warnings.is_empty());
}

#[test]
fn screen_color_corrections_include_adaptive_boost() {
    let mut data = sample();
    data.archive.effects[0] = Effect {
        selected: true,
        kind: Kind::Screen,
        corrections: [Some(10), Some(-20), Some(42), Some(50)],
        ..Default::default()
    };
    let look = data.look();
    assert_eq!(look.scene, Scene::Screen);
    assert_eq!(look.grade.exposure, 110);
    assert_eq!(look.grade.tint.saturation, 80);
    assert_eq!(look.grade.contrast, 142);
    assert_eq!(serde_json::to_value(look.grade).unwrap()["boost"], 50);
    assert!(look.valid());
    assert!(
        data.report()
            .mapped
            .iter()
            .any(|s| s == "Amplification des couleurs")
    );
    let settings = &mut data.archive.effects[0].settings;
    settings.insert("mirror".into(), archive::Value::Flag(true));
    settings.insert("flip".into(), archive::Value::Flag(true));
    settings.insert("hue".into(), archive::Value::Number(-42.));
    settings.insert("gamma".into(), archive::Value::Number(120.));
    let g = data.look().grade;
    assert!(g.mirror && g.flip && g.valid());
    assert_eq!((g.tint.hue, g.gamma), (-42, 120));
    data.archive.effects[0].corrections[3] = Some(i16::MIN);
    assert_eq!(
        serde_json::to_value(data.look().grade).unwrap()["boost"],
        -100
    );
    assert!(data.look().valid());
}

#[test]
fn public_report_contains_no_raw_values_or_registry_text() {
    let mut data = sample();
    data.profile.warnings.push("private marker".into());
    let report = data.report();
    assert_eq!(report.zones, 1);
    assert!(!report.mapped.is_empty());
    assert!(!report.missing.is_empty());
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("private marker")
    );
}

#[test]
fn a_saved_layout_cannot_restore_a_disabled_removed_or_incompatible_channel() {
    let mut live = sample().profile;
    for (key, count, enabled) in [
        ("argb1", 40, false),
        ("argb2", 40, true),
        ("argb1", 10, true),
    ] {
        let mut zone = sample().profile.zones.remove("argb1").unwrap();
        zone.count = count;
        zone.enabled = enabled;
        live.zones = BTreeMap::from([(key.into(), zone)]);
        let p = sample().checked_profile(&live);
        assert!(p.zones.values().all(|z| !z.enabled));
    }
    let mut saved = sample();
    saved.profile.zones.get_mut("argb1").unwrap().enabled = false;
    assert!(!saved.checked_profile(&sample().profile).zones["argb1"].enabled);
}

#[test]
#[ignore = "read the live registry into an isolated private temporary copy without output"]
fn current_roundtrip_in_temporary_directory() -> Result<(), String> {
    let temp = std::env::temp_dir().join(format!("prisme-signal-live-{}", std::process::id()));
    fs::create_dir(&temp).map_err(|_| "Temporary directory unavailable")?;
    let result = std::panic::catch_unwind(|| -> Result<(), String> {
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let current = read_current()?;
            eprintln!("Two reads and validation in {:?}", start.elapsed());
            current.write(&temp)?;
            let saved = read(&temp)?.ok_or(INVALID)?;
            assert!(saved.look().valid());
            assert!(saved.profile == current.profile);
            assert!(!saved.archive.effects.is_empty());
            assert!(serde_json::to_vec(&saved).unwrap() == serde_json::to_vec(&current).unwrap());
            eprintln!("{}", saved.report().summary());
            eprintln!(
                "{}",
                serde_json::to_string(&saved.report().coverage).unwrap()
            );
            for warning in saved.report().warnings {
                eprintln!("{warning}");
            }
        }
        Ok(())
    });
    remove(&temp)?;
    fs::remove_dir(&temp).map_err(|_| "Could not clean up the isolated directory")?;
    result.unwrap()
}

#[test]
fn saved_copy_rejects_unknown_zone_bad_geometry_and_out_of_range_controls() {
    let original = sample_json();
    for (path, value) in [
        ("/version", 2),
        ("/profile/zones/argb1/count", 39),
        ("/profile/zones/argb1/sx", 0),
        ("/profile/zones/argb1/degrees", 10001),
        ("/profile/display", 16),
        ("/profile/fps", 0),
        ("/profile/brightness", 101),
        ("/profile/smoothing", 101),
        ("/profile/blur", 21),
    ] {
        let mut bad = original.clone();
        *bad.pointer_mut(path).unwrap() = value.into();
        assert!(decode(&bad).is_err(), "{path}");
    }
    let mut bad = original;
    bad["profile"]["zones"]["alien"] = bad["profile"]["zones"]["argb1"].clone();
    assert!(decode(&bad).is_err());
    let mut too_large = serde_json::to_vec(&sample()).unwrap();
    too_large.resize(LIMIT + 1, b' ');
    assert!(Snapshot::decode(&too_large).is_err());
}

#[test]
fn reimport_is_repeatable_failed_write_keeps_last_copy_and_forget_is_scoped() {
    let temp = std::env::temp_dir().join(format!("prisme-signal-test-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let witness = temp.join("other.json");
    fs::write(&witness, b"other").unwrap();
    let result = std::panic::catch_unwind(|| -> Result<(), String> {
        assert!(read(&temp)?.is_none());
        let mut data = sample();
        data.write(&temp)?;
        let previous = fs::read(temp.join(FILE)).unwrap();
        data.write(&temp)?;
        assert_eq!(fs::read(temp.join(FILE)).unwrap(), previous);
        data.profile.zones.get_mut("argb1").unwrap().x = 9.;
        data.write(&temp)?;
        assert_eq!(read(&temp)?.unwrap().profile.zones["argb1"].x, 9.);
        data.profile.display = 19;
        assert!(data.write(&temp).is_err());
        assert_eq!(read(&temp)?.unwrap().profile.display, 2);
        remove(&temp)?;
        remove(&temp)?;
        assert!(read(&temp)?.is_none());
        assert_eq!(fs::read(&witness).unwrap(), b"other");
        Ok(())
    });
    let _ = fs::remove_file(temp.join(FILE));
    fs::remove_file(witness).unwrap();
    fs::remove_dir(temp).unwrap();
    result.unwrap().unwrap();
}

#[test]
fn selected_screen_alias_controls_its_own_smoothing_and_blur() {
    let mut data = sample();
    let picked = Effect {
        selected: true,
        kind: Kind::Screen,
        settings: BTreeMap::from([
            ("motion_smoothing".into(), archive::Value::Number(27.)),
            ("blur_amount".into(), archive::Value::Number(7.)),
        ]),
        ..Default::default()
    };
    data.archive.effects = vec![
        Effect {
            kind: Kind::Screen,
            ..Default::default()
        },
        picked,
    ];
    assert_eq!(
        (data.look().smoothing, data.look().blur),
        (Some(27), Some(7))
    );
    assert!(data.report().mapped.iter().any(|s| s == "Lissage"));
    data.archive.effects[1]
        .settings
        .insert("blur_amount".into(), archive::Value::Number(25.));
    assert_eq!(data.look().blur, Some(data.profile.blur));
    assert!(!data.report().mapped.iter().any(|s| s == "Flou"));
}
