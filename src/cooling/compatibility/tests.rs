//! Identités de catalogue et instantané LHM synthétique, sans pilote.
use super::*;
use serde_json::json;

#[test]
fn snapshots_identify_families_and_pump_slots_without_granting_control() {
    let fixture = json!({"Children":[
        {"HardwareId":"/motherboard","Text":"ASRock Z690-C/ac"},
        {"HardwareId":"/gpu-nvidia/0","Text":"NVIDIA GeForce RTX 3080"},
        {"HardwareId":"/gpu-amd/0","Text":"AMD Radeon RX 7800 XT"},
        {"HardwareId":"/usbhid/0C70/F011/a"},
        {"HardwareId":"/usbhid/1E71/1711/b"},
        {"HardwareId":"/usbhid/1E71/2007/c","Children":[
            {"Type":"Fan","SensorId":"/usbhid/1E71/2007/c/fan/1","Text":"Fans","RawValue":"910 RPM"},
            {"Type":"Fan","SensorId":"/usbhid/1E71/2007/c/fan/0","Text":"Fans","RawValue":"0 RPM"}
        ]},
        {"HardwareId":"/usbhid/1E71/3008/d","Children":[
            {"Type":"Fan","SensorId":"/usbhid/1E71/3008/d/fan/1","Text":"Pump","RawValue":"850 RPM"},
            {"Type":"Fan","SensorId":"/usbhid/1E71/3008/d/fan/0","RawValue":"- RPM"}
        ]}
    ]});
    let result = snapshot(fixture.to_string().as_bytes()).unwrap();
    let devices = result["detected"].as_array().unwrap();
    let families: Vec<_> = devices.iter().map(|d| &d["family"]).collect();
    assert_eq!(
        json!(families),
        json!([
            "board",
            "nvidia",
            "amd",
            "aqua",
            "grid",
            "kraken_x3",
            "kraken"
        ])
    );
    assert_eq!(devices[5]["lhm_rpm_roles"], json!([null, "pump"]));
    assert_eq!(devices[6]["lhm_rpm_roles"], json!(["fans", "pump"]));
    assert_eq!(devices[6]["rpm"], json!([850, null]));
    assert_eq!(result["controllable"], json!([]));
    assert_eq!(result["physically_validated"], json!([]));
    assert_eq!(result["write_access"], "refused");
}

#[test]
fn every_key_maps_to_one_model_without_fuzzy_matches() {
    assert!(lookup("ASUS P8Z68-V PRO").is_some());
    assert!(lookup("Gigabyte P8Z68-V PRO").is_none());
    let catalog = catalog();
    let mut keys = std::collections::HashSet::new();
    let mut counts = std::collections::BTreeMap::new();
    for (kind, row) in models() {
        *counts.entry(kind).or_insert(0) += 1;
        let usb = matches!(kind, "controller" | "aio");
        for key in row.split('|').skip(usize::from(usb)) {
            assert!(keys.insert(key.to_ascii_lowercase()), "{key}");
            let device = Device::new(key).unwrap();
            assert_eq!(device.kind, kind);
            assert!(catalog["families"][device.family]["simulation"].is_string());
            assert_eq!(
                device.model,
                if usb {
                    row.split('|').next().unwrap()
                } else {
                    key
                }
            );
        }
    }
    assert_eq!(
        counts,
        [("board", 249), ("gpu", 39), ("controller", 3), ("aio", 6)].into()
    );
    let rig = || Vec::from(OWNER.map(|name| Device::new(name).unwrap()));
    assert_eq!(report("windows", rig(), false)["controllable"], json!([]));
    assert_eq!(report("windows", rig(), true)["controllable"], json!(OWNER));
    let mut ambiguous = rig();
    ambiguous.push(Device::new(OWNER[1]).unwrap());
    assert_eq!(
        report("windows", ambiguous, true)["controllable"],
        json!([])
    );
    for key in [
        "",
        "ASUS Z690-C/ac",
        "NVIDIA GeForce RTX 3080 Laptop",
        "1E71/3008X",
    ] {
        assert!(lookup(key).is_none());
    }
}

#[test]
fn snapshot_keeps_zero_and_scope_but_never_identity_or_authority() {
    let fixture = json!({"Children":[
        {"HardwareId":"/motherboard","Text":"ASRock B450 Pro4","Children":[
            {"HardwareId":"/lpc/nct/0","Children":[{"Children":[
                {"Type":"Fan","SensorId":"/lpc/nct/0/fan/1","RawValue":"0 RPM"},
                {"Type":"Fan","SensorId":"/lpc/nct/0/fan/2","RawValue":"- RPM"}
            ]}]}
        ]},
        {"HardwareId":"/gpu-amd/0","Text":"AMD Radeon RX 7800 XT","Children":[]},
        {"HardwareId":"/usbhid/1E71/2014/private","Text":"secret","Children":[
            {"Type":"Control","SensorId":"/usbhid/1E71/2014/private/control/0"},
            {"Type":"Fan","SensorId":"/usbhid/1E71/2014/private/fan/1","RawValue":"1450 RPM"}
        ]},
        {"HardwareId":"/usbhid/0C70/F00D/unit","Children":[]},
        {"HardwareId":"/usbhid/1E71/FFFF/private","Text":"NZXT Kraken X3","Children":[]}
    ]});
    let parse = |v: &Value| snapshot(v.to_string().as_bytes());
    let result = parse(&fixture).unwrap();
    assert_eq!(result["detected"].as_array().unwrap().len(), 4);
    assert_eq!(result["detected"][0]["rpm"], json!([0, null]));
    assert_eq!(result["detected"][2]["model"], "NZXT Kraken X3");
    assert_eq!(result["detected"][2]["rpm"], json!([1450]));
    assert_eq!(result["detected"][2]["lhm_rpm_roles"], json!([null]));
    assert_eq!(result["detected"][2]["control_sensors"], 1);
    assert_eq!(result["write_access"], "refused");
    assert_eq!(result["controllable"], json!([]));
    assert_eq!(result["physically_validated"], json!([]));
    assert!(!result.to_string().contains("private"));
    let mut duplicate = fixture.clone();
    duplicate["Children"][2]["Children"][0] = fixture["Children"][2]["Children"][1].clone();
    assert!(parse(&duplicate).is_err());
    let mut bad = fixture;
    bad["Children"][2]["Children"][1]["SensorId"] = json!("/usbhid/1E71/2014/other/fan/1");
    assert!(parse(&bad).is_err());
    assert!(parse(&json!({})).is_err());
    assert!(snapshot(vec![b' '; PROFILE_MAX + 1].as_slice()).is_err());
}
