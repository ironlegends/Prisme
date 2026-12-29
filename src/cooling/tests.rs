//! Tests de lecture et de copie des profils de ventilation.
use super::*;
use serde_json::json;

fn boost(value: &mut Value, name: &str, delta: u8) -> Result<(), String> {
    let points = parse(value)?
        .curves
        .into_iter()
        .find(|c| c.name == name)
        .ok_or(INVALID)?
        .points;
    apply_points(value, name, &points, &preview_points(&points, delta))
}

#[test]
fn cooling_indirect_consumers_block_export_even_if_their_json_also_has_points() {
    for field in [
        "FanCurves",
        "SelectedControl",
        "Function",
        "SelectedFanCurves",
        "SelectedMixFunction",
    ] {
        let mut value = config();
        value[ROOT]["FanCurves"][1][field] = json!({"Name":"Case Fans"});
        let original = value.clone();
        assert!(!parse(&value).unwrap().can_export("Case Fans"), "{field}");
        assert!(boost(&mut value, "Case Fans", 5).is_err());
        assert_eq!(value, original);
    }
}

#[test]
fn cooling_reasons_distinguish_pumps_unassigned_curves_and_inactive_profiles() {
    let mut value = config();
    let data = parse(&value).unwrap();
    assert!(data.export_reason(1).contains("Pompe"));
    assert!(data.export_reason(0).contains("profil actif"));
    value[ROOT]["Controls"][0]["SelectedFanCurve"] = Value::Null;
    let data = parse(&value).unwrap();
    assert!(data.export_reason(0).contains("sans contrôle"));
    assert!(!data.can_export("Case Fans"));
}

#[test]
fn display_visible_channels_and_percentage_graphs() {
    let result = parse(&config()).unwrap();
    assert_eq!(result.exportable, ["Case Fans"]);
    assert_eq!(result.channels.iter().filter(|c| !c.hidden).count(), 2);
    assert_eq!(result.channels.len(), 3);
    assert_eq!(result.channels[2].name, "Rear");
    assert_eq!(result.channels[1].name, "AiO Pump");
    assert!(!result.channels[1].enabled);
    assert_eq!(result.curves[0].name, "Case Fans");
    assert_eq!(result.curves[0].points[1], [61.125001_f64 as f32, 45.5]);
}

#[test]
fn long_labels_do_not_expand_the_view_or_weaken_assignment_checks() {
    let mut value = config();
    let name = "é".repeat(2048);
    value[ROOT]["Controls"][0]["NickName"] = json!(name);
    value[ROOT]["FanCurves"][0]["Name"] = json!(name);
    value[ROOT]["Controls"][0]["SelectedFanCurve"]["Name"] = json!(name);
    let parsed = parse(&value).unwrap();
    assert!(parsed.channels[0].name.chars().count() <= 128);
    assert!(parsed.channels[0].curve.chars().count() <= 128);
    assert!(parsed.curves[0].name.chars().count() <= 128);
    assert!(parsed.exportable.is_empty());
    assert_eq!(parsed.settings, value);
    value[ROOT]["FanCurves"][1]["Name"] = json!(format!("{name}x"));
    let parsed = parse(&value).unwrap();
    assert_eq!(parsed.curves[0].name, parsed.curves[1].name);
    assert_eq!(parsed.curve_for(0), Some(0));
    value[ROOT]["Controls"][0]["SelectedFanCurve"]["Name"] = json!(format!("{name}y"));
    assert_eq!(parse(&value).unwrap().curve_for(0), None);
}

#[test]
fn missing_name_is_never_associated_by_its_display_placeholder() {
    let mut value = config();
    value[ROOT]["FanCurves"][0]["Name"] = Value::Null;
    value[ROOT]["Controls"][0]["SelectedFanCurve"]["Name"] = json!("Courbe sans nom");
    assert_eq!(parse(&value).unwrap().curve_for(0), None);
}

#[test]
fn explicit_rejected_pair_modes_override_a_stale_identifier() {
    let mut profile = config();
    for mode in [
        json!("None"),
        json!("unknown"),
        json!(null),
        json!(0),
        json!(3),
    ] {
        profile[ROOT]["Controls"][0]["PairedFanSensor"]["Mode"] = mode;
        assert!(parse(&profile).unwrap().exportable.is_empty());
    }
    for mode in [json!("Default"), json!("Custom"), json!(1), json!(2)] {
        profile[ROOT]["Controls"][0]["PairedFanSensor"]["Mode"] = mode;
        assert_eq!(parse(&profile).unwrap().exportable, ["Case Fans"]);
    }
}

#[test]
fn ambiguous_sensor_or_control_associations_are_never_exportable() {
    let mut value = config();
    let fc = &mut value[ROOT];
    let paired = fc["Controls"][0]["PairedFanSensor"].clone();
    fc["Controls"][1]["PairedFanSensor"] = paired;
    assert!(parse(&value).unwrap().exportable.is_empty());
    let mut value = config();
    let fc = &mut value[ROOT];
    let sensor = fc["FanSensors"][0].clone();
    fc["FanSensors"].as_array_mut().unwrap().push(sensor);
    assert!(parse(&value).unwrap().exportable.is_empty());
    let mut value = config();
    let fc = &mut value[ROOT];
    fc["Controls"][1]["Identifier"] = fc["Controls"][0]["Identifier"].clone();
    assert!(parse(&value).unwrap().exportable.is_empty());
}

#[test]
fn preserves_settings_and_unknown_curves_but_never_treats_them_as_graphs() {
    let mut value = config();
    value[ROOT]["Controls"][0]["Calibration"] = json!([[20, 460, false], [60, 1020, true]]);
    value[ROOT]["FanCurves"][1] = json!({"Name":"Mix","IsHidden":true,"Function":1});
    value["MainWindow"] = json!({"ShowHiddenCards":true,"TrayIcons":[{"Color":"#123456"}]});
    let result = parse(&value).unwrap();
    assert!(result.exportable.is_empty());
    assert_eq!(result.curves.len(), 2);
    assert_eq!(result.curves[1].name, "Mix");
    assert!(result.curves[1].points.is_empty());
    assert_eq!(result.settings, value);
}

#[test]
fn hidden_percentage_curve_is_visible_on_request_but_never_exportable() {
    let mut value = config();
    value[ROOT]["FanCurves"][0]["IsHidden"] = json!(true);
    let result = parse(&value).unwrap();
    assert_eq!(result.curves[0].points.len(), 4);
    assert!(!result.can_export("Case Fans"));
}

#[test]
fn deeply_nested_options_do_not_multiply_export_size() {
    let path = std::env::current_exe()
        .unwrap()
        .with_file_name(format!("cooling-nested-{}.json", std::process::id()));
    let mut value = config();
    let mut nested = json!(vec![0; 256]);
    for _ in 0..24 {
        nested = json!([nested]);
    }
    value["ThirdParty"] = nested;
    save_copy(&path, &value).unwrap();
    let bytes = fs::read(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), value);
    assert!(bytes.len() <= 2 * value.to_string().len());
}

#[test]
fn an_unreadable_folder_is_reported_without_its_path() {
    let error = folders(&Path::new(CONFIG).join("absent")).unwrap_err();
    assert!(error.starts_with("Fichier inaccessible ("), "{error}");
    assert!(
        !error.contains(ROOT) && !error.contains(['\\', ':']),
        "{error}"
    );
}

#[test]
fn export_never_replaces_a_file() {
    let path = std::env::current_exe()
        .unwrap()
        .with_file_name(format!("cooling-test-{}.json", std::process::id()));
    save_copy(&path, &config()).unwrap();
    assert!(save_copy(&path, &json!({})).is_err());
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
        config()
    );
    fs::remove_file(path).unwrap();
}

#[test]
#[ignore = "read-only check on a PC with installed profiles"]
fn inspect_installed_profile() {
    let (data, _) = snapshot().unwrap();
    eprintln!(
        "Profiles {}, channels {}, curves {}, exportable {}",
        data.profiles.len(),
        data.channels.len(),
        data.curves.len(),
        data.exportable.len()
    );
    assert!(data.profiles.contains(&data.current));
    for name in &data.exportable {
        let mut source = read_json(&Path::new(CONFIG).join(&data.current)).unwrap();
        boost(&mut source, name, 5).unwrap();
    }
}

#[test]
fn rejects_ambiguous_or_unrecognized_profiles() {
    let mut value = config();
    value[ROOT]["Controls"][1]["SelectedFanCurve"]["Name"] = json!("case fans");
    assert!(boost(&mut value, "Case Fans", 5).is_err());
    let mut value = config();
    value[ROOT]["FanCurves"][1]["Name"] = json!("CASE FANS");
    assert!(boost(&mut value, "Case Fans", 15).is_err());
    let mut value = config();
    value["__VERSION__"] = json!("unknown");
    assert!(parse(&value).is_err());
    let mut value = config();
    value[ROOT]["Controls"] = json!([]);
    assert!(parse(&value).is_err());
}

pub(super) fn paired(mode: Value, start: u8, stop: u8, step: u8) -> Value {
    let mut p = config();
    let c = &mut p[ROOT]["Controls"][0];
    c["PairedFanSensor"]["Mode"] = mode;
    c["SelectedStart"] = start.into();
    c["SelectedStop"] = stop.into();
    c["SelectedCommandStepUp"] = step.into();
    c["SelectedCommandStepDown"] = step.into();
    c["ForceApply"] = false.into();
    c["SelectedOffset"] = 0.into();
    c["MinimumPercent"] = 0.into();
    c["MaximumPercent"] = 100.into();
    p
}

pub(super) fn config() -> Value {
    json!({"__VERSION__":"289",(ROOT):{
        "Controls":[
            {"NickName":"Front","Identifier":"/lpc/chip/control/0","PairedFanSensor":{"Identifier":"/lpc/chip/fan/0"},"Enable":true,"ManualControl":false,"IsHidden":false,"SelectedFanCurve":{"Name":"Case Fans"}},
            {"NickName":"AiO Pump","Identifier":"control/1","Enable":false,"ManualControl":false,"IsHidden":false,"SelectedFanCurve":{"Name":"AiO"}},
            {"NickName":"Rear","Identifier":"control/2","Enable":false,"ManualControl":false,"IsHidden":true,"SelectedFanCurve":null}
        ],
        "FanSensors":[{"Identifier":"/lpc/chip/fan/0","NickName":"Front"}],"FanCurves":[
            {"Name":"Case Fans","IsHidden":false,"MaximumCommand":100,"CommandMode":0,"Points":["30,0","61.125001,45.5","80,98","90,100"]},
            {"Name":"AiO","IsHidden":false,"MaximumCommand":100,"CommandMode":0,"Points":["25,60","90,100"]}
        ]
    }, "Sensors":{"Other":123}})
}

#[test]
fn only_local_profiles_in_standard_cache() {
    for name in [
        "../test.json",
        r"c:\x.json",
        r".\y.json",
        "-e.json",
        " -x.json",
        "a:b.json",
        "test.exe",
        ".json",
        "NUL.json",
        "COM1.json",
    ] {
        assert!(!valid_name(name), "{name}");
    }
    let mut cache = json!({"CustomConfigFolder":CONFIG,"CurrentConfigFileName":"Été 2.json"});
    assert_eq!(active(&cache).unwrap(), "Été 2.json");
    cache["CustomConfigFolder"] = json!(r"C:\Temp");
    assert!(active(&cache).is_err());
}

#[test]
fn multipoint_edits_preserve_all_unrelated_data() {
    let mut value = config();
    let original = parse(&value).unwrap().curves.remove(0).points;
    let mut edited = original.clone();
    edited[1][1] = 53.25;
    edited[2][1] = 99.5;
    let mut expected = value.clone();
    expected[ROOT]["FanCurves"][0]["Points"] =
        json!(["30,0", "61.125001,53.25", "80,99.5", "90,100"]);
    apply_points(&mut value, "Case Fans", &original, &edited).unwrap();
    assert_eq!(value, expected);
    assert!(apply_points(&mut value, "Case Fans", &original, &edited).is_err());
}

#[test]
fn presets_are_bounded_and_preserve_zero() {
    let original = [[25., 0.], [40., 36.5], [60., 96.]];
    assert_eq!(
        preview_points(&original, 5),
        [[25., 0.], [40., 41.5], [60., 100.]]
    );
    assert_eq!(preview_points(&original, 15)[1][1], 51.5);
    assert_eq!(preview_points(&original, 7), original);
}

#[test]
fn invalid_edits_leave_original_intact() {
    let mut value = config();
    let original = parse(&value).unwrap().curves.remove(0).points;
    let unchanged = value.clone();
    for (index, speed) in [
        (0, 1.),
        (1, 45.),
        (1, 99.),
        (3, 101.),
        (2, f32::NAN),
        (2, f32::INFINITY),
    ] {
        let mut edited = original.clone();
        edited[index][1] = speed;
        assert!(apply_points(&mut value, "Case Fans", &original, &edited).is_err());
    }
    let mut edited = preview_points(&original, 5);
    edited[2][0] += 1.;
    assert!(apply_points(&mut value, "Case Fans", &original, &edited).is_err());
    assert!(apply_points(&mut value, "Case Fans", &original, &original[..3]).is_err());
    assert!(apply_points(&mut value, "Case Fans", &original, &original).is_err());
    assert_eq!(value, unchanged);
}

#[test]
fn indistinguishable_or_reversed_temperatures_are_not_exportable() {
    for points in [
        json!(["30,25", "30.00000001,30"]),
        json!(["40,25", "30,30"]),
    ] {
        let mut value = config();
        value[ROOT]["FanCurves"][0]["Points"] = points;
        assert!(!parse(&value).unwrap().can_export("Case Fans"));
    }
}

#[test]
fn monotonicity_uses_written_precision_and_preserves_descending_curves() {
    for (points, index, speed) in [
        (json!(["30,25", "40,45.4999999", "50,90"]), 0, 45.5),
        (json!(["30,75", "40,55", "50,20"]), 1, 80.),
    ] {
        let mut value = config();
        value[ROOT]["FanCurves"][0]["Points"] = points;
        let original = parse(&value).unwrap().curves.remove(0).points;
        let mut edited = original.clone();
        edited[index][1] = speed;
        assert!(apply_points(&mut value, "Case Fans", &original, &edited).is_err());
    }
}

#[test]
fn untouched_speeds_retain_more_precision_than_the_ui() {
    let mut value = config();
    value[ROOT]["FanCurves"][0]["Points"][1] = json!("61.125001,45.5000001");
    let original = parse(&value).unwrap().curves.remove(0).points;
    let mut edited = original.clone();
    edited[2][1] = 99.;
    apply_points(&mut value, "Case Fans", &original, &edited).unwrap();
    assert_eq!(
        value[ROOT]["FanCurves"][0]["Points"][1],
        "61.125001,45.5000001"
    );
}

#[test]
fn boost_preserves_temperatures_stop_and_other_settings() {
    let mut value = config();
    let mut wanted = value.clone();
    wanted[ROOT]["FanCurves"][0]["Points"] = json!(["30,0", "61.125001,55.5", "80,100", "90,100"]);
    boost(&mut value, "Case Fans", 10).unwrap();
    assert_eq!(value, wanted);
}

#[test]
fn rejects_pumps_inactive_hidden_manual_and_ambiguous_curves() {
    for (key, val) in [
        ("NickName", json!("Pompe")),
        ("Identifier", json!("/pump/1")),
        ("Enable", json!(false)),
        ("IsHidden", json!(true)),
        ("ManualControl", json!(true)),
    ] {
        let mut value = config();
        let mut channel = value[ROOT]["Controls"][0].clone();
        channel[key] = val;
        value[ROOT]["Controls"][2] = channel;
        assert!(boost(&mut value, "Case Fans", 5).is_err(), "{key}");
    }
    for (key, val) in [
        ("CommandMode", json!(1)),
        ("Points", json!(["20,NaN", "40,50"])),
        ("Points", json!(["20,45", "30,111"])),
    ] {
        let mut value = config();
        value[ROOT]["FanCurves"][0][key] = val;
        assert!(boost(&mut value, "Case Fans", 15).is_err());
    }
    let mut value = config();
    assert!(boost(&mut value, "Case Fans", 7).is_err());
    assert!(boost(&mut value, "AiO", 5).is_err());
    value[ROOT]["FanCurves"][1]["Name"] = json!("Case Fans");
    assert!(boost(&mut value, "Case Fans", 15).is_err());
}
