//! Registre SignalRGB en lecture seule, sans lecture des clés de compte ou de service.
use super::schema::*;
use super::*;
use std::io::ErrorKind;
use winreg::{
    RegKey, RegValue,
    enums::{REG_BINARY, REG_DWORD, REG_SZ},
    types::FromRegValue,
};

const UNREADABLE: &str = "Une section de réglages SignalRGB est inaccessible ou trop volumineuse.";

fn section(root: &RegKey, path: &str) -> Result<Option<RegKey>, String> {
    match root.open_subkey(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(UNREADABLE.into()),
        Ok(key) => {
            if key.query_info().map_err(|_| UNREADABLE)?.max_value_len > 512 * 1024 {
                return Err(UNREADABLE.into());
            }
            Ok(Some(key))
        }
    }
}

fn children(root: &RegKey, path: &str) -> Result<Vec<(String, RegKey)>, String> {
    let Some(parent) = section(root, path)? else {
        return Ok(Vec::new());
    };
    let mut result = Vec::new();
    for key in parent.enum_keys() {
        if result.len() == 512 {
            return Err(UNREADABLE.into());
        }
        let name = key.map_err(|_| UNREADABLE)?;
        let child = section(&parent, &name)?.ok_or(UNREADABLE)?;
        result.push((name, child));
    }
    result.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(result)
}

fn number(raw: &RegValue) -> Option<f64> {
    let n = match raw.vtype {
        REG_DWORD => f64::from(u32::from_reg_value(raw).ok()? as i32),
        REG_SZ => String::from_reg_value(raw).ok()?.parse::<f64>().ok()?,
        _ => return None,
    };
    n.is_finite().then_some(n)
}

fn flag(raw: &RegValue) -> Option<bool> {
    if raw.vtype == REG_SZ {
        match String::from_reg_value(raw)
            .ok()?
            .to_ascii_lowercase()
            .as_str()
        {
            "true" => return Some(true),
            "false" => return Some(false),
            _ => {}
        }
    }
    match number(raw)? {
        1. => Some(true),
        0. => Some(false),
        _ => None,
    }
}

fn rgb(raw: &RegValue) -> Option<[u8; 3]> {
    if raw.vtype == REG_BINARY {
        return color(&raw.bytes);
    }
    hex_rgb(&String::from_reg_value(raw).ok()?)
}

fn hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let code = hex.strip_prefix('#')?;
    let code = if code.len() == 8 {
        code.strip_prefix("ff")
            .or_else(|| code.strip_prefix("FF"))?
    } else {
        code
    };
    if code.len() != 6 || !code.bytes().all(|n| n.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(code, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub(super) fn choice(field: &str, value: &str) -> Option<Value> {
    let allowed: &[&str] = match field {
        "picture_mode" => &["HD", "SD", "Low", "Medium", "High", "Ultra", "Standard"],
        "colorType" => &["RGB", "HSV", "HSL", "Hex"],
        "lastTab" => &[
            "Lighting",
            "Settings",
            "Devices",
            "Components",
            "Information",
            "Config",
            "Configurations",
            "LEDs",
            "Layout",
            "Console",
            "General",
            "Device Settings",
            "Component Config",
            "Lighting Mode",
            "Lighting Settings",
            "Component Selection",
            "Component Configuration",
            "Device Information",
            "Device Config",
            "Device Lighting",
            "Component Settings",
            "LED Painting",
        ],
        "type" => &[
            "Graph",
            "Curve",
            "Custom",
            "Fixed",
            "Manual",
            "Linear",
            "Default",
            "Balanced",
            "Quiet",
            "Performance",
            "Silent",
            "Flat",
            "Slope",
            "Automatic",
            "Auto",
            "Constant",
            "Dynamic",
            "Exponential",
        ],
        "Locale" => {
            let pair = |s: &str| s.len() == 2 && s.bytes().all(|c| c.is_ascii_alphabetic());
            if pair(value)
                || value
                    .split_once(['-', '_'])
                    .is_some_and(|(a, b)| pair(a) && pair(b))
            {
                return Some(Value::Choice(value.into()));
            }
            return None;
        }
        _ => return None,
    };
    allowed
        .iter()
        .find(|v| v.eq_ignore_ascii_case(value))
        .map(|v| Value::Choice((*v).into()))
}

fn rect(value: &str) -> Option<Value> {
    let parts = value.strip_prefix("@Rect(")?.strip_suffix(')')?;
    let coords = parts
        .split_whitespace()
        .map(str::parse::<i32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    Some(Value::Rect(coords.try_into().ok()?))
}

// Les extensions peuvent définir leurs propres onglets. Pour ceux qui ne
// figurent pas dans le vocabulaire connu, ne garder que les correspondances.
fn tab(fields: &mut Fields, others: &mut Vec<String>, name: String) {
    if let Some(v) = choice("lastTab", &name) {
        fields.insert("lastTab".into(), v);
    } else if !name.is_empty() {
        let index = others.iter().position(|s| s == &name).unwrap_or_else(|| {
            others.push(name);
            others.len() - 1
        });
        fields.insert("anonymousTab".into(), Value::Number(index as f64));
    }
}

fn link_id(fields: &mut Fields, key: &str, ids: &[String], id: &str) {
    if let Some(index) = id_index(ids, id) {
        fields.insert(key.into(), Value::Number(index as f64));
    }
}

impl Archive {
    pub fn read(root: &RegKey, sources: &crate::profile::Sources) -> Result<Self, String> {
        let mut archive = Self {
            foreign: Some(Foreign::default()),
            ..Default::default()
        };
        archive.globals(root)?;
        archive.effects(root)?;
        archive.devices(root, sources)?;
        archive.monitoring(root)?;
        Ok(archive)
    }

    fn scale(&mut self, key: &RegKey, fields: &mut Fields) {
        #[derive(Deserialize)]
        struct Scale {
            x: f64,
            y: f64,
        }
        if let Some(scale) = self.field(key, "scale", |raw| {
            serde_json::from_str::<Scale>(&String::from_reg_value(raw).ok()?).ok()
        }) {
            fields.insert("scaleX".into(), Value::Number(scale.x));
            fields.insert("scaleY".into(), Value::Number(scale.y));
        }
    }

    fn skipped_count(&self) -> usize {
        self.skipped.values().sum()
    }

    fn devices(&mut self, root: &RegKey, sources: &crate::profile::Sources) -> Result<(), String> {
        if let Some(key) = section(root, r"lighting\endpoint")? {
            let mut fields = Fields::new();
            self.scale(&key, &mut fields);
            if !fields.is_empty() {
                self.settings.insert(r"lighting\endpoint".into(), fields);
            }
        }
        let mut endpoints = Vec::new();
        for (id, key) in children(root, r"lighting\endpoint")? {
            let before = self.skipped_count();
            let mut fields = self.fields(&key, ENDPOINT);
            self.scale(&key, &mut fields);
            let used = fields.len() - usize::from(fields.contains_key("scaleX"));
            self.foreign.get_or_insert_default().endpoints +=
                unknown(&key, used + self.skipped_count() - before)?;
            if let Some(pos) = section(&key, "position")? {
                for coord in ["x", "y"] {
                    if let Some(n) = self.field(&pos, coord, number) {
                        fields.insert(format!("position.{coord}"), Value::Number(n));
                    }
                }
            }
            self.endpoints.push(fields);
            endpoints.push(id);
        }
        let mut devices = Vec::new();
        for (id, key) in children(root, "devices")? {
            let before = self.skipped_count();
            let mut settings = self.fields(&key, DEVICE);
            let native = settings.len() + self.skipped_count() - before;
            if let Some(battery) = section(&key, "battery")?
                && let Some(v) = self.field(&battery, "trayIcon", flag)
            {
                settings.insert("battery.trayIcon".into(), Value::Flag(v));
            }
            let mut channels = BTreeMap::new();
            let before = self.skipped_count();
            for n in 1..=32 {
                if let Some(parts) = self.field(&key, &format!("Channel {n}"), |raw| {
                    channel(&String::from_reg_value(raw).ok()?, &endpoints)
                }) {
                    channels.insert(n, parts);
                }
            }
            self.foreign.get_or_insert_default().devices += unknown(
                &key,
                native + channels.len() + self.skipped_count() - before,
            )?;
            link_id(&mut settings, "endpoint", &endpoints, &id);
            self.devices.push(Device { settings, channels });
            devices.push(id);
        }
        for (name, source) in sources {
            let Some(endpoint) = id_index(&endpoints, &source.endpoint) else {
                continue;
            };
            let device = id_index(&devices, &source.device);
            if let Some(channel) = source.channel
                && device
                    .and_then(|n| self.devices[n].channels.get(&channel))
                    .is_none()
            {
                continue;
            }
            self.links.insert(
                name.clone(),
                Link {
                    endpoint,
                    device,
                    channel: source.channel,
                },
            );
        }
        let mut other_tabs = Vec::new();
        for (id, key) in children(root, r"UI\devices")? {
            let mut fields = self.fields(&key, [&["consoleOpen"], &[], &[]]);
            if let Some(name) = self.field(&key, "lastTab", |v| String::from_reg_value(v).ok()) {
                tab(&mut fields, &mut other_tabs, name);
            }
            link_id(&mut fields, "device", &devices, &id);
            self.device_views.push(fields);
        }
        for (id, key) in children(root, r"UI\Layouts")? {
            let mut fields = self.fields(&key, LAYOUT_VIEW);
            link_id(&mut fields, "endpoint", &endpoints, &id);
            self.layout_views.push(fields);
        }
        Ok(())
    }

    fn monitoring(&mut self, root: &RegKey) -> Result<(), String> {
        let mut curves = Vec::new();
        for (id, key) in children(root, r"Monitoring\Curves")? {
            let settings = self.fields(&key, CURVE);
            let points = self.field(&key, "points", |v| points(&String::from_reg_value(v).ok()?));
            curves.push((id, key.get_value::<String, _>("name").ok()));
            self.curves.push(Curve { settings, points });
        }
        for (_, key) in children(root, r"Monitoring\Fans")? {
            let mut settings = self.fields(&key, FAN);
            let curve = self.field(&key, "fanCurve", |v| {
                let name = String::from_reg_value(v).ok()?;
                let mut matched = curves.iter().enumerate().filter(|(_, (id, label))| {
                    id.eq_ignore_ascii_case(&name)
                        || label
                            .as_ref()
                            .is_some_and(|s| s.eq_ignore_ascii_case(&name))
                });
                let (idx, _) = matched.next()?;
                matched.next().is_none().then_some(idx)
            });
            if let Some(slot) = self.field(&key, "tempSensor", |v| {
                String::from_reg_value(v)
                    .ok()?
                    .rsplit_once('#')?
                    .1
                    .parse::<u16>()
                    .ok()
            }) {
                settings.insert("sensorSlot".into(), Value::Number(f64::from(slot)));
            }
            self.fans.push(Fan { settings, curve });
        }
        Ok(())
    }

    fn field<T>(
        &mut self,
        key: &RegKey,
        name: &str,
        parse: impl FnOnce(&RegValue) -> Option<T>,
    ) -> Option<T> {
        let result = match key.get_raw_value(name) {
            Err(e) if e.kind() == ErrorKind::NotFound => return None,
            Ok(raw) => parse(&raw),
            Err(_) => None,
        };
        if result.is_none() {
            *self.skipped.entry(name.into()).or_default() += 1;
        }
        result
    }

    fn fields(&mut self, key: &RegKey, [flags, numbers, choices]: FieldGroup) -> Fields {
        let mut fields = Fields::new();
        for &name in flags {
            if let Some(v) = self.field(key, name, flag) {
                fields.insert(name.into(), Value::Flag(v));
            }
        }
        for &name in numbers {
            if let Some(v) = self.field(key, name, number) {
                fields.insert(name.into(), Value::Number(v));
            }
        }
        for &name in choices {
            if let Some(v) = self.field(key, name, |raw| {
                choice(name, &String::from_reg_value(raw).ok()?)
            }) {
                fields.insert(name.into(), v);
            }
        }
        fields
    }

    fn globals(&mut self, root: &RegKey) -> Result<(), String> {
        for &(path, flags, numbers, choices) in GLOBALS {
            if path == "app" {
                let options = self.fields(root, [flags, numbers, choices]);
                if !options.is_empty() {
                    self.settings.insert(path.into(), options);
                }
                continue;
            }
            let Some(key) = section(root, path)? else {
                continue;
            };
            let mut fields = self.fields(&key, [flags, numbers, choices]);
            if path == "layouts" {
                self.layout_named = key
                    .get_value::<String, _>("currentProfile")
                    .is_ok_and(|s| !s.is_empty());
            }
            if path == "window"
                && let Some(v) =
                    self.field(&key, "geometry", |v| rect(&String::from_reg_value(v).ok()?))
            {
                fields.insert("geometry".into(), v);
            }
            if path == r"UI\ColorMenu"
                && let Some(colors) = self.field(&key, "recentColors", |v| {
                    let values = Vec::<String>::from_reg_value(v).ok()?;
                    if values.len() > 128 {
                        return None;
                    }
                    values
                        .iter()
                        .filter(|s| !s.is_empty())
                        .map(|s| hex_rgb(s))
                        .collect::<Option<Vec<_>>>()
                })
            {
                for (i, c) in colors.into_iter().enumerate() {
                    fields.insert(format!("recentColor{i}"), Value::Color(c));
                }
            }
            if !fields.is_empty() {
                self.settings.insert(path.into(), fields);
            }
        }
        Ok(())
    }

    fn effects(&mut self, root: &RegKey) -> Result<(), String> {
        let selected = section(root, r"effects\selected")?;
        let reference = |field: &str| selected.as_ref()?.get_value::<String, _>(field).ok();
        let active = reference("id");
        let previous = reference("previous");
        for (id, key) in children(root, "effects")? {
            if id.eq_ignore_ascii_case("selected") {
                continue;
            }
            let before = self.skipped_count();
            let mut settings = self.fields(&key, EFFECT);
            for &name in EFFECT_COLORS {
                if let Some(c) = self.field(&key, name, rgb) {
                    settings.insert(name.into(), Value::Color(c));
                }
            }
            let favorite = self.field(&key, "isFavorite", flag);
            let color = self.field(&key, "color", rgb);
            let corrections = ["brightness", "saturation", "contrast", "boost"].map(|name| {
                self.field(&key, name, |v| {
                    let n = number(v)?;
                    (n.fract() == 0. && (-32768.0..=32767.).contains(&n)).then_some(n as i16)
                })
            });
            let imported = settings.len()
                + usize::from(color.is_some())
                + usize::from(favorite.is_some())
                + corrections.iter().flatten().count();
            let known = imported + self.skipped_count() - before;
            self.foreign.get_or_insert_default().effects += unknown(&key, known)?;
            let selected = active.as_ref().is_some_and(|s| s.eq_ignore_ascii_case(&id));
            let previous = previous
                .as_ref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&id));
            let kind = Kind::identify(&id);
            if selected || previous || kind != Kind::Other || imported != 0 {
                self.effects.push(Effect {
                    selected,
                    previous,
                    favorite,
                    kind,
                    color,
                    corrections,
                    settings,
                });
            }
        }
        Ok(())
    }
}

// Ne pas énumérer les valeurs étrangères : seul le nombre nous intéresse.
fn unknown(key: &RegKey, accounted: usize) -> Result<usize, String> {
    let count = key.query_info().map_err(|_| UNREADABLE)?.values as usize;
    Ok(count.saturating_sub(accounted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::types::ToRegValue;

    #[test]
    fn preserves_tab_associations_without_persisting_custom_labels() {
        let mut others = vec![];
        let values = ["private", "different", "private", "Lighting"].map(|name| {
            let mut fields = Fields::new();
            tab(&mut fields, &mut others, name.into());
            serde_json::to_value(fields).unwrap()
        });
        assert_eq!(values[0], values[2]);
        assert_ne!(values[0], values[1]);
        assert_eq!(values[3]["lastTab"], "Lighting");
        assert!(!serde_json::to_string(&values).unwrap().contains("private"));
    }

    #[test]
    fn filters_free_text_and_invalid_colors_without_copying_values() {
        assert_eq!(rgb(&"#ff102030".to_reg_value()), Some([16, 32, 48]));
        assert_eq!(rgb(&"#00ffaa".to_reg_value()), Some([0, 255, 170]));
        for bad in ["#00102030", "112233", "#12xx89", "private marker"] {
            assert_eq!(rgb(&bad.to_reg_value()), None);
        }
        assert!(choice("Locale", "fr_CA").is_some());
        assert!(choice("Locale", "custom account name").is_none());
        assert!(choice("type", "sk-97687").is_none());
        assert!(choice("unknown", "HD").is_none());
        assert!(number(&"NaN".to_reg_value()).is_none());
        assert!(number(&"inf".to_reg_value()).is_none());
        assert_eq!(flag(&"false".to_reg_value()), Some(false));
        assert_eq!(flag(&1u32.to_reg_value()), Some(true));
        assert_eq!(flag(&2u32.to_reg_value()), None);
    }
}
