use super::{ROOT, run};
use serde_json::{Value, json};

fn trace(temperatures: &[i32]) -> Value {
    let mut profile = crate::cooling::tests::paired(json!(1), 42, 36, 8);
    let curve = &mut profile[ROOT]["FanCurves"][0];
    curve["SelectedTempSource"] = json!({"Identifier":"cpu"});
    curve["Points"] = json!(["40,35", "50,45", "60,55", "70,70", "80,100"]);
    curve["HysteresisConfig"] = json!({
        "HysteresisValueUp":2,"HysteresisValueDown":2,
        "ResponseTimeUp":4,"ResponseTimeDown":10,"IgnoreHysteresisAtLimits":true
    });
    let samples: Vec<_> = temperatures
        .iter()
        .enumerate()
        .map(|(i, t)| json!({"at_ms": i*1000, "temperature_c": t, "rpm": 520}))
        .collect();
    json!({"profile":profile,"control":"/lpc/chip/control/0","tach":"/lpc/chip/fan/0",
        "source":"cpu","initial_percent":46.667,"samples":samples})
}

fn predict(input: &Value) -> Value {
    let result = run(input.to_string().as_bytes()).unwrap();
    assert_eq!(result["mode"], "offline");
    assert_eq!(result["write_access"], "refused");
    assert!(!result.to_string().contains("/lpc/"));
    result["predicted_pct"].clone()
}

#[test]
fn a_brief_cold_dip_does_not_stop_the_second_group() {
    let mut input = trace(&[37, 47, 48, 49, 50, 51]);
    assert_eq!(
        predict(&input),
        json!([46.667, 46.667, 46.667, 46.667, 46.667, 46.667])
    );
    input["samples"][5]["temperature_c"] = json!(80);
    assert_eq!(predict(&input)[5], 100.0);
}

#[test]
fn sustained_cooling_then_restart_uses_prior_tach_and_independent_delays() {
    let mut t = vec![39; 10];
    t.extend([44; 6]);
    let mut input = trace(&t);
    input["profile"][ROOT]["FanCurves"][0]["HysteresisConfig"]["IgnoreHysteresisAtLimits"] =
        json!(false);
    for i in 10..15 {
        input["samples"][i]["rpm"] = json!(0);
    }
    let out = predict(&input);
    assert_eq!(out[8], 46.667);
    // Descente de 8 points, puis arrêt au-dessous de 36.
    assert_eq!(out[9], 38.824);
    assert_eq!(out[10], 0.0);
    assert_eq!(out[12], 0.0);
    assert_eq!(out[13], 41.961);
    assert_eq!(out[14], 41.961);
    assert_eq!(out[15], 38.824);
}

#[test]
fn the_lower_endpoint_does_not_bypass_the_ramp() {
    let input = trace(&[40, 39, 38, 37, 37]);
    assert_eq!(
        predict(&input),
        json!([46.667, 46.667, 46.667, 38.824, 0.0])
    );
}

#[test]
fn profile_steps_and_feedback_are_channel_specific() {
    let mut input = trace(&[60, 60, 60, 60, 60]);
    let c = &mut input["profile"][ROOT]["Controls"][0];
    c["SelectedCommandStepUp"] = json!(3);
    c["SelectedStart"] = json!(0);
    c["SelectedStop"] = json!(0);
    assert_eq!(
        predict(&input),
        json!([46.667, 46.667, 46.667, 49.804, 52.941])
    );
}

#[test]
fn lhm_replay_requires_a_known_provider_and_the_same_device() {
    let original = trace(&[80]).to_string();
    for base in ["/usbhid/1E71/3008/unit", "/gpu-nvidia/0", "/gpu-amd/2"] {
        let input = original.replace("/lpc/chip", base);
        assert_eq!(
            predict(&serde_json::from_str(&input).unwrap()),
            json!([100.0])
        );
        let mixed = input.replace(&format!("{base}/fan/"), "/gpu-amd/1/fan/");
        assert!(run(mixed.as_bytes()).is_err());
    }
    for bad in [
        "/usbhid/1E71/FFFF/unit",
        "/usbhid/1E71/3008/",
        "/gpu-nvidia/0x",
    ] {
        assert!(run(original.replace("/lpc/chip", bad).as_bytes()).is_err());
    }
}

#[test]
fn a_stopped_gpu_near_its_threshold_waits_for_a_real_rise() {
    let mut input = trace(&[42, 44, 44, 44, 44, 43, 45, 45, 45, 45, 45]);
    let ctrl = "NVApiWrapper/test/control/0";
    let tach = "NVApiWrapper/test/fan/0";
    input["control"] = json!(ctrl);
    input["tach"] = json!(tach);
    input["initial_percent"] = json!(0);
    let fc = &mut input["profile"][ROOT];
    fc["Controls"][0]["Identifier"] = json!(ctrl);
    fc["Controls"][0]["PairedFanSensor"]["Identifier"] = json!(tach);
    fc["Controls"][0]["SelectedStart"] = json!(45);
    fc["FanSensors"][0]["Identifier"] = json!(tach);
    let g = &mut fc["FanCurves"][0];
    g["Points"] = json!(["30,0", "40,30", "50,50", "80,100"]);
    g["HysteresisConfig"]["ResponseTimeUp"] = json!(3);
    for i in 0..10 {
        input["samples"][i]["rpm"] = json!(0);
    }
    let out = predict(&input);
    assert_eq!(out, json!([0., 0., 0., 0., 0., 0., 0., 0., 45., 45., 40.]));
}

#[test]
fn a_missing_rotation_never_holds_a_high_demand_at_kickstart_speed() {
    let mut input = trace(&[70; 10]);
    input["initial_percent"] = json!(0);
    for sample in input["samples"].as_array_mut().unwrap() {
        sample["rpm"] = json!(0);
    }
    let out = predict(&input);
    assert_eq!(out[3], 41.961);
    assert_eq!(out[4], 41.961);
    assert_eq!(out[9], 69.804);
    let report = run(input.to_string().as_bytes()).unwrap();
    assert_eq!(report["zero_rpm_after_positive"], 6);
}

#[test]
fn rejects_drift_even_with_individually_plausible_intervals() {
    let mut input = trace(&[45; 7]);
    for (n, row) in input["samples"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        row["at_ms"] = json!(n * 900);
    }
    assert!(run(input.to_string().as_bytes()).is_err());
}

#[test]
fn a_strong_kick_also_respects_the_next_downward_step() {
    let mut input = trace(&[44; 5]);
    input["initial_percent"] = json!(0);
    input["profile"][ROOT]["Controls"][0]["SelectedStart"] = json!(90);
    let out = predict(&input);
    assert_eq!(out[3], 89.804);
    assert_eq!(out[4], 81.961);
}

#[test]
fn a_populated_inventory_must_contain_the_exact_temperature_source() {
    let mut input = trace(&[45]);
    input["profile"][ROOT]["TemperatureSensors"] = json!([{"Identifier":"gpu"}]);
    assert!(run(input.to_string().as_bytes()).is_err());
    input["profile"][ROOT]["TemperatureSensors"] = json!([{"Identifier":"cpu"}]);
    assert_eq!(predict(&input), json!([46.667]));
    input["profile"][ROOT]["TemperatureSensors"] = json!([]);
    assert_eq!(predict(&input), json!([46.667]));
}

#[test]
fn rejects_duplicate_and_custom_sources() {
    let mut input = trace(&[45]);
    let fc = &mut input["profile"][ROOT];
    fc["TemperatureSensors"] = json!([{"Identifier":"cpu"},{"Identifier":"cpu"}]);
    assert!(run(input.to_string().as_bytes()).is_err());
    input["profile"][ROOT]["TemperatureSensors"] = json!([]);
    input["profile"][ROOT]["CustomSensors"] = json!([{"Identifier":"cpu"}]);
    assert!(run(input.to_string().as_bytes()).is_err());
}

#[test]
fn rejects_inconsistent_sources_or_samples_without_partial_output() {
    let mut input = trace(&[44, 44, 44]);
    for (ptr, bad) in [
        ("/control", json!("other")),
        ("/tach", json!("other")),
        ("/source", json!("cpu ")),
        ("/samples/2/at_ms", json!(1000)),
        ("/samples/2/at_ms", json!(3000)),
        ("/samples/2/rpm", Value::Null),
        ("/samples/2/rpm", json!(-1)),
        ("/samples/2/temperature_c", json!(190)),
        ("/initial_percent", json!(101)),
        ("/profile/{ROOT}/Controls/0/Enable", json!(false)),
        ("/profile/{ROOT}/Controls/0/ManualControl", json!(true)),
        ("/profile/{ROOT}/Controls/0/IsHidden", json!(true)),
        (
            "/profile/{ROOT}/Controls/0/PairedFanSensor/Mode",
            json!("None"),
        ),
        ("/profile/{ROOT}/FanCurves/0/Points/1", json!("40,50")),
        ("/profile/{ROOT}/FanCurves/0/Points/1", json!("50,20")),
        ("/profile/{ROOT}/FanCurves/0/CommandMode", json!(1)),
    ] {
        let mut invalid = input.clone();
        *invalid.pointer_mut(&ptr.replace("{ROOT}", ROOT)).unwrap() = bad;
        assert!(run(invalid.to_string().as_bytes()).is_err(), "{ptr}");
    }
    input["samples"][0]["requested_pct"] = json!(80);
    assert!(run(input.to_string().as_bytes()).is_err());
}
