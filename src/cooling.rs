//! Lecture des profils de ventilation, format 289. Les exports restent hors de l’inventaire.
pub(crate) mod adapter;
mod archive;
pub(crate) mod calibration;
pub(crate) mod compatibility;
pub(crate) mod readings;
pub(crate) mod replay;
pub(crate) mod transfer;
pub use archive::{Installed, import, report};
pub(crate) use archive::{dpapi, read_trials, write_trials};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
    UI::Shell::{CSIDL_LOCAL_APPDATA, SHGetFolderPathW},
};

// Clé et dossier imposés par le format lu. Aucun texte affiché ne reprend ce nom.
pub(crate) const ROOT: &str = "FanControl";
const CONFIG: &str = r"C:\Program Files (x86)\FanControl\Configurations";

const INVALID: &str = "Profil incompatible ou incomplet.";

const STALE: &str = "Le profil a changé. Actualise la liste.";

const BLOCKED: &str = "Courbe non admissible. Vérifie ses affectations.";

#[derive(Default)]
pub struct Cooling {
    pub current: String,
    pub profiles: Vec<String>,
    pub channels: Vec<Channel>,
    pub curves: Vec<Curve>,
    pub exportable: Vec<String>,
    pub settings: Value,
    pub selected: usize,
    pub live: bool,
    pub(crate) demo: bool,
    pub notice: String,
    pub(crate) archive: archive::Archive,
    pub(crate) unavailable: std::collections::BTreeSet<usize>,
    pub(crate) preferences: Value,
}

#[derive(Debug, Default, Clone)]
pub struct Channel {
    pub name: String,
    pub hidden: bool,
    pub enabled: bool,
    pub manual: bool,
    pub curve: String,
}

#[derive(Debug, Default, Clone)]
pub struct Curve {
    pub name: String,
    pub points: Vec<[f32; 2]>,
}

impl Cooling {
    pub(crate) fn example(control: &str, curve: &str) -> Self {
        // Jeux de données en mémoire, sans identifiants, chemin ou origine.
        let mut data = Self {
            demo: true,
            ..Default::default()
        };
        let mut controls = Vec::new();
        let mut curves = Vec::new();
        for (suffix, mid, max) in [("A", 45., 1800), ("B", 60., 2200)] {
            let name = format!("{curve} {suffix}");
            data.channels.push(Channel {
                name: format!("{control} {suffix}"),
                enabled: true,
                curve: name.clone(),
                ..Default::default()
            });
            data.curves.push(Curve {
                name: name.clone(),
                points: vec![[25., 20.], [55., mid], [85., 100.]],
            });
            controls.push(serde_json::json!({
                "SelectedFanCurve":{"Name":name}, "SelectedCommandStepUp":8,
                "SelectedCommandStepDown":5, "Calibration":[[0,0,false],[50,max/2,false],[100,max,false]]
            }));
            curves.push(serde_json::json!({"Name":name,"CommandMode":0}));
        }
        data.settings = serde_json::json!({(ROOT):{"Controls":controls,"FanCurves":curves}});
        data
    }

    pub fn can_export(&self, name: &str) -> bool {
        !self.demo && self.exportable.iter().any(|n| n == name)
    }

    // Diagnostic uniquement. L’écriture revérifie toutes les conditions sur
    // le profil installé, sans jamais se fier aux libellés de l’interface.
    pub(crate) fn export_reason(&self, index: usize) -> &'static str {
        if self.demo {
            return "Exemple fictif. Ni enregistrement ni export.";
        }
        let fc = &self.settings[ROOT];
        let Some(name) = fc["FanCurves"][index]["Name"].as_str() else {
            return BLOCKED;
        };
        let mut assigned = false;
        for control in fc["Controls"].as_array().into_iter().flatten() {
            if control["SelectedFanCurve"]["Name"] != name {
                continue;
            }
            assigned = true;
            let id = control["PairedFanSensor"]["Identifier"]
                .as_str()
                .unwrap_or_default();
            let sensor = association(fc, id)
                .ok()
                .flatten()
                .and_then(|(s, _)| fc["FanSensors"][s]["NickName"].as_str());
            if pump(name)
                || pump(id)
                || control["NickName"].as_str().is_some_and(pump)
                || control["Identifier"].as_str().is_some_and(pump)
                || sensor.is_some_and(pump)
            {
                return "Pompe protégée. Simulation uniquement.";
            }
        }
        if !assigned {
            "Courbe sans contrôle associé. Export désactivé."
        } else if !self.active_profile() {
            "Seul le profil actif à l’import permet un export."
        } else if fc["FanCurves"]
            .as_array()
            .is_none_or(|items| !items.iter().all(direct_graph))
        {
            "L’export exige uniquement des graphes en pourcentage."
        } else {
            BLOCKED
        }
    }

    pub fn curve_for(&self, channel: usize) -> Option<usize> {
        let ch = self.channels.get(channel)?;
        let fc = &self.settings[ROOT];
        let name = if fc.is_null() {
            ch.curve.as_str()
        } else {
            fc["Controls"][channel]["SelectedFanCurve"]["Name"].as_str()?
        };
        if name.is_empty() {
            return None;
        }
        let mut indices = (0..self.curves.len()).filter(|&i| {
            if fc.is_null() {
                self.curves[i].name == name
            } else {
                fc["FanCurves"][i]["Name"].as_str() == Some(name)
            }
        });
        let index = indices.next()?;
        indices.next().is_none().then_some(index)
    }
}

const LABEL_CHARS: usize = 128;

const MAX_SENSORS: usize = 4096;

fn short_label(text: &str) -> bool {
    text.chars().nth(LABEL_CHARS).is_none() && !text.contains(char::is_control)
}

// Les noms abrégés sont réservés à l’affichage. Les identifiants et les
// affectations sont toujours comparés sur les données intégrales.
pub(crate) fn display_label(text: &str) -> String {
    let mut chars = text.chars();
    let mut result: String = chars
        .by_ref()
        .take(LABEL_CHARS)
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    if chars.next().is_some() {
        result.pop();
        result.push('…');
    }
    result
}

// Une sonde ne peut être attribuée à la première correspondance d’une liste
// ambiguë. Les indices renvoient aux données sources, sans recopier les noms.
pub(crate) fn association(fc: &Value, id: &str) -> Result<Option<(usize, usize)>, ()> {
    if id.is_empty() || id.len() > 1024 {
        return Err(());
    }
    let sensors = fc["FanSensors"].as_array().map_or(&[][..], Vec::as_slice);
    let controls = fc["Controls"].as_array().map_or(&[][..], Vec::as_slice);
    if sensors.len() > MAX_SENSORS {
        return Err(());
    }
    let mut matches = sensors
        .iter()
        .enumerate()
        .filter(|(_, s)| s["Identifier"] == id);
    let sensor = matches.next().map(|(i, _)| i);
    if matches.next().is_some() {
        return Err(());
    }
    let mut assigned = controls
        .iter()
        .enumerate()
        .filter(|(_, c)| c["PairedFanSensor"]["Identifier"] == id);
    let Some((i, control)) = assigned.next() else {
        return Ok(None);
    };
    if assigned.next().is_some() {
        return Err(());
    }
    if let Some(key) = control["Identifier"].as_str()
        && (key.len() > 1024
            || controls
                .iter()
                .enumerate()
                .any(|(j, c)| j != i && c["Identifier"] == key))
    {
        return Err(());
    }
    // Older profiles can omit Mode. An explicit rejection always wins over a stale ID.
    let pair = &control["PairedFanSensor"];
    if let Some(mode) = pair.get("Mode") {
        match named_pair_mode(pair) {
            "none" => return Ok(None),
            "default" | "custom" => {}
            _ if matches!(mode.as_u64(), Some(1 | 2)) => {}
            _ => return Err(()),
        }
    }
    Ok(sensor.map(|s| (s, i)))
}

// V289 documents these names, but not the numeric values written to JSON.
fn named_pair_mode(pair: &Value) -> &'static str {
    match pair["Mode"].as_str() {
        Some("None") => "none",
        Some("Default") => "default",
        Some("Custom") => "custom",
        _ => "unknown",
    }
}

fn unpaired(pair: &Value) -> bool {
    match named_pair_mode(pair) {
        "none" => true,
        "unknown" => pair["Identifier"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty()),
        _ => false,
    }
}

/// Pair recorded in a V289 profile, not an attested hardware mapping.
fn saved_tach(fc: &Value, index: usize) -> Option<&str> {
    saved_pair(fc, index).map(|(_, id)| id)
}

fn saved_pair(fc: &Value, index: usize) -> Option<(usize, &str)> {
    let control = fc["Controls"].get(index)?;
    let pair = &control["PairedFanSensor"];
    let id = pair["Identifier"].as_str()?;
    let (sensor, assigned) = association(fc, id).ok()??;
    (!control["Identifier"].as_str()?.trim().is_empty()
        && !id.trim().is_empty()
        && pair.get("Mode").is_some()
        && assigned == index)
        .then_some((sensor, id))
}

fn valid_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".json") else {
        return false;
    };
    if !stem.starts_with(char::is_alphanumeric)
        || stem.ends_with([' ', '.'])
        || !stem
            .chars()
            .all(|c| c.is_alphanumeric() || " -_().+".contains(c))
    {
        return false;
    }
    let device = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    !matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !["COM", "LPT"].iter().any(|prefix| {
            device
                .strip_prefix(prefix)
                .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
        })
}

fn active(cache: &Value) -> Result<&str, String> {
    if !cache["CustomConfigFolder"]
        .as_str()
        .is_some_and(|folder| folder.eq_ignore_ascii_case(CONFIG))
    {
        return Err("Dossier des profils personnalisé ou introuvable.".into());
    }
    cache["CurrentConfigFileName"]
        .as_str()
        .filter(|s| valid_name(s))
        .ok_or(INVALID.into())
}

fn point(value: &Value) -> Option<(&str, f64)> {
    let (temp, pct) = value.as_str()?.split_once(',')?;
    let speed = pct.parse::<f64>().ok()?;
    (temp.parse::<f32>().ok()?.is_finite() && (0.0..=100.0).contains(&speed))
        .then_some((temp, speed))
}

fn graph(curve: &Value) -> Option<Curve> {
    if curve["CommandMode"] != 0 || curve["Points"].as_array()?.len() > 1024 {
        return None;
    }
    let points = curve["Points"]
        .as_array()?
        .iter()
        .map(|v| {
            let (t, s) = point(v)?;
            Some([t.parse().ok()?, s as f32])
        })
        .collect::<Option<Vec<_>>>()?;
    (points.len() >= 2).then_some(Curve {
        name: display_label(curve["Name"].as_str()?),
        points,
    })
}

// Lecture séparée du graphe en tr/min. Aucune ordonnée en tr/min ne peut
// atteindre l’éditeur ni le chemin d’export des pourcentages.
pub(crate) fn rpm_points(curve: &Value) -> Option<Vec<[f32; 2]>> {
    let raw = curve["Points"].as_array()?;
    if curve["CommandMode"] != 1 || !(2..=1024).contains(&raw.len()) {
        return None;
    }
    raw.iter()
        .map(|entry| {
            let (x, y) = entry.as_str()?.split_once(',')?;
            let temp = x.parse().ok()?;
            let speed = y.parse().ok()?;
            ((-273.0..=1000.0).contains(&temp) && (0.0..=30000.0).contains(&speed))
                .then_some([temp, speed])
        })
        .collect()
}

// L’inventaire vérifie uniquement la structure des profils secondaires.
// Le calcul des graphes et des autorisations est réservé au profil consulté.
fn profile_parts(value: &Value) -> Result<(Vec<Channel>, &[Value]), String> {
    let fc = &value[ROOT];
    let controls = fc["Controls"].as_array().ok_or(INVALID)?;
    let curves = fc["FanCurves"].as_array().ok_or(INVALID)?;
    if value["__VERSION__"] != "289"
        || controls.is_empty()
        || controls.len() > 512
        || curves.len() > 512
    {
        return Err(INVALID.into());
    }
    let mut channels = Vec::with_capacity(controls.len());
    for c in controls {
        channels.push(Channel {
            name: display_label(c["NickName"].as_str().ok_or(INVALID)?),
            hidden: c["IsHidden"].as_bool().ok_or(INVALID)?,
            enabled: c["Enable"].as_bool().ok_or(INVALID)?,
            manual: c["ManualControl"].as_bool().ok_or(INVALID)?,
            curve: display_label(c["SelectedFanCurve"]["Name"].as_str().unwrap_or_default()),
        });
    }
    Ok((channels, curves))
}

fn parse(value: &Value) -> Result<Cooling, String> {
    let (channels, curves) = profile_parts(value)?;
    let mut result = Cooling {
        settings: value.clone(),
        channels,
        ..Default::default()
    };
    for item in curves {
        // Un type sans graphe en pourcentage reste consultable, jamais éditable.
        let curve = graph(item).unwrap_or_else(|| Curve {
            name: display_label(item["Name"].as_str().unwrap_or("Courbe sans nom")),
            points: Vec::new(),
        });
        if eligible(value, &curve.name).is_some() {
            result.exportable.push(curve.name.clone());
        }
        result.curves.push(curve);
    }
    Ok(result)
}

fn pump(name: &str) -> bool {
    let s = name.to_lowercase();
    s.contains("pump") || s.contains("pompe")
}

fn visible_fan_slot(c: &Value) -> Option<(&str, &str)> {
    let id = c["Identifier"].as_str()?;
    let name = c["NickName"].as_str()?;
    if id.len() > 1024
        || !short_label(name)
        || pump(id)
        || pump(name)
        || c["IsHidden"] != false
        || c["Enable"] != true
        || c["ManualControl"] != false
    {
        return None;
    }
    id.rsplit_once("/control/")
}

// Export only the previously allowed controller/sensor paths.
fn verified_fan(fc: &Value, c: &Value) -> Option<()> {
    let (base, slot) = visible_fan_slot(c)?;
    let known = (base.starts_with("/lpc/") && matches!(slot, "0" | "3"))
        || (base.starts_with("NVApiWrapper/") && matches!(slot, "0" | "1"));
    let paired = c["PairedFanSensor"]["Identifier"].as_str()?;
    if !known || paired != format!("{base}/fan/{slot}") {
        return None;
    }
    let (sensor, _) = association(fc, paired).ok()??;
    let label = fc["FanSensors"][sensor]["NickName"].as_str()?;
    (short_label(label) && !pump(label)).then_some(())
}

pub(crate) fn graph_has_dependencies(curve: &Value) -> bool {
    [
        "FanCurves",
        "SelectedControl",
        "Function",
        "SelectedFanCurves",
        "SelectedMixFunction",
    ]
    .iter()
    .any(|key| !curve[key].is_null())
}

fn direct_graph(curve: &Value) -> bool {
    curve["Points"].is_array()
        && curve["CommandMode"] == 0
        && curve["Name"].as_str().is_some_and(short_label)
        && !graph_has_dependencies(curve)
}

fn unique_graph<'a>(fc: &'a Value, name: &str) -> Option<(usize, &'a Value)> {
    if !short_label(name) || name.trim().is_empty() {
        return None;
    }
    let key = name.trim().to_lowercase();
    let mut matches = fc["FanCurves"]
        .as_array()?
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            c["Name"]
                .as_str()
                .is_some_and(|s| s.trim().to_lowercase() == key)
        });
    let (i, c) = matches.next()?;
    (matches.next().is_none() && c["Name"] == name && c["IsHidden"] == false && direct_graph(c))
        .then_some((i, c))
}

fn eligible(value: &Value, name: &str) -> Option<(usize, Curve)> {
    if value["__VERSION__"] != "289" || pump(name) {
        return None;
    }
    let fc = &value[ROOT];
    let curves = fc["FanCurves"].as_array()?;
    // Une courbe mixte ou synchronisée peut avoir des consommateurs indirects.
    if !curves.iter().all(direct_graph) {
        return None;
    }
    let (index, curve) = unique_graph(fc, name)?;
    let displayed = graph(curve)?;
    if curve["MaximumCommand"] != 100
        || !displayed.points.windows(2).all(|w| w[0][0] < w[1][0])
        || !displayed.points.iter().any(|p| p[1] > 0. && p[1] < 100.)
    {
        return None;
    }
    let normalized = name.trim().to_lowercase();
    let mut used = false;
    for channel in fc["Controls"].as_array()? {
        if channel["SelectedFanCurve"].is_null() {
            continue;
        }
        let assigned = channel["SelectedFanCurve"]["Name"].as_str()?;
        if !short_label(assigned) {
            return None;
        }
        if assigned == name {
            verified_fan(fc, channel)?;
            used = true;
        } else if assigned.trim().to_lowercase() == normalized {
            return None;
        }
    }
    used.then_some((index, displayed))
}

pub fn preview_points(original: &[[f32; 2]], delta: u8) -> Vec<[f32; 2]> {
    if !matches!(delta, 5 | 10 | 15) {
        return original.to_vec();
    }
    original
        .iter()
        .map(|&[temp, speed]| {
            [
                temp,
                if speed > 0. {
                    (speed + f32::from(delta)).min(100.)
                } else {
                    speed
                },
            ]
        })
        .collect()
}

fn apply_points(
    value: &mut Value,
    name: &str,
    original: &[[f32; 2]],
    edited: &[[f32; 2]],
) -> Result<(), String> {
    let (index, displayed) = eligible(value, name).ok_or(BLOCKED)?;
    let curve = &mut value[ROOT]["FanCurves"][index];
    if displayed.points != original {
        return Err(STALE.into());
    }
    if original == edited {
        return Err("Aucune consigne modifiée.".into());
    }
    if edited.len() != original.len() {
        return Err(INVALID.into());
    }
    // Garder les abscisses identiques et ne diminuer aucune ordonnée protège
    // également tous les points interpolés entre deux températures.
    let mut points = curve["Points"].as_array().ok_or(INVALID)?.clone();
    let mut before = Vec::new();
    let mut after = Vec::new();
    for ((p, old), new) in points.iter_mut().zip(original).zip(edited) {
        let (temp, speed) = point(p).ok_or(INVALID)?;
        if new[0] != old[0] || !(old[1]..=100.).contains(&new[1]) || (old[1] == 0. && new[1] != 0.)
        {
            return Err("Garde les températures, les arrêts et les consignes minimales.".into());
        }
        before.push(speed);
        if new[1] != old[1] {
            *p = Value::String(format!("{temp},{}", new[1]));
        }
        // La précision du fichier peut dépasser celle du graphique affiché.
        let written = point(p).ok_or(INVALID)?.1;
        if written < speed {
            return Err(INVALID.into());
        }
        after.push(written);
    }
    let broken = if before.is_sorted() {
        !after.is_sorted()
    } else {
        before.iter().rev().is_sorted() && !after.iter().rev().is_sorted()
    };
    if broken {
        return Err("Garde le sens de variation de la courbe.".into());
    }
    curve["Points"] = Value::Array(points);
    Ok(())
}

fn checked(path: &Path, dir: bool) -> Result<(), String> {
    // Jamais le chemin : il peut contenir le nom du compte ou celui d’un autre logiciel.
    let meta = fs::symlink_metadata(path).map_err(|e| format!("Fichier inaccessible ({e})."))?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (if dir { !meta.is_dir() } else { !meta.is_file() })
    {
        return Err("Fichier ou dossier redirigé ou incompatible.".into());
    }
    Ok(())
}

fn folders(path: &Path) -> Result<(), String> {
    for dir in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        checked(dir, true)?;
    }
    Ok(())
}

fn read_json(path: &Path) -> Result<Value, String> {
    archive::json(&archive::read_text(path)?)
}

fn current() -> Result<String, String> {
    folders(Path::new(CONFIG)).map_err(|_| "Aucun profil installé.")?;
    Ok(active(&read_json(&Path::new(CONFIG).join("CACHE"))?)?.into())
}

fn snapshot() -> Result<(Cooling, Value), String> {
    let current = current()?;
    let dir = Path::new(CONFIG);
    let mut profiles = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if let Ok(name) = entry.file_name().into_string()
            && valid_name(&name)
            && checked(&entry.path(), false).is_ok()
        {
            profiles.push(name);
        }
    }
    if !profiles.contains(&current) {
        return Err("Profil introuvable.".into());
    }
    profiles.sort();
    let value = read_json(&dir.join(&current))?;
    let info = Cooling {
        profiles,
        current,
        ..parse(&value)?
    };
    Ok((info, value))
}

pub fn load() -> Result<Cooling, String> {
    import(None)
}

fn save_copy(path: &Path, value: &Value) -> Result<(), String> {
    // L’indentation répéterait les espaces pour chaque élément d’une liste
    // profondément imbriquée, y compris dans les options de modules tiers.
    let data = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let _dirs = crate::local_file::check(path, ".json").map_err(|_| INVALID)?;
    let mut file = fs::File::create_new(path).map_err(|e| format!("Copie impossible ({e})."))?;
    file.write_all(&data)
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("Copie impossible ({e})."))
}

fn export_folder() -> Result<PathBuf, String> {
    let mut path = [0u16; 260];
    let hr = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            CSIDL_LOCAL_APPDATA as i32,
            std::ptr::null_mut(),
            0,
            path.as_mut_ptr(),
        )
    };
    if hr != 0 {
        return Err("Dossier local inaccessible.".into());
    }
    let mut dir = PathBuf::from(
        String::from_utf16(&path[..path.iter().position(|&c| c == 0).ok_or(INVALID)?])
            .map_err(|_| INVALID)?,
    );
    folders(&dir)?;
    for part in ["Prisme", "Ventilation"] {
        dir.push(part);
        if let Err(e) = fs::create_dir(&dir)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(e.to_string());
        }
        checked(&dir, true)?;
    }
    Ok(dir)
}

pub fn export_points(
    expected: &Installed,
    name: &str,
    original: &[[f32; 2]],
    edited: &[[f32; 2]],
) -> Result<PathBuf, String> {
    let (info, source) = snapshot()?;
    if !expected.matches(&info.current, &source) {
        return Err(STALE.into());
    }
    let mut value = source.clone();
    apply_points(&mut value, name, original, edited)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    if current()? != expected.name || read_json(&Path::new(CONFIG).join(&info.current))? != source {
        return Err(STALE.into());
    }
    let path = export_folder()?.join(format!("Prisme-{stamp}.json"));
    save_copy(&path, &value)?;
    Ok(path)
}

#[cfg(test)]
mod tests;
