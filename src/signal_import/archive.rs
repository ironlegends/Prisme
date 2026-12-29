//! Seules les valeurs autorisées sont sérialisables. Les références vers
//! appareils, points lumineux et courbes deviennent des indices locaux.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub(crate) mod comparison;
mod conversion;
pub(crate) mod presentation;
mod registry;
mod schema;

type Fields = BTreeMap<String, Value>;

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Value {
    Flag(bool),
    Number(f64),
    Color([u8; 3]),
    Rect([i32; 4]),
    Choice(String),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Archive {
    pub effects: Vec<Effect>,
    settings: BTreeMap<String, Fields>,
    layout_named: bool,
    devices: Vec<Device>,
    endpoints: Vec<Fields>,
    device_views: Vec<Fields>,
    layout_views: Vec<Fields>,
    curves: Vec<Curve>,
    fans: Vec<Fan>,
    skipped: BTreeMap<String, usize>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    links: BTreeMap<String, Link>,
    #[serde(default)]
    foreign: Option<Foreign>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    device: Option<usize>,
    endpoint: usize,
    channel: Option<u8>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Foreign {
    pub devices: usize,
    pub endpoints: usize,
    pub effects: usize,
}

fn id_index(ids: &[String], target: &str) -> Option<usize> {
    ids.iter().position(|id| id.eq_ignore_ascii_case(target))
}

impl Foreign {
    fn counts(&self) -> impl Iterator<Item = (&str, usize)> {
        [
            ("Appareils", self.devices),
            ("points lumineux", self.endpoints),
            ("Effet", self.effects),
        ]
        .into_iter()
        .filter(|&(_, count)| count != 0)
    }
}

impl Archive {
    pub(super) fn strip_permissions(&mut self) {
        self.settings.retain(|key, _| {
            matches!(
                key.as_str(),
                "video"
                    | "layouts"
                    | r"lighting\effectTimer"
                    | r"lighting\endpoint"
                    | "UI"
                    | r"UI\ColorMenu"
                    | r"UI\Customize"
                    | r"UI\Navigation"
            )
        });
        for device in &mut self.devices {
            device.settings.remove("conflictBypass");
            device.settings.remove("battery.trayIcon");
        }
        for effect in &mut self.effects {
            effect.settings.remove("audio_reactive");
        }
        self.skipped.clear();
    }

    pub fn describe(&self, r: &mut super::Report) {
        r.presentation = self.presentation();
        let p = &r.presentation;
        for (mapped, label) in [
            (p.interval.is_some(), "Intervalle de lecture"),
            (p.grid.is_some(), "Grille de placement"),
            (p.expanded.is_some(), "Barre latérale"),
            (!p.favorites.is_empty(), "Favoris compatibles"),
        ] {
            if mapped {
                r.mapped.push(label.into());
            }
        }
        if p.locale.is_some() {
            r.retained.push("Langue".into());
        }
        let screen = self.screen();
        let has =
            |path: &str, key: &str| self.settings.get(path).is_some_and(|s| s.contains_key(key));
        let valid_control = |key, max| {
            screen.is_some_and(|s| presentation::integer(&s.settings, key, 0..=max).is_some())
        };
        for (label, present) in [
            ("Moniteur", has("video", "display")),
            ("Cadence", has("video", "framerate")),
            ("Luminosité générale", has("layouts", "brightness")),
            ("Lissage", valid_control("motion_smoothing", 100)),
            ("Flou", valid_control("blur_amount", 20)),
        ] {
            if present {
                r.mapped.push(label.into());
            } else {
                r.missing.push(format!("{label} · valeur par défaut"));
            }
        }
        if self.layout_named {
            r.warnings
                .push("Disposition nommée. Seules les positions locales sont reprises.".into());
        }
        if self
            .device_views
            .iter()
            .any(|fields| fields.contains_key("anonymousTab"))
        {
            r.retained
                .push("Onglets d’appareils non reconnus, références anonymisées".into());
        }
        if let Some(e) = self.selected().filter(|e| e.kind == Kind::Screen) {
            if !matches!(e.settings.get("picture_mode"), Some(Value::Choice(name)) if name == "HD")
            {
                r.warnings.push(
                    "Qualité d’image absente ou différente. Prisme utilise son mode HD.".into(),
                );
            }
            if e.corrections
                .iter()
                .flatten()
                .any(|v| !(-100..=100).contains(v))
            {
                r.warnings
                    .push("Correction de couleur limitée à la plage de Prisme.".into());
            }
        }
        let channels = self.devices.iter().map(|d| d.channels.len()).sum::<usize>();
        for (n, single, label) in [
            (
                self.effects.len(),
                "effet et préférences",
                "effets et préférences",
            ),
            (
                self.effects
                    .iter()
                    .filter(|e| e.favorite == Some(true))
                    .count(),
                "favori",
                "favoris",
            ),
            (self.devices.len(), "appareil", "appareils"),
            (channels, "canal de composants", "canaux de composants"),
            (self.endpoints.len(), "point lumineux", "points lumineux"),
            (
                self.device_views.len() + self.layout_views.len(),
                "vue d’appareil et de disposition",
                "vues d’appareils et de disposition",
            ),
            (
                self.curves.len(),
                "courbe de ventilation",
                "courbes de ventilation",
            ),
            (
                self.fans.len(),
                "réglage de ventilateur",
                "réglages de ventilateurs",
            ),
        ] {
            if n == 0 {
                r.missing.push(label.into());
            } else {
                let label = if n == 1 { single } else { label };
                r.retained.push(format!("{n} {label}"));
            }
        }
        for (label, paths) in [
            (
                "Préférences de lancement et d’affichage",
                &[
                    "app",
                    "window",
                    "UI",
                    r"UI\Customize",
                    r"UI\Navigation",
                    r"UI\ColorMenu",
                ][..],
            ),
            (
                "Options de suivi matériel",
                &["Monitoring", r"Monitoring\Fans"][..],
            ),
            ("Préférences des macros", &["Macroblocks"][..]),
            (
                "Minuterie et disposition",
                &["lighting", r"lighting\effectTimer", r"lighting\endpoint"][..],
            ),
            ("Préférences des contrôleurs", &["devices"][..]),
        ] {
            if paths.iter().any(|k| self.settings.contains_key(*k)) {
                r.retained.push(label.into());
            } else {
                r.missing.push(label.into());
            }
        }
        for (group, key, label) in [
            ("video", "compatibility", "Compatibilité vidéo"),
            ("layouts", "gridSize", "Grille de placement"),
            ("layouts", "autoLayoutEnabled", "Disposition automatique"),
        ] {
            if has(group, key) && !(key == "gridSize" && p.grid.is_some()) {
                r.retained.push(label.into());
            }
        }
        if !self.skipped.is_empty() {
            r.warnings.push(format!(
                "{} champs facultatifs illisibles ou incompatibles ont été écartés.",
                self.skipped
                    .values()
                    .copied()
                    .fold(0usize, usize::saturating_add)
            ));
        }
    }

    fn screen(&self) -> Option<&Effect> {
        self.selected()
            .filter(|e| e.kind == Kind::Screen)
            .or_else(|| self.effects.iter().find(|e| e.kind == Kind::Screen))
    }

    pub fn selected(&self) -> Option<&Effect> {
        self.effects.iter().find(|e| e.selected)
    }
    pub fn valid(&self, profile: &crate::profile::Profile) -> bool {
        self.effects.iter().filter(|e| e.selected).count() <= 1
            && self.effects.len() <= 512
            && self.curves.len() <= 512
            && self.fans.len() <= 512
            && self
                .curves
                .iter()
                .all(|c| c.points.as_ref().is_none_or(|pts| pts.len() <= 256))
            && self.devices.len() <= 512
            && self.endpoints.len() <= 512
            && self.device_views.len() <= 512
            && self.layout_views.len() <= 512
            && self.fields_valid()
            && self.links_valid(profile)
            && self
                .fans
                .iter()
                .all(|fan| fan.curve.is_none_or(|idx| idx < self.curves.len()))
            && self.devices.iter().all(|device| {
                device
                    .channels
                    .iter()
                    .all(|(id, parts)| (1..=32).contains(id) && parts.len() <= 64)
                    && device.channels.values().flatten().all(|c| {
                        c.endpoint.is_none_or(|idx| idx < self.endpoints.len()) && c.wiring.valid()
                    })
            })
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Effect {
    pub selected: bool,
    pub kind: Kind,
    pub color: Option<[u8; 3]>,
    pub favorite: Option<bool>,
    // Ordre des décalages de couleur : luminosité, saturation, contraste, amplification.
    pub corrections: [Option<i16>; 4],
    pub previous: bool,
    pub(super) settings: Fields,
}

#[derive(Default, PartialEq, Serialize, Deserialize, Clone, Copy)]
pub(super) enum Kind {
    Screen,
    Solid,
    SideToSide,
    Gradient,
    Breathe,
    Spectrum,
    #[default]
    Other,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Device {
    settings: Fields,
    channels: BTreeMap<u8, Vec<Component>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Component {
    endpoint: Option<usize>,
    wiring: Wiring,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Wiring {
    width: u16,
    height: u16,
    led_count: usize,
    led_coordinates: Vec<[u16; 2]>,
    led_mapping: Vec<usize>,
}

impl Wiring {
    fn strip_direction(&self) -> (&'static str, bool) {
        if crate::profile::reversed_strip(&self.led_coordinates, &self.led_mapping) == Some(true) {
            ("39 → 0", true)
        } else {
            ("0 → 39", false)
        }
    }

    fn valid(&self) -> bool {
        (1..=4096).contains(&self.led_count)
            && self.led_mapping.len() == self.led_count
            && self.led_coordinates.len() == self.led_count
            && self
                .led_coordinates
                .iter()
                .all(|p| p[0] < self.width && p[1] < self.height)
            && self.led_mapping.iter().all(|&n| n < self.led_count)
    }
}

fn channel(raw: &str, endpoints: &[String]) -> Option<Vec<Component>> {
    #[derive(Deserialize)]
    struct Input {
        #[serde(rename = "ComponentId")]
        id: String,
        #[serde(rename = "Width")]
        width: u16,
        #[serde(rename = "Height")]
        height: u16,
        #[serde(rename = "LedCount")]
        led_count: usize,
        #[serde(rename = "LedCoordinates")]
        led_coordinates: Vec<[u16; 2]>,
        #[serde(rename = "LedMapping")]
        led_mapping: Vec<usize>,
    }
    let parts: Vec<Input> = serde_json::from_str(raw).ok()?;
    if parts.len() > 64 {
        return None;
    }
    parts
        .into_iter()
        .map(|part| {
            let wiring = Wiring {
                width: part.width,
                height: part.height,
                led_count: part.led_count,
                led_coordinates: part.led_coordinates,
                led_mapping: part.led_mapping,
            };
            if !wiring.valid() || !crate::profile::valid_component(&part.id) {
                return None;
            }
            Some(Component {
                endpoint: id_index(endpoints, &part.id),
                wiring,
            })
        })
        .collect()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Curve {
    settings: Fields,
    points: Option<Vec<Point>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fan {
    settings: Fields,
    curve: Option<usize>,
}

fn color(bytes: &[u8]) -> Option<[u8; 3]> {
    // QSettings place parfois le marqueur @Variant et les octets de QColor
    // dans un REG_BINARY en UTF-16LE. Décoder uniquement ce format fixe.
    if bytes.len() != 50 || bytes.as_chunks::<2>().0.iter().any(|pair| pair[1] != 0) {
        return None;
    }
    let payload: [u8; 25] = std::array::from_fn(|i| bytes[2 * i]);
    if !payload.starts_with(b"@Variant(\0\0\0C")
        || payload[14..16] != [255, 255]
        || !payload.ends_with(b"\0\0)")
    {
        return None;
    }
    let [a, b, c] = [16, 18, 20].map(|i| u16::from_be_bytes([payload[i], payload[i + 1]]));
    let normalized = |n: u16| f64::from(n) / 65535.;
    let channel = |v: f64| (v * 255.).round() as u8;
    if payload[13] == 1 {
        return Some([a, b, c].map(|v| channel(normalized(v))));
    }
    if !matches!(payload[13], 2 | 4) || (a > 36000 && !(a == u16::MAX && b == 0)) {
        return None;
    }
    let h = f64::from(a) / 6000.;
    let [s, v] = [b, c].map(normalized);
    let (chroma, base) = if payload[13] == 2 {
        (s * v, v * (1. - s))
    } else {
        let width = s * (1. - (2. * v - 1.).abs());
        (width, v - width / 2.)
    };
    Some([0., 4., 2.].map(|offset| {
        let weight = (((h + offset) % 6. - 3.).abs() - 1.).clamp(0., 1.);
        channel(base + chroma * weight)
    }))
}

#[derive(Default, Deserialize, Serialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Point {
    temp: f32,
    speed: f32,
    exponent: f32,
}

fn points(raw: &str) -> Option<Vec<Point>> {
    let json = raw
        .strip_prefix("@ByteArray(")
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(raw);
    let points: Vec<Point> = serde_json::from_str(json).ok()?;
    ((1..=256).contains(&points.len())
        && points.iter().all(|p| {
            [p.temp, p.speed, p.exponent]
                .into_iter()
                .all(f32::is_finite)
        }))
    .then_some(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "compare categories with the reference PC registry without saving data"]
    fn installed_settings_are_accounted_for() -> Result<(), String> {
        let current = crate::signal_import::read_current()?;
        let saved = &current.archive;
        let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(crate::profile::ROOT)
            .map_err(|_| "Profil absent")?;
        for (path, n) in [
            ("devices", saved.devices.len()),
            (r"lighting\endpoint", saved.endpoints.len()),
            (r"Monitoring\Fans", saved.fans.len()),
            (r"Monitoring\Curves", saved.curves.len()),
            (r"UI\devices", saved.device_views.len()),
            (r"UI\Layouts", saved.layout_views.len()),
        ] {
            let section = root.open_subkey(path).map_err(|_| "Section absente")?;
            assert!(n == section.enum_keys().count(), "{path}");
        }
        assert!(saved.effects.iter().any(|e| e.selected));
        assert!(saved.effects.iter().any(|e| e.color.is_some()));
        assert!(saved.devices.iter().any(|d| !d.channels.is_empty()));
        assert!(saved.curves.iter().all(|c| c.points.is_some()));
        assert!(saved.fans.iter().all(|f| f.curve.is_some()));
        assert!(
            saved.skipped.is_empty(),
            "Dropped fields {:?}",
            saved.skipped.keys()
        );
        Ok(())
    }

    #[test]
    fn french_inventory_distinguishes_singular_from_plural() {
        let mut data = Archive::default();
        data.effects.push(Effect {
            favorite: Some(true),
            ..Default::default()
        });
        let mut report = crate::signal_import::Report::default();
        data.describe(&mut report);
        assert!(report.retained.iter().any(|s| s == "1 favori"));
        assert!(
            report
                .retained
                .iter()
                .any(|s| s == "1 effet et préférences")
        );
        data.effects.push(Effect {
            favorite: Some(true),
            ..Default::default()
        });
        let mut report = crate::signal_import::Report::default();
        data.describe(&mut report);
        assert!(report.retained.iter().any(|s| s == "2 favoris"));
    }

    #[test]
    fn keeps_only_wiring_and_an_anonymous_endpoint_reference() {
        let raw = r#"[{"ComponentId":"Synthetic","Width":2,"Height":1,"LedCount":2,
            "LedCoordinates":[[0,0],[1,0]],"LedMapping":[1,0],
            "ImageUrl":"private marker","DeviceId":"sensitive","DisplayName":"private marker"}]"#;
        let components = channel(raw, &["other".into(), "synthetic".into()]).unwrap();
        assert_eq!(components[0].endpoint, Some(1));
        assert_eq!(components[0].wiring.led_mapping, [1, 0]);
        let serialized = serde_json::to_string(&components).unwrap();
        for word in ["Synthetic", "private", "sensitive", "ImageUrl", "DeviceId"] {
            assert!(!serialized.contains(word));
        }
        assert!(channel(&raw.replace("[1,0]", "[9,0]"), &[]).is_none());
        assert!(channel(&raw.replace("Synthetic", "bad/path"), &[]).is_none());
    }

    fn qt_color(kind: u8, values: [u16; 3]) -> Vec<u8> {
        let mut data = b"@Variant(\0\0\0C".to_vec();
        data.push(kind);
        data.extend([255, 255]);
        for n in values {
            data.extend(n.to_be_bytes());
        }
        data.extend([0, 0, b')']);
        data.into_iter().flat_map(|n| [n, 0]).collect()
    }

    #[test]
    fn reads_only_well_formed_opaque_qcolor_records() {
        let rgb = qt_color(1, [0x1111, 0x5555, 0xffff]);
        assert_eq!(color(&rgb), Some([17, 85, 255]));
        assert_eq!(
            color(&qt_color(4, [12000, 65535, 32768])),
            Some([0, 255, 0])
        );
        assert_eq!(
            color(&qt_color(2, [24000, 65535, 65535])),
            Some([0, 0, 255])
        );
        assert_eq!(color(&qt_color(2, [65535, 0, 65535])), Some([255; 3]));
        assert!(color(&qt_color(3, [1, 2, 3])).is_none());
        assert!(color(&qt_color(4, [39000, 65535, 1])).is_none());
        for index in [0, 1, 24, 28, 48] {
            let mut invalid = rgb.clone();
            invalid[index] ^= 1;
            assert!(color(&invalid).is_none());
        }
        assert!(color(&rgb[..49]).is_none());
    }

    #[test]
    fn imports_fan_curve_points_as_numbers_only() {
        let encoded = r#"@ByteArray([{"speed":30,"temp":50,"exponent":1.25}])"#;
        assert_eq!(
            points(encoded),
            Some(vec![Point {
                temp: 50.,
                speed: 30.,
                exponent: 1.25
            }])
        );
        assert!(points(&encoded.replace("30", "1e99")).is_none());
        assert!(points(&encoded.replace("30", r#"30,"private":"ignore""#)).is_none());
        assert!(points("[]").is_none());
    }
}
