//! Inventaire passif. Un nom, une sonde Control ou une courbe ne donne aucun droit d’écriture.
#[cfg(test)]
mod tests;
mod windows;

use super::{archive::PROFILE_MAX, readings};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::HashSet, io::Read};

const TABLE: &str = include_str!("compatibility/models.txt");
// Ce couple décrit le montage existant. Seul le moteur direct vérifie et admet le matériel.
const OWNER: [&str; 2] = ["ASRock Z690-C/ac", "NVIDIA GeForce RTX 3080"];

#[cfg(prisme_live)]
pub(crate) fn control_kind(name: &str) -> Option<&'static str> {
    models().find_map(|(kind, row)| {
        let mut names = row.split('|');
        let matches = if matches!(kind, "controller" | "aio") {
            names.next() == Some(name)
        } else {
            names.any(|v| v == name)
        };
        matches.then_some(kind)
    })
}
#[cfg(prisme_live)]
pub(crate) fn board_identity() -> Option<String> {
    windows::board()
}

fn models() -> impl Iterator<Item = (&'static str, &'static str)> {
    TABLE
        .lines()
        .filter(|s| !s.starts_with('#'))
        .filter_map(|s| s.split_once('|'))
}

pub(crate) fn catalog() -> Value {
    let family = |windows: &str, lhm: &str, simulation: &str| json!({"windows":windows,"lhm_snapshot":lhm,"simulation":simulation});
    // Le texte source complet, mentions de licence comprises, accompagne chaque binaire.
    json!({"groups":models().count(),"source":TABLE,
        "families":{
            "board":family("bios", "super_io", "recorded_lpc_pair"),
            "nvidia":family("dxgi", "gpu_nvidia", "recorded_gpu_or_nvapi_pair"),
            "amd":family("dxgi", "gpu_amd", "recorded_gpu_pair"),
            "aqua":family("usb", "fan_rpm", "recorded_usb_pair"),
            "grid":family("usb", "fan_rpm_and_control", "recorded_usb_pair"),
            "kraken_x3":family("usb", "pump_only", "recorded_usb_pair"),
            "kraken":family("usb", "pump_and_fans", "recorded_usb_pair")
        },
        "hwinfo_sm2":"independent_readings",
        "qualified_configuration":{"models":OWNER,"scope":"one_rig_only","outputs":6,
            "backends":{"pawnio_nct6796dr":4,"nvml":2}}})
}

fn lookup(key: &str) -> Option<(&'static str, &'static str)> {
    models().find_map(|(kind, row)| {
        let mut keys = row.split('|');
        if matches!(kind, "controller" | "aio") {
            let name = keys.next()?;
            keys.any(|s| s.eq_ignore_ascii_case(key))
                .then_some((kind, name))
        } else {
            keys.find(|s| s.eq_ignore_ascii_case(key))
                .map(|name| (kind, name))
        }
    })
}

#[derive(Serialize)]
struct Device {
    kind: &'static str,
    model: &'static str,
    family: &'static str,
    rpm: Vec<Option<u32>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    lhm_rpm_roles: Vec<Option<&'static str>>,
    control_sensors: usize,
}

impl Device {
    fn new(key: &str) -> Option<Self> {
        let (kind, model) = lookup(key.trim())?;
        let family = match kind {
            "board" => "board",
            "gpu" if model.starts_with("NVIDIA ") => "nvidia",
            "gpu" if model.starts_with("AMD ") => "amd",
            "controller" if model.starts_with("Aqua Computer ") => "aqua",
            "controller" if model == "NZXT GRID+ V3" => "grid",
            "aio" if model == "NZXT Kraken X3" => "kraken_x3",
            "aio" if model.starts_with("NZXT Kraken ") => "kraken",
            _ => return None,
        };
        Some(Self {
            kind,
            model,
            family,
            rpm: vec![],
            lhm_rpm_roles: vec![],
            control_sensors: 0,
        })
    }
}

fn report(source: &str, detected: Vec<Device>, live: bool) -> Value {
    let active = live
        && OWNER
            .iter()
            .all(|&name| detected.iter().filter(|d| d.model == name).count() == 1);
    let controllable = if active { &OWNER[..] } else { &[] };
    json!({"source":source, "detected":detected, "mode":"read-only", "write_access":"refused",
        "controllable":controllable, "physically_validated":[]})
}

pub(crate) fn local() -> Value {
    if cfg!(any(test, feature = "studio-lab")) {
        return report("isolated", vec![], false);
    }
    let mut devices = vec![];
    let board = windows::board();
    devices.extend(
        board
            .as_deref()
            .and_then(|name| hardware("/motherboard", name)),
    );
    let gpu = windows::gpus(&mut devices);
    let usb = windows::usb(&mut devices);
    // Un relevé LHM ou HWiNFO ne prouve jamais le pilotage. Le statut privé doit être frais et sain.
    #[cfg(prisme_live)]
    let live = readings::unix_now()
        .and_then(super::replay::direct::run::owner::live)
        .is_some_and(|s| s.profile_ok);
    #[cfg(not(prisme_live))]
    let live = false;
    let mut out = report("windows", devices, gpu && live);
    out["inventory"] = json!({"board_read":board.is_some(),"gpu_complete":gpu,"usb_complete":usb});
    let shared = readings::unix_now().and_then(readings::shared);
    out["hwinfo_fan_count"] = json!(shared.as_ref().map(|b| b.fans.len()));
    out["hwinfo_rpm"] = shared.map_or(Value::Null, |b| b.rpm_summary());
    out
}

fn index(s: &str) -> bool {
    s.parse::<u16>().is_ok_and(|n| n.to_string() == s)
}

fn gpu(id: &str) -> Option<&'static str> {
    let (provider, n) = id.rsplit_once('/')?;
    match provider {
        "/gpu-nvidia" if index(n) => Some("NVIDIA "),
        "/gpu-amd" if index(n) => Some("AMD "),
        _ => None,
    }
}

fn usb(id: &str) -> Option<Device> {
    let (key, unit) = id.strip_prefix("/usbhid/")?.rsplit_once('/')?;
    if key.len() != 9
        || unit.is_empty()
        || unit.contains(char::is_whitespace)
        || unit.contains(char::is_control)
    {
        return None;
    }
    Device::new(key).filter(|d| matches!(d.kind, "controller" | "aio"))
}

// Une paire enregistrée sert au rejeu hors ligne uniquement. Aucun rapprochement par libellé.
pub(super) fn replay_pair(control: &str, tach: &str) -> bool {
    let Some((id, slot)) = control.rsplit_once("/control/") else {
        return false;
    };
    index(slot)
        && (gpu(id).is_some() || usb(id).is_some())
        && tach
            .rsplit_once("/fan/")
            .is_some_and(|(parent, n)| parent == id && index(n))
}

fn hardware(id: &str, label: &str) -> Option<Device> {
    if id == "/motherboard" {
        return Device::new(label).filter(|d| d.kind == "board");
    }
    if let Some(vendor) = gpu(id) {
        return Device::new(label).filter(|d| d.kind == "gpu" && d.model.starts_with(vendor));
    }
    usb(id)
}

#[derive(Default)]
struct Snapshot<'a> {
    devices: Vec<Device>,
    seen: HashSet<&'a str>,
}

impl<'a> Snapshot<'a> {
    fn visit(&mut self, node: &'a Value, mut parent: Option<(&'a str, usize)>) -> Option<()> {
        let obj = node.as_object()?;
        if let Some(key) = obj.get("HardwareId") {
            let id = key.as_str()?;
            if !self.seen.insert(id) || self.seen.len() > 2048 {
                return None;
            }
            parent = if let Some(d) = hardware(id, node["Text"].as_str().unwrap_or_default()) {
                self.devices.push(d);
                Some((id, self.devices.len() - 1))
            } else if let Some(("/motherboard", i)) = parent
                && id.starts_with("/lpc/")
            {
                Some((id, i))
            } else {
                None
            };
        }
        if let Some((id, i)) = parent
            && let Some(kind @ ("Fan" | "Control")) = node["Type"].as_str()
        {
            let sensor = node["SensorId"].as_str()?;
            let suffix = sensor.strip_prefix(id)?.strip_prefix('/')?;
            let (ty, slot) = suffix.split_once('/')?;
            if !ty.eq_ignore_ascii_case(kind)
                || !index(slot)
                || !self.seen.insert(sensor)
                || self.seen.len() > 2048
            {
                return None;
            }
            let d = &mut self.devices[i];
            if kind == "Control" {
                d.control_sensors += 1;
            } else {
                let rpm = node["RawValue"]
                    .as_str()
                    .and_then(|s| s.strip_suffix(" RPM"))
                    .and_then(|s| s.parse().ok())
                    .filter(|n| *n <= readings::MAX_RPM);
                d.rpm.push(rpm);
                // Indices LHM 0.9.6 du Kraken, indépendants du nom et de l’ordre des sondes.
                if d.kind == "aio" {
                    d.lhm_rpm_roles.push(match (d.family, slot) {
                        ("kraken" | "kraken_x3", "0") => Some("pump"),
                        ("kraken", "1") => Some("fans"),
                        _ => None,
                    });
                }
            }
        }
        if let Some(children) = obj.get("Children") {
            for child in children.as_array()? {
                self.visit(child, parent)?;
            }
        }
        Some(())
    }
}

pub(crate) fn snapshot(input: impl Read) -> Result<Value, String> {
    const INVALID: &str = "Invalid LibreHardwareMonitor snapshot.";
    let mut bytes = Vec::new();
    input
        .take(PROFILE_MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > PROFILE_MAX {
        return Err(INVALID.into());
    }
    let tree: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
        .map_err(|_| INVALID)?;
    let mut snapshot = Snapshot::default();
    tree["Children"].as_array().ok_or(INVALID)?;
    snapshot.visit(&tree, None).ok_or(INVALID)?;
    Ok(report("lhm_snapshot", snapshot.devices, false))
}
