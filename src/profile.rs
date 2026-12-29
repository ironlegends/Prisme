//! Import en lecture seule du profil local de SignalRGB.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
};

pub(crate) const ROOT: &str = r"Software\WhirlwindFX\SignalRgb";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub fps: u32,
    pub display: u32,
    pub brightness: u8,
    pub smoothing: u8,
    pub blur: u8,
    pub zones: BTreeMap<String, Zone>,
    pub warnings: Vec<String>,
}

impl Profile {
    /// Only Prisme's known zone types and supported channel geometry can be restored.
    pub(crate) fn portable(&self) -> bool {
        self.warnings.is_empty()
            && (1..=240).contains(&self.fps)
            && self.display < 16
            && self.brightness <= 100
            && self.smoothing <= 100
            && self.blur <= 20
            && self.zones.iter().all(|(key, z)| {
                let count = match key.as_str() {
                    "keyboard" | "pad" | "base" | "board12v" | "gpu" => 0,
                    "argb1" | "argb2" | "argb3" | "argb4" | "argb5" | "argb6" | "board1"
                    | "board2" | "board3" => 40,
                    "ram89" | "ram91" => 10,
                    _ => return false,
                };
                z.count == count && z.valid()
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub degrees: f32,
    pub enabled: bool,
    pub count: usize,
}

pub(crate) fn valid_transform(position: [f32; 3], scale: [f32; 2]) -> bool {
    scale.iter().all(|v| (0.001..=1000.).contains(v))
        && position.iter().all(|v| (-10000.0..=10000.0).contains(v))
}

impl Zone {
    pub(crate) fn valid(&self) -> bool {
        valid_transform([self.x, self.y, self.degrees], [self.sx, self.sy])
    }

    pub fn sample(&self, point: [u16; 2], size: [u16; 2]) -> [f32; 2] {
        let [w, h] = size.map(f32::from);
        let [u, v] = point.map(f32::from);
        let (dx, dy) = ((u + 0.5 - w / 2.) * self.sx, (v + 0.5 - h / 2.) * self.sy);
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let x = self.x + w * self.sx / 2. + dx * cos - dy * sin;
        let y = self.y + h * self.sy / 2. + dx * sin + dy * cos;
        [(x / 320.).clamp(0., 1.), (y / 200.).clamp(0., 1.)]
    }
}

// Déduit des positions centrées des périphériques sans échelle enregistrée.
fn default_scale([w, h]: [u16; 2]) -> f32 {
    40f32.min(272. / f32::from(w)).min(170. / f32::from(h))
}

fn endpoint(model: &str, suffix: &str) -> String {
    format!("{model}:{}", suffix.replace('&', "-"))
}

#[link(name = "cfgmgr32")]
unsafe extern "system" {
    fn CM_Locate_DevNodeW(node: *mut u32, id: *mut u16, flags: u32) -> u32;
}

fn active_parent(model: &str) -> Option<String> {
    let (vid, pid) = model.split_once(':')?;
    let parent = format!(r"USB\VID_{vid}&PID_{pid}");
    let instances = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(format!(r"SYSTEM\CurrentControlSet\Enum\{parent}"))
        .ok()?;
    let mut found = None;
    for name in instances.enum_keys() {
        let name = name.ok()?;
        let mut id: Vec<u16> = format!(r"{parent}\{name}")
            .encode_utf16()
            .chain([0])
            .collect();
        let mut node = 0;
        // SAFETY: chaîne UTF-16 terminée par zéro et tampon de sortie valides.
        // Le mode NORMAL (0) exclut les anciennes instances débranchées.
        if unsafe { CM_Locate_DevNodeW(&mut node, id.as_mut_ptr(), 0) } == 0 {
            if found.is_some() {
                return None;
            }
            found = Some(endpoint(model, &name));
        }
    }
    found
}

#[derive(Deserialize)]
struct Scale {
    x: f32,
    y: f32,
}

fn enabled(key: &RegKey) -> Option<bool> {
    match key.get_value::<u32, _>("enabled") {
        Ok(0) => Some(false),
        Ok(1) => Some(true),
        Ok(_) => None,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Some(true),
        Err(_) => match key
            .get_value::<String, _>("enabled")
            .ok()?
            .to_ascii_lowercase()
            .as_str()
        {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
    }
}

fn read_zone(endpoints: &RegKey, id: &str, size: [u16; 2], count: usize) -> Option<Zone> {
    let key = endpoints.open_subkey(id).ok()?;
    let position = match key.open_subkey("position") {
        Ok(pos) => Some(pos),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    let coordinate = |name: &str| {
        let pos = position.as_ref().unwrap_or(&key);
        pos.get_value::<u32, _>(name)
            .ok()
            .map(|n| n as i32 as f32)
            .or_else(|| pos.get_value::<String, _>(name).ok()?.parse::<f32>().ok())
    };
    let scale = match key.get_value::<String, _>("scale") {
        Ok(raw) => serde_json::from_str::<Scale>(&raw).ok()?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let s = default_scale(size);
            Scale { x: s, y: s }
        }
        _ => return None,
    };
    let zone = Zone {
        x: coordinate("x")?,
        y: coordinate("y")?,
        sx: scale.x,
        sy: scale.y,
        degrees: setting(Some(&key), "rotation", 0, -10000, 10000).ok()? as f32,
        enabled: enabled(&key)?,
        count,
    };
    zone.valid().then_some(zone)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Strip {
    component_id: String,
    width: Option<u16>,
    height: Option<u16>,
    led_count: usize,
    led_coordinates: Vec<[u16; 2]>,
    led_mapping: Vec<usize>,
}

pub(crate) fn reversed_strip(coordinates: &[[u16; 2]], mapping: &[usize]) -> Option<bool> {
    if coordinates.len() != 40 || mapping.len() != 40 {
        return None;
    }
    let reversed_coordinates = coordinates
        .iter()
        .copied()
        .eq((0..40).rev().map(|i| [i, 0]));
    let reversed_mapping = mapping.iter().copied().eq((0..40).rev());
    if (!reversed_coordinates && !coordinates.iter().copied().eq((0..40).map(|i| [i, 0])))
        || (!reversed_mapping && !mapping.iter().copied().eq(0..40))
    {
        return None;
    }
    Some(reversed_coordinates ^ reversed_mapping)
}

fn strip(json: &str) -> Option<(String, bool)> {
    let [strip]: [Strip; 1] = serde_json::from_str(json).ok()?;
    if strip.led_count != 40
        || strip.width.is_some_and(|n| n != 40)
        || strip.height.is_some_and(|n| n != 1)
        || !valid_component(&strip.component_id)
    {
        return None;
    }
    Some((
        strip.component_id,
        reversed_strip(&strip.led_coordinates, &strip.led_mapping)?,
    ))
}

pub(crate) fn valid_component(id: &str) -> bool {
    !matches!(id, "" | "." | "..")
        && id.len() <= 255
        && !id.contains(['/', '\\'])
        && !id.contains(char::is_control)
}

// Références éphémères. Seuls les indices correspondants entrent dans la copie.
pub(crate) struct Source {
    pub device: String,
    pub endpoint: String,
    pub channel: Option<u8>,
}
pub(crate) type Sources = BTreeMap<String, Source>;

fn setting(
    key: Option<&RegKey>,
    name: &str,
    default: i32,
    min: i32,
    max: i32,
) -> Result<i32, String> {
    let Some(key) = key else { return Ok(default) };
    let bad = || format!("Valeur SignalRGB incompatible ({name}).");
    let n = match key.get_value::<u32, _>(name) {
        Ok(v) => v as i32,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(default),
        Err(_) => key
            .get_value::<String, _>(name)
            .ok()
            .and_then(|s| s.parse::<i32>().ok())
            .ok_or_else(bad)?,
    };
    (min..=max).contains(&n).then_some(n).ok_or_else(bad)
}

/// With no imported source at all, offer only fixed-layout USB models.
/// A header, memory slot or graphics card needs a verified mapping.
pub fn standalone(inventory: &[crate::hardware::Endpoint]) -> Profile {
    use crate::{
        hardware,
        usb::{Device, size},
    };
    let mut profile = Profile {
        fps: 20,
        display: 0,
        brightness: 100,
        smoothing: 50,
        blur: 4,
        zones: Default::default(),
        warnings: vec![],
    };
    let devices = [
        (Device::Keyboard, [36., 50.], 9.),
        (Device::Pad, [22., 117.], 23.),
        (Device::Base, [257., 70.], 9.),
    ];
    let detected = devices
        .iter()
        .filter(|(d, _, _)| hardware::eligible(inventory, *d))
        .collect::<Vec<_>>();
    for &&(device, position, scale) in &detected {
        let [w, h] = size(device, 0);
        let ([x, y], s) = if detected.len() == 1 {
            let s = default_scale([w, h]);
            (
                [
                    (320. - f32::from(w) * s) / 2.,
                    (200. - f32::from(h) * s) / 2.,
                ],
                s,
            )
        } else {
            (position, scale)
        };
        profile.zones.insert(
            hardware::keys(device)[0].into(),
            Zone {
                x,
                y,
                sx: s,
                sy: s,
                degrees: 0.,
                enabled: true,
                count: 0,
            },
        );
    }
    profile
}
pub fn load(inventory: &[crate::hardware::Endpoint]) -> Result<Profile, String> {
    let copy = crate::signal_import::saved()?;
    match RegKey::predef(HKEY_CURRENT_USER).open_subkey(ROOT) {
        Ok(root) => {
            let live = installed_at(&root)?;
            Ok(match copy {
                Some(s) => s.checked_profile(&live),
                None => live,
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut p = match copy {
                Some(s) => s.profile,
                None => match crate::backup::Backup::read() {
                    Ok(backup) => backup.profile,
                    Err(reason) if reason == crate::backup::MISSING => {
                        return Ok(standalone(inventory));
                    }
                    Err(reason) => return Err(reason),
                },
            };
            p.warnings.push("Profil de secours local chargé.".into());
            Ok(p)
        }
        Err(_) => Err("Profil SignalRGB inaccessible.".into()),
    }
}
pub fn installed() -> Result<Profile, String> {
    match RegKey::predef(HKEY_CURRENT_USER).open_subkey(ROOT) {
        Ok(root) => installed_at(&root),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(standalone(&crate::hardware::inventory()?))
        }
        Err(_) => Err("Profil SignalRGB inaccessible.".into()),
    }
}
const SCREEN_NAMES: [&str; 2] = ["Screen Ambience.html", "Screen Ambiance.html"];

pub(crate) fn screen_effect(name: &str) -> Option<usize> {
    SCREEN_NAMES
        .iter()
        .position(|n| n.eq_ignore_ascii_case(name))
}

pub(crate) fn installed_at(root: &RegKey) -> Result<Profile, String> {
    installed_with_sources(root).map(|(profile, _)| profile)
}
pub(crate) fn installed_with_sources(root: &RegKey) -> Result<(Profile, Sources), String> {
    let open = |path: &str| {
        root.open_subkey(path)
            .map_err(|_| format!("Section SignalRGB inaccessible ({path})."))
    };
    let video = open("video")?;
    let layouts = open("layouts")?;
    let selected = root
        .open_subkey(r"effects\selected")
        .ok()
        .and_then(|s| s.get_value::<String, _>("id").ok())
        .and_then(|s| screen_effect(&s));
    let first = selected.unwrap_or(0);
    let mut effect = None;
    for idx in [first, 1 - first] {
        match root.open_subkey(format!(r"effects\{}", SCREEN_NAMES[idx])) {
            Ok(key) => {
                effect = Some((idx, key));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err("Réglages de l’ambiance écran inaccessibles.".into()),
        }
    }
    let matched = selected.is_some() && selected == effect.as_ref().map(|(idx, _)| *idx);
    let effect = effect.map(|(_, key)| key);
    let endpoints = open(r"lighting\endpoint")?;
    let mut profile = Profile {
        fps: setting(Some(&video), "framerate", 20, 1, 240)? as u32,
        display: setting(Some(&video), "display", 0, 0, 15)? as u32,
        brightness: setting(Some(&layouts), "brightness", 100, 0, 100)? as u8,
        smoothing: setting(effect.as_ref(), "motion_smoothing", 50, 0, 100)? as u8,
        blur: setting(effect.as_ref(), "blur_amount", 4, 0, 20)? as u8,
        zones: BTreeMap::new(),
        warnings: vec![],
    };
    if !matched
        || effect
            .as_ref()
            .and_then(|k| k.get_value::<String, _>("picture_mode").ok())
            .as_deref()
            != Some("HD")
    {
        profile
            .warnings
            .push("Effet différent de Screen Ambience HD. Prisme conserve le mode HD.".into());
    }
    for name in ["boost", "brightness", "saturation", "contrast"] {
        if setting(effect.as_ref(), name, 0, i32::MIN, i32::MAX).ok() != Some(0) {
            profile.warnings.push(format!(
                "Correction de couleur non prise en charge ({name})."
            ));
        }
    }
    if !layouts
        .get_value::<String, _>("currentProfile")
        .unwrap_or_default()
        .is_empty()
    {
        profile
            .warnings
            .push("Profil nommé détecté. Seules les positions locales sont importées.".into());
    }
    let mut sources = Sources::new();
    let mut add = |name: &str, source: Option<(Source, bool)>, size, count| {
        let known = source.as_ref().is_some_and(|(s,_)| {
            !matches!(endpoints.open_subkey(&s.endpoint),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
        });
        let matched = source.and_then(|(source, reverse)| {
            let mut zone = read_zone(&endpoints, &source.endpoint, size, count)?;
            if reverse {
                // Une seule ligne de LED. Une demi-rotation inverse l’axe sans déplacer le centre.
                zone.degrees = (zone.degrees + 180.).rem_euclid(360.);
            }
            match root.open_subkey(format!(r"devices\{}", source.device)) {
                Ok(dev) => zone.enabled &= enabled(&dev)?,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return None,
            }
            sources.insert(name.into(), source);
            Some(zone)
        });
        if let Some(zone) = matched {
            profile.zones.insert(name.into(), zone);
        } else if known {
            profile
                .warnings
                .push(format!("{name} — zone absente, ambiguë ou incompatible."));
        }
    };
    let simple = |id: String| {
        (
            Source {
                endpoint: id.clone(),
                device: id,
                channel: None,
            },
            false,
        )
    };
    for (key, model, size) in [
        ("keyboard", "1532:0293", [23, 6]),
        ("pad", "1532:0c02", [8, 3]),
        ("base", "1532:0f08", [5, 6]),
    ] {
        add(key, active_parent(model).map(simple), size, 0);
    }
    for (prefix, model, n) in [("argb", "1532:0f1f", 6), ("board", "26ce:01a2", 3)] {
        let parent = active_parent(model);
        let device = parent
            .as_ref()
            .and_then(|id| root.open_subkey(format!(r"devices\{id}")).ok());
        for ch in 1..=n {
            let source = device.as_ref().and_then(|dev| {
                let raw = dev.get_value::<String, _>(format!("Channel {ch}")).ok()?;
                let (endpoint, reversed) = strip(&raw)?;
                Some((
                    Source {
                        device: parent.clone()?,
                        endpoint,
                        channel: Some(ch),
                    },
                    reversed,
                ))
            });
            add(&format!("{prefix}{ch}"), source, [40, 1], 40);
        }
        if prefix == "board" {
            add(
                "board12v",
                parent.map(|id| {
                    (
                        Source {
                            endpoint: format!("{id}:12v RGB Header 1"),
                            device: id,
                            channel: None,
                        },
                        false,
                    )
                }),
                [3, 3],
                0,
            );
        }
    }
    for slot in [89, 91] {
        add(
            &format!("ram{slot}"),
            Some(simple(format!("I2CBUS:{slot}"))),
            [2, 10],
            10,
        );
    }
    add(
        "gpu",
        Some(simple("NVIDIA GeForce RTX 3080".into())),
        [5, 2],
        0,
    );
    Ok((profile, sources))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standalone_uses_only_unique_fixed_geometry_and_never_guesses_header_wiring() {
        let ep = |model: &str, interface, usage, feature, output| crate::hardware::Endpoint {
            model: model.into(),
            interface,
            page: 1,
            usage,
            feature,
            output,
        };
        let keys = ep("1532:0293", 2, 2, 91, 0);
        let pad = ep("1532:0c02", 0, 2, 91, 0);
        let base = ep("1532:0f08", 0, 2, 91, 0);
        let board = ep("26ce:01a2", 0, 0, 0, 65);
        let p = standalone(&[keys.clone(), pad.clone(), base, board.clone()]);
        assert!(p.portable());
        assert_eq!(
            p.zones.keys().map(String::as_str).collect::<Vec<_>>(),
            ["base", "keyboard", "pad"]
        );
        assert!(
            p.zones
                .values()
                .all(|z| z.enabled && z.count == 0 && z.sx > 0. && z.sy > 0.)
        );
        let only = standalone(std::slice::from_ref(&keys));
        assert_eq!(crate::engine::Layout::new(&only).count(), 112);
        let invalid = ep("1532:0293", 2, 2, 42, 0);
        assert!(standalone(&[keys.clone(), keys, board]).zones.is_empty());
        assert!(standalone(&[invalid]).zones.is_empty());
        assert!(standalone(&[]).zones.is_empty());
    }
    #[test]
    fn screen_aliases_are_exact_names_only() {
        assert_eq!(screen_effect("sCREEN aMBIANCE.HTML"), Some(1));
        assert_eq!(screen_effect("Screen Ambience.html"), Some(0));
        assert_eq!(screen_effect("custom/Screen Ambience.html"), None);
        assert_eq!(screen_effect("Other.html"), None);
    }
    #[test]
    fn center_and_rotation() {
        let mut zone = Zone {
            x: -46.,
            y: 60.,
            sx: 2.425,
            sy: 7.,
            degrees: 90.,
            enabled: true,
            count: 40,
        };
        let [x, y] = zone.sample([0, 0], [40, 1]);
        assert!((x * 320. - 2.5).abs() < 0.001);
        assert!((y * 200. - 16.2125).abs() < 0.001);
        zone.degrees = 0.;
        assert_eq!(zone.sample([0, 0], [40, 1])[0], 0.);
    }
    #[test]
    fn implicit_scale_centers_known_layouts() {
        assert_eq!(default_scale([40, 1]), 6.8);
        assert_eq!(default_scale([3, 3]), 40.);
        assert!((default_scale([5, 6]) * 6. - 170.).abs() < 0.001);
    }
    #[test]
    fn usb_parent_maps_to_endpoint() {
        assert_eq!(endpoint("1532:0293", "5&abc&0&3"), "1532:0293:5-abc-0-3");
    }
    #[test]
    fn strip_requires_supported_wiring() {
        let mut component = serde_json::json!([{
            "ComponentId": "test",
            "LedCount": 40,
            "LedCoordinates": (0..40).map(|x| [x, 0]).collect::<Vec<_>>(),
            "LedMapping": (0..40).collect::<Vec<_>>()
        }]);
        assert_eq!(strip(&component.to_string()), Some(("test".into(), false)));
        for unsafe_id in ["", "a\0b", "a\\b", "a/b", "..", "a\nb"] {
            component[0]["ComponentId"] = unsafe_id.into();
            assert_eq!(strip(&component.to_string()), None);
        }
        component[0]["ComponentId"] = "test".into();
        component[0]["LedMapping"].as_array_mut().unwrap().reverse();
        assert_eq!(strip(&component.to_string()), Some(("test".into(), true)));
        component[0]["LedCoordinates"]
            .as_array_mut()
            .unwrap()
            .reverse();
        assert_eq!(strip(&component.to_string()), Some(("test".into(), false)));
        component[0]["LedMapping"][0] = 38.into();
        assert_eq!(strip(&component.to_string()), None);
    }
}
