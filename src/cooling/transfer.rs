//! Étude du profil importé. Aucun accès aux prises ni aux réglages matériels.
use super::{Cooling, MAX_SENSORS, ROOT, saved_pair, unique_graph, unpaired, visible_fan_slot};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Exclusion {
    Protected,
    Control,
    MissingPair,
    UnresolvedPair,
    Curve,
    Points,
    Source,
    StartStop,
    Limits,
    Response,
    Ramp,
}

pub(crate) struct Transfer {
    pub points: Vec<[u8; 2]>,
    pub exclusions: Vec<Exclusion>,
}

impl Cooling {
    pub(crate) fn transfer(&self, i: usize) -> Transfer {
        assess(&self.settings[ROOT], i)
    }
}

pub(super) fn assigned_curve<'a>(fc: &'a Value, control: &Value) -> Option<&'a Value> {
    let (_, curve) = unique_graph(fc, control["SelectedFanCurve"]["Name"].as_str()?)?;
    Some(curve)
}

pub(super) fn standard_limits(control: &Value, curve: Option<&Value>) -> bool {
    control["ForceApply"] == false
        && control["SelectedOffset"].as_f64() == Some(0.)
        && control["MinimumPercent"].as_f64() == Some(0.)
        && control["MaximumPercent"].as_f64() == Some(100.)
        && curve.is_none_or(|c| c["MaximumCommand"].as_f64() == Some(100.))
}

// Lire les entiers à la source. Une conversion via f32 peut effacer une fraction.
fn whole(text: &str) -> Option<u8> {
    let integer = match text.split_once('.') {
        Some((n, fraction)) if !fraction.is_empty() && fraction.bytes().all(|b| b == b'0') => n,
        _ => text,
    };
    integer.parse().ok()
}

fn exact_points(curve: &Value) -> Option<Vec<[u8; 2]>> {
    let rows = curve["Points"].as_array()?;
    if !(2..=5).contains(&rows.len()) {
        return None;
    }
    let mut result = Vec::new();
    for row in rows {
        let (temp, duty) = row.as_str()?.split_once(',')?;
        let point = [whole(temp)?, whole(duty)?];
        if point[0] > 120 || point[1] > 100 {
            return None;
        }
        result.push(point);
    }
    result
        .windows(2)
        .all(|w| w[0][0] < w[1][0] && w[0][1] <= w[1][1])
        .then_some(result)
}

fn direct_source(fc: &Value, curve: &Value) -> bool {
    curve["SelectedTempSource"]["Identifier"]
        .as_str()
        .is_some_and(|id| temperature_links(fc, id) == Some(1))
}

pub(super) fn temperature_links(fc: &Value, id: &str) -> Option<usize> {
    let matches = |key: &str| match &fc[key] {
        Value::Null => Some(0),
        Value::Array(rows) if rows.len() <= MAX_SENSORS => Some(
            rows.iter()
                .filter(|s| s["Identifier"] == id)
                .take(2)
                .count(),
        ),
        _ => None,
    };
    if id.len() > 1024
        || id.trim().is_empty()
        || id.contains(char::is_control)
        || matches("CustomSensors")? != 0
    {
        return None;
    }
    matches("TemperatureSensors")
}

// Les libellés peuvent signaler un risque, jamais prouver un rôle ou une prise.
fn sensitive(label: &Value) -> bool {
    label.as_str().is_some_and(|s| {
        let s = s.to_lowercase();
        ["cpu", "gpu", "radiat", "aio", "pump", "pompe"]
            .iter()
            .any(|word| s.contains(word))
    })
}

pub(super) fn assess(fc: &Value, i: usize) -> Transfer {
    use Exclusion::*;
    let control = &fc["Controls"][i];
    let pair = saved_pair(fc, i);
    // Même un graphe exact ne prouve ni la prise, ni la source du micrologiciel.
    let mut exclusions = vec![Protected];
    if !matches!(visible_fan_slot(control), Some((base, _)) if base.starts_with("/lpc/"))
        || sensitive(&control["NickName"])
        || sensitive(&control["SelectedFanCurve"]["Name"])
        || pair.is_some_and(|(j, id)| {
            !id.starts_with("/lpc/") || sensitive(&fc["FanSensors"][j]["NickName"])
        })
    {
        exclusions.push(Control);
    }
    if pair.is_none() {
        exclusions.push(if unpaired(&control["PairedFanSensor"]) {
            MissingPair
        } else {
            UnresolvedPair
        });
    }
    let curve = assigned_curve(fc, control);
    let points = curve.and_then(exact_points).unwrap_or_default();
    if let Some(curve) = curve {
        if points.is_empty() {
            exclusions.push(Points);
        }
        if !direct_source(fc, curve) {
            exclusions.push(Source);
        }
        if [
            "HysteresisValueUp",
            "HysteresisValueDown",
            "ResponseTimeUp",
            "ResponseTimeDown",
        ]
        .iter()
        .any(|&key| curve["HysteresisConfig"][key].as_f64() != Some(0.))
        {
            exclusions.push(Response);
        }
    } else {
        exclusions.push(Curve);
    }
    let setting = |key: &str| control[key].as_f64();
    if setting("SelectedStart") != Some(0.)
        || setting("SelectedStop") != Some(0.)
        || points.first().is_some_and(|p| p[1] == 0)
    {
        exclusions.push(StartStop);
    }
    if !standard_limits(control, curve) {
        exclusions.push(Limits);
    }
    if setting("SelectedCommandStepUp") != Some(100.)
        || setting("SelectedCommandStepDown") != Some(100.)
    {
        exclusions.push(Ramp);
    }
    Transfer { points, exclusions }
}

#[cfg(test)]
mod tests {
    use super::Exclusion::*;
    use crate::cooling::{ROOT, parse, tests::paired};
    use serde_json::{Value, json};

    fn inspect(p: &Value) -> super::Transfer {
        parse(p).unwrap().transfer(0)
    }

    fn profile() -> Value {
        let mut p = paired(json!("Custom"), 0, 0, 100);
        let fc = &mut p[ROOT];
        fc["TemperatureSensors"] = json!([{"Identifier":"source-A"}]);
        let curve = &mut fc["FanCurves"][0];
        curve["SelectedTempSource"] = json!({"Identifier":"source-A"});
        curve["HysteresisConfig"] = json!({"HysteresisValueUp":0,"HysteresisValueDown":0,
            "ResponseTimeUp":0,"ResponseTimeDown":0,"IgnoreHysteresisAtLimits":false});
        curve["Points"] = json!(["30,40", "60,70", "85,100"]);
        p
    }

    #[test]
    fn transfer_keeps_exact_points_without_claiming_a_physical_mapping() {
        let mut p = profile();
        let preview = inspect(&p);
        assert_eq!(preview.points, [[30, 40], [60, 70], [85, 100]]);
        assert_eq!(preview.exclusions, [Protected]);
        let fc = &mut p[ROOT];
        fc["FanSensors"][0]["Identifier"] = "/lpc/chip/fan/7".into();
        fc["Controls"][0]["PairedFanSensor"]["Identifier"] = "/lpc/chip/fan/7".into();
        fc["FanCurves"][0]["Points"] = json!(["25,30", "40,40", "55,55", "70,70", "80,100"]);
        let preview = inspect(&p);
        assert_eq!(preview.points.len(), 5);
        assert_eq!(preview.exclusions, [Protected]);
    }

    #[test]
    fn transfer_accepts_only_exact_whole_decimals_and_bounded_unique_sources() {
        let mut p = profile();
        p[ROOT]["FanCurves"][0]["Points"] = json!(["30.00,40.0", "80.0,100"]);
        assert_eq!(inspect(&p).points, [[30, 40], [80, 100]]);
        p[ROOT]["CustomSensors"] = json!([{"Identifier":"source-A"}]);
        assert!(inspect(&p).exclusions.contains(&Source));
        p[ROOT]["CustomSensors"] = json!(vec![Value::Null; 4097]);
        assert!(inspect(&p).exclusions.contains(&Source));
    }

    #[test]
    fn transfer_refuses_shared_tachometers_and_incomplete_source_lists() {
        let mut p = profile();
        p[ROOT]["Controls"][1]["PairedFanSensor"] = json!({"Identifier":"/lpc/chip/fan/0"});
        assert!(inspect(&p).exclusions.contains(&UnresolvedPair));
        let mut sensors = vec![Value::Null; 4096];
        sensors.push(json!({"Identifier":"source-A"}));
        p[ROOT]["TemperatureSensors"] = Value::Array(sensors);
        assert!(inspect(&p).exclusions.contains(&Source));
    }

    #[test]
    fn transfer_rejects_ambiguous_or_indirect_curves_and_lossy_conversions() {
        let mut p = profile();
        for points in [
            json!(["20,30", "30,40", "50,60", "60,70", "70,80", "80,100"]),
            json!(["30,40", "30,100"]),
            json!(["30,80", "80,60"]),
            json!(["30,40.000000000000000001", "80,100"]),
            json!(["30.1,40", "80,100"]),
            json!(["30,50", "121,100"]),
            json!(["30,50", "85,101"]),
        ] {
            p[ROOT]["FanCurves"][0]["Points"] = points;
            let preview = inspect(&p);
            assert!(preview.points.is_empty());
            assert!(preview.exclusions.contains(&Points));
        }
        for (path, value) in [
            ("/FanCurves/1/Name", json!(" case fans ")),
            ("/FanCurves/0/CommandMode", json!(1)),
            ("/Controls/0/SelectedFanCurve", Value::Null),
        ] {
            let mut p = profile();
            *p[ROOT].pointer_mut(path).unwrap() = value;
            let preview = inspect(&p);
            assert!(preview.points.is_empty());
            assert!(preview.exclusions.contains(&Curve));
        }
        p[ROOT]["FanCurves"][0]["SelectedControl"] = json!({"Name":"Front"});
        assert!(inspect(&p).exclusions.contains(&Curve));
    }

    #[test]
    fn transfer_reports_missing_ambiguous_or_unusable_evidence() {
        for (path, value, reason) in [
            (
                "/Controls/0/PairedFanSensor/Mode",
                json!("None"),
                MissingPair,
            ),
            (
                "/Controls/0/PairedFanSensor/Identifier",
                Value::Null,
                UnresolvedPair,
            ),
            (
                "/Controls/1/Identifier",
                json!("/lpc/chip/control/0"),
                UnresolvedPair,
            ),
            (
                "/FanSensors/0/Identifier",
                json!("/lpc/chip/FAN/0"),
                UnresolvedPair,
            ),
            (
                "/TemperatureSensors/0/Identifier",
                json!("source-a"),
                Source,
            ),
            (
                "/TemperatureSensors",
                json!([{"Identifier":"source-A"},{"Identifier":"source-A"}]),
                Source,
            ),
            ("/FanCurves/0/SelectedTempSource", Value::Null, Source),
            ("/Controls/0/ManualControl", json!(true), Control),
            ("/Controls/0/Enable", json!(false), Control),
            (
                "/Controls/0/Identifier",
                json!("NVApiWrapper/chip/control/0"),
                Control,
            ),
            ("/Controls/0/NickName", json!("Radiator"), Control),
            ("/FanSensors/0/NickName", json!("AIO Pump"), Control),
            ("/Controls/0/SelectedStart", json!(25), StartStop),
            ("/Controls/0/SelectedStop", Value::Null, StartStop),
            ("/FanCurves/0/Points/0", json!("30,0"), StartStop),
            ("/Controls/0/SelectedOffset", json!(5), Limits),
            ("/Controls/0/MinimumPercent", json!(30), Limits),
            ("/Controls/0/MaximumPercent", json!(90), Limits),
            ("/Controls/0/SelectedCommandStepUp", json!(10), Ramp),
            ("/Controls/0/SelectedCommandStepDown", Value::Null, Ramp),
            (
                "/FanCurves/0/HysteresisConfig/HysteresisValueUp",
                json!(1),
                Response,
            ),
            (
                "/FanCurves/0/HysteresisConfig/ResponseTimeDown",
                json!(2),
                Response,
            ),
        ] {
            let mut p = profile();
            *p[ROOT].pointer_mut(path).unwrap() = value;
            let preview = inspect(&p);
            assert!(preview.exclusions.contains(&reason), "{path}");
            assert!(preview.exclusions.contains(&Protected));
            assert_eq!(preview.points.len(), 3);
        }
    }
}
