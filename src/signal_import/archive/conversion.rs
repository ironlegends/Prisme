//! Résolution des sorties connues et conversion des effets vers le moteur local.
use super::*;
use crate::{
    profile::Profile,
    studio::{Look, Scene, Tint},
};
use presentation::{flag, integer, number};

pub(super) fn rounded(value: f64, min: i16, max: i16) -> Option<i16> {
    (f64::from(min)..=f64::from(max))
        .contains(&value)
        .then(|| value.round() as i16)
}

pub(super) fn hue(value: f64) -> Option<i16> {
    let angle = rounded(value, -360, 360)?;
    Some(match angle {
        181.. => angle - 360,
        ..=-181 => angle + 360,
        _ => angle,
    })
}

pub(super) fn gamma(value: f64) -> Option<i16> {
    let percent = if (0.3..=3.).contains(&value) {
        value * 100.
    } else {
        value
    };
    rounded(percent, 30, 300)
}

impl Archive {
    pub(super) fn control(&self, link: &Link, key: &str) -> Option<(f64, i16)> {
        let local = &self.endpoints[link.endpoint];
        let parent = link.device.map(|i| &self.devices[i].settings);
        [Some(local), parent].into_iter().flatten().find_map(|f| {
            let n = number(f, key)?;
            let mapped = match key {
                "hue" => hue(n)?,
                "saturation" => rounded(n, 0, 200)?,
                "brightness" => rounded(n, 0, 100)?,
                _ => return None,
            };
            Some((n, mapped))
        })
    }
}

impl Kind {
    pub(super) fn identify(id: &str) -> Self {
        match id.to_ascii_lowercase().as_str() {
            name if crate::profile::screen_effect(name).is_some() => Self::Screen,
            "solid color.html" | "solid colour.html" => Self::Solid,
            "side to side.html" => Self::SideToSide,
            "gradient.html" => Self::Gradient,
            "breathing.html" | "breathe.html" => Self::Breathe,
            "rainbow.html" | "spectrum.html" => Self::Spectrum,
            _ => Self::Other,
        }
    }

    pub(super) fn scene(self) -> Option<Scene> {
        Some(match self {
            Self::Screen => Scene::Screen,
            Self::Solid => Scene::Solid,
            Self::SideToSide => Scene::Sweep,
            Self::Gradient => Scene::Gradient,
            Self::Breathe => Scene::Breathe,
            Self::Spectrum => Scene::Spectrum,
            Self::Other => return None,
        })
    }
}

type PaletteEntry = (Option<&'static str>, Option<[u8; 3]>);

impl Effect {
    pub(in crate::signal_import) fn caption(&self, scene: Scene) -> String {
        let original = match self.kind {
            Kind::SideToSide => "Side To Side",
            Kind::Breathe => "Breathing",
            Kind::Gradient => "Gradient",
            Kind::Spectrum => "Spectrum",
            _ => return scene.name().into(),
        };
        format!("{original}  ·  {}", scene.name())
    }
    pub(super) fn palette(&self) -> [PaletteEntry; 2] {
        let color = |keys: &[&'static str]| {
            keys.iter()
                .find_map(|&key| match self.settings.get(key)? {
                    Value::Color(c) => Some((key, *c)),
                    _ => None,
                })
                .unzip()
        };
        let (key, first) = color(&["color1", "primary_color", "foreground_color"]);
        [
            (key, first.or(self.color)),
            color(&["color2", "secondary_color", "background_color"]),
        ]
    }
    pub(in crate::signal_import) fn convertible(&self) -> Option<Scene> {
        let [(_, a), (_, b)] = self.palette();
        match self.kind {
            Kind::Solid | Kind::Breathe if a.is_none() => None,
            Kind::Gradient | Kind::SideToSide if a.is_none() || b.is_none() => None,
            _ => self.kind.scene(),
        }
    }

    pub(super) fn vertical(&self) -> Option<bool> {
        flag(&self.settings, "vertical").or_else(|| flag(&self.settings, "horizontal").map(|v| !v))
    }

    pub(super) fn percent(&self, key: &str) -> Option<i16> {
        number(&self.settings, key).and_then(|v| rounded(v, 0, 100))
    }

    fn apply(&self, look: &mut Look) {
        let Some(scene) = self.convertible() else {
            return;
        };
        look.scene = scene;
        if let Some(n) = self.percent("intensity") {
            look.level = n as u8;
        }
        if scene == Scene::Screen {
            if let Some(n) = integer(&self.settings, "motion_smoothing", 0..=100) {
                look.smoothing = Some(n as u8);
            }
            if let Some(n) = integer(&self.settings, "blur_amount", 0..=20) {
                look.blur = Some(n as u8);
            }
            let convert = |v: Option<i16>| (100 + v.unwrap_or(0).clamp(-100, 100)) as u8;
            let [brightness, saturation, contrast, boost] = self.corrections;
            look.grade.exposure = convert(brightness);
            look.grade.tint.saturation = convert(saturation);
            look.grade.contrast = convert(contrast);
            look.grade.boost = boost.unwrap_or(0).clamp(-100, 100);
            look.grade.mirror = flag(&self.settings, "mirror").unwrap_or(false);
            look.grade.flip = flag(&self.settings, "flip").unwrap_or(false);
            if let Some(angle) = number(&self.settings, "hue").and_then(hue) {
                look.grade.tint.hue = angle;
            }
            if let Some(n) = number(&self.settings, "gamma").and_then(gamma) {
                look.grade.gamma = n as u16;
            }
            return;
        }
        let [(_, first), (_, second)] = self.palette();
        if let Some(rgb) = first {
            look.first = if scene == Scene::Solid {
                self.color.unwrap_or(rgb)
            } else {
                rgb
            };
            look.second = second.unwrap_or(rgb);
        }
        if scene == Scene::Solid {
            return;
        }
        if let Some(speed) = self.percent("speed") {
            look.speed = speed as u8;
        }
        look.vertical = self.vertical().unwrap_or(false);
        if flag(&self.settings, "reverse") == Some(true)
            && matches!(scene, Scene::Gradient | Scene::Sweep)
        {
            std::mem::swap(&mut look.first, &mut look.second);
        }
    }
}

impl Archive {
    pub(in crate::signal_import) fn describe_routes(
        &self,
        profile: &Profile,
        look: &Look,
        r: &mut crate::signal_import::Report,
    ) {
        let c = &mut r.coverage;
        c.linked_zones = self.links.len();
        c.channels = self.devices.iter().map(|d| d.channels.len()).sum();
        c.calibrated_zones = look.calibration.len();
        c.mirrored_zones = look.mirrored.len();
        c.hidden_zones = r.presentation.hidden.count_ones() as usize;
        if r.presentation.visibility != 0 {
            r.mapped.push("Visibilité sur le canevas".into());
        }
        c.compatible_effects = r.variants.len();
        c.incompatible_effects = self.effects.len() - r.variants.len();
        for (key, model) in crate::studio::ZONES {
            let Some(z) = profile.zones.get(key) else {
                continue;
            };
            let state = if z.enabled { "Activé" } else { "Désactivé" };
            let mut row = format!(
                "{model}  ·  {state}  ·  ({:.1}, {:.1})  ·  {:.2} × {:.2}  ·  {:.1}°",
                z.x, z.y, z.sx, z.sy, z.degrees
            );
            if let Some(link) = self.links.get(key)
                && let (Some(device), Some(channel)) = (link.device, link.channel)
            {
                let wiring = &self.devices[device].channels[&channel][0].wiring;
                c.linked_channels += 1;
                let (axis, reversed) = wiring.strip_direction();
                c.reversed_channels += usize::from(reversed);
                row.push_str(&format!("  ·  40 LED  ·  {axis}"));
            } else if z.count > 0 {
                row.push_str(&format!("  ·  {} LED", z.count));
            }
            if look.mirrored.contains(key) {
                row.push_str("  ·  Miroir");
            }
            if let Some(t) = look.calibration.get(key) {
                row.push_str(&format!(
                    "  ·  H {:+}°  S {}%  V {}%",
                    t.hue, t.saturation, t.brightness
                ));
            }
            r.device_rows.push(row);
        }
        if c.calibrated_zones > 0 {
            r.mapped
                .push(format!("Étalonnage  ·  {}", c.calibrated_zones));
        }
        if c.mirrored_zones > 0 {
            r.mapped.push(format!("Miroir  ·  {}", c.mirrored_zones));
        }
        if c.linked_channels > 0 {
            r.mapped.push(format!(
                "canaux de composants  ·  {} / {}",
                c.linked_channels, c.channels
            ));
        }
        if c.compatible_effects > 0 {
            r.mapped.push(format!(
                "Effets compatibles  ·  {} / {}",
                c.compatible_effects,
                self.effects.len()
            ));
        }
        if let Some(f) = &self.foreign {
            c.foreign_devices = Some(f.devices);
            c.foreign_endpoints = Some(f.endpoints);
            c.foreign_effects = Some(f.effects);
            c.foreign_fields = Some(
                f.devices
                    .saturating_add(f.endpoints)
                    .saturating_add(f.effects),
            );
            for (key, n) in f.counts() {
                r.missing
                    .push(format!("Champs non importés  ·  {key}  ·  {n}"));
            }
        }
    }

    pub(super) fn links_valid(&self, profile: &Profile) -> bool {
        let mut endpoints = std::collections::BTreeSet::new();
        let mut channels = std::collections::BTreeSet::new();
        self.links.iter().all(|(key, link)| {
            let Some(zone) = profile.zones.get(key) else {
                return false;
            };
            if link.endpoint >= self.endpoints.len()
                || link.device.is_some_and(|i| i >= self.devices.len())
                || !endpoints.insert(link.endpoint)
            {
                return false;
            }
            let device = link.device.map(|i| &self.devices[i]);
            if zone.enabled
                && (flag(&self.endpoints[link.endpoint], "enabled") == Some(false)
                    || device.is_some_and(|d| flag(&d.settings, "enabled") == Some(false)))
            {
                return false;
            }
            let Some(ch) = link.channel else {
                return zone.count != 40
                    && (key == "board12v"
                        || device.is_none_or(|d| {
                            integer(&d.settings, "endpoint", 0..=511)
                                .is_none_or(|e| e as usize == link.endpoint)
                        }));
            };
            if zone.count != 40
                || !channels.insert((link.device, ch))
                || (key != &format!("argb{ch}") && key != &format!("board{ch}"))
            {
                return false;
            }
            let Some(parts) = device.and_then(|d| d.channels.get(&ch)) else {
                return false;
            };
            let [part] = parts.as_slice() else {
                return false;
            };
            let w = &part.wiring;
            part.endpoint == Some(link.endpoint)
                && w.width == 40
                && w.height == 1
                && crate::profile::reversed_strip(&w.led_coordinates, &w.led_mapping).is_some()
        })
    }
    pub(in crate::signal_import) fn apply(&self, look: &mut Look) {
        if let Some(effect) = self.selected() {
            effect.apply(look);
        }
        for (key, link) in &self.links {
            let local = &self.endpoints[link.endpoint];
            let parent = link.device.map(|i| &self.devices[i].settings);
            let value = |k| self.control(link, k).map(|(_, n)| n);
            let tint = Tint {
                hue: value("hue").unwrap_or(0),
                saturation: value("saturation").unwrap_or(100) as u8,
                brightness: value("brightness").unwrap_or(100) as u8,
            };
            if tint != Tint::default() {
                look.calibration.insert(key.clone(), tint);
            }
            if flag(local, "mirror").or_else(|| flag(parent?, "mirror")) == Some(true) {
                look.mirrored.insert(key.clone());
            }
        }
    }
}
