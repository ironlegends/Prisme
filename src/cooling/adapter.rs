//! Separate display evidence from admission. This adapter has no write surface.
mod wddm;

use super::{
    CONFIG, ROOT, current, named_pair_mode, profile_parts, read_json, readings, saved_tach,
    transfer, unpaired, visible_fan_slot,
};
use readings::Published;
use serde_json::{Value, json};
use std::path::Path;

fn active_settings() -> Option<Value> {
    let name = current().ok()?;
    let value = read_json(&Path::new(CONFIG).join(&name)).ok()?;
    (current().ok()? == name).then_some(value)
}

fn cases(profile: &Value, feed: &Published) -> Option<(Value, Vec<Value>, Vec<Value>)> {
    let (channels, _) = profile_parts(profile).ok()?;
    let fc = &profile[ROOT];
    let sample = feed.as_ref().ok().and_then(Option::as_ref);
    let (mut saved, mut matches) = (0, 0);
    let mut groups = Vec::new();
    let mut transfers = Vec::with_capacity(channels.len());
    for i in 0..channels.len() {
        let preview = transfer::assess(fc, i);
        transfers.push(json!({"point_count":preview.points.len(),"exclusions":preview.exclusions}));
        let control = &fc["Controls"][i];
        if !matches!(visible_fan_slot(control), Some((base, "0" | "3")) if base.starts_with("/lpc/"))
        {
            continue;
        }
        let pair = &control["PairedFanSensor"];
        let mode = named_pair_mode(pair);
        let id = saved_tach(fc, i);
        let reading = id.and_then(|id| {
            let (board, fresh) = sample?;
            Some((board.paired(id)?, *fresh))
        });
        let (status, rpm) = match (id, reading) {
            (None, _) if unpaired(pair) => ("not_paired", None),
            (None, _) => ("unresolved_pair", None),
            (_, Some((0, true))) => ("paired_zero", Some(0)),
            (_, Some((rpm, true))) => ("paired", Some(rpm)),
            (_, Some((_, false))) => ("stale", None),
            _ if feed.is_err() => ("invalid_source", None),
            _ => ("missing", None),
        };
        saved += usize::from(id.is_some());
        matches += usize::from(rpm.is_some());
        groups.push(json!({"mode":mode,"status":status,"rpm":rpm}));
    }
    Some((
        json!({"recorded_case_links":saved,"exact_publisher_matches":matches}),
        groups,
        transfers,
    ))
}

fn report(
    hardware: &str,
    profile: Option<&Value>,
    shared: Option<&readings::Board>,
    feed: &Published,
    raw: Option<u32>,
) -> Value {
    let (file_status, local) = match feed {
        Ok(Some((board, true))) => ("fresh", Some(board)),
        Ok(Some(_)) => ("stale", None),
        Ok(None) => ("missing", None),
        Err(()) => ("invalid", None),
    };
    let board = shared.or(local);
    let case = profile.and_then(|p| cases(p, feed));
    let positive = raw.filter(|n| (1..=30_000).contains(n));
    json!({
        "mode":"read-only",
        "hardware_queries":hardware,
        "write_access":"refused",
        "transfer":case.as_ref().map(|c| &c.2),
        "case":{
            "source":board.map(|b| b.source),
            "highest_labelled_case_rpm":board.and_then(|b| b.rpm(readings::Role::Case)),
            "profile_counts":case.as_ref().map(|c| &c.0),
            "identity_feed_status":file_status,
            "group_evidence":case.as_ref().map(|c| &c.1),
            "verified_physical_pair":false,
            "blocker":"no_exclusive_handoff_or_verified_firmware_recovery"
        },
        "gpu":{
            "source":"WDDM",
            "scope":"main_fan_only",
            "adapter_filter":"single_local_nvidia",
            "main_rpm":positive,
            "status":match (positive, raw) {
                (Some(_), _) => "reported",
                (_, Some(0)) => "zero_unconfirmed",
                _ => "unavailable",
            },
            "blocker":"no_per_channel_tach_or_exclusive_handoff"
        }
    })
}

pub(crate) fn check(files_only: bool) -> Value {
    if cfg!(any(test, feature = "studio-lab")) {
        return report("isolated", None, None, &Ok(None), None);
    }
    let profile = active_settings();
    let gpu = if files_only { None } else { wddm::main_rpm() };
    let now = readings::unix_now().unwrap_or(0);
    let shared = (!files_only).then(|| readings::shared(now)).flatten();
    report(
        if files_only { "files-only" } else { "passive" },
        profile.as_ref(),
        shared.as_ref(),
        &readings::published(now),
        gpu,
    )
}

#[cfg(test)]
#[test]
fn transfer_report_covers_each_control_without_labels_or_settings() {
    let p = super::tests::config();
    let out = report("isolated", Some(&p), None, &Ok(None), None);
    let channels = out["transfer"].as_array().unwrap();
    assert_eq!(channels.len(), 3);
    assert_eq!(channels[0]["point_count"], 0);
    assert_eq!(channels[1]["point_count"], 2);
    assert_eq!(channels[1]["exclusions"][0], "protected");
    for sensitive in ["/lpc/", "Front", "AiO", "25,60", "Case Fans"] {
        assert!(!out.to_string().contains(sensitive));
    }
}

#[cfg(test)]
#[test]
fn publisher_match_and_gpu_rpm_never_enable_commands() {
    let mut profile = super::tests::config();
    let input = br#"{"unix_s":100,"fans":[{"id":"/lpc/chip/fan/0","role":"case","rpm":0},{"id":"extra","role":"case","rpm":1600}]}"#;
    let wrong_id = br#"{"unix_s":100,"fans":[{"id":"/lpc/CHIP/fan/0","rpm":0}]}"#;
    let feed = |bytes: &[u8], fresh, now| readings::observe(bytes, fresh, now).map(Some);
    let fresh = feed(input, true, 100);
    let show = |p: &Value, f: &Published, r| report("passive", Some(p), None, f, r);
    let evidence = |p: &Value, f: &Published| show(p, f, None)["case"]["group_evidence"][0].clone();
    let mut set = |mode: Value| {
        profile[ROOT]["Controls"][0]["PairedFanSensor"]["Mode"] = mode;
        profile.clone()
    };
    let numeric = set(1.into());
    let out = show(&numeric, &fresh, Some(842));
    assert_eq!(out["case"]["profile_counts"]["exact_publisher_matches"], 1);
    assert_eq!(out["case"]["highest_labelled_case_rpm"], 1600);
    assert_eq!(out["case"]["verified_physical_pair"], false);
    assert_eq!(out["write_access"], "refused");
    assert!(!out.to_string().contains("/lpc/"));
    assert_eq!(out["gpu"]["main_rpm"], 842);
    for (snapshot, status, rpm) in [
        (fresh.clone(), "paired_zero", Some(0)),
        (Ok(None), "missing", None),
        (feed(wrong_id, true, 100), "missing", None),
        (feed(wrong_id, false, 100), "missing", None),
        (feed(input, true, 104), "stale", None),
        (feed(input, false, 100), "stale", None),
        (feed(input, true, 99), "invalid_source", None),
    ] {
        assert_eq!(
            evidence(&numeric, &snapshot),
            json!({"mode":"unknown","status":status,"rpm":rpm})
        );
    }
    for (name, status, without_id) in [
        ("None", "not_paired", "not_paired"),
        ("Default", "paired_zero", "unresolved_pair"),
        ("Custom", "paired_zero", "unresolved_pair"),
    ] {
        let mut p = set(name.into());
        let group = evidence(&p, &fresh);
        assert_eq!(group["mode"], name.to_ascii_lowercase());
        assert_eq!(group["status"], status);
        p[ROOT]["Controls"][0]["PairedFanSensor"]["Identifier"] = Value::Null;
        assert_eq!(
            evidence(&p, &fresh),
            json!({"mode":group["mode"],"status":without_id,"rpm":null})
        );
    }
    assert_eq!(evidence(&set(2.into()), &fresh)["mode"], "unknown");
    let mut custom = set("Custom".into());
    let fc = &mut custom[ROOT];
    fc["Controls"][0]["PairedFanSensor"]["Identifier"] = "extra".into();
    fc["FanSensors"][0]["Identifier"] = "extra".into();
    let duplicate = fc["Controls"][0].clone();
    assert_eq!(evidence(&custom, &fresh)["rpm"], 1600);
    custom[ROOT]["Controls"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert_eq!(evidence(&custom, &fresh)["status"], "unresolved_pair");
    for (raw, status) in [
        (Some(0), "zero_unconfirmed"),
        (Some(u32::MAX), "unavailable"),
        (None, "unavailable"),
    ] {
        assert_eq!(show(&numeric, &fresh, raw)["gpu"]["status"], status);
    }
}
