//! Scènes et réglages d’un effet. Un profil ne peut sélectionner aucune sortie.
mod dashboard;
mod draw;
#[path = "layers.rs"]
pub mod layers;
mod library;
#[path = "modulation.rs"]
pub mod modulation;
pub mod packs;
pub mod plans;
pub mod sampling;
#[cfg(test)]
use crate::engine::PIXELS;
use crate::{
    engine::{Color, Frame, HEIGHT, WIDTH},
    hardware,
    profile::{Profile, Zone},
    usb,
};
pub use dashboard::{ChartStyle, Dashboard};
pub use library::{FILE, Library, Saved, folder, safe_write};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) const PALETTES: [(&str, [Color; 2]); 7] = [
    ("Palette du motif", [[52, 214, 240], [185, 70, 255]]),
    ("Soleil couchant", [[255, 93, 77], [255, 204, 64]]),
    ("Lagon", [[34, 235, 160], [18, 88, 241]]),
    ("Corail", [[247, 181, 116], [255, 70, 145]]),
    ("Crépuscule", [[255, 222, 177], [116, 99, 247]]),
    ("Nuit électrique", [[255, 72, 114], [45, 95, 245]]),
    ("Glace", [[21, 68, 98], [210, 243, 252]]),
];

pub type Areas = [[usize; 4]];

pub const ZONES: [(&str, &str); 17] = [
    ("keyboard", "BlackWidow V4 X"),
    ("pad", "Goliathus Extended"),
    ("base", "Base Station Chroma"),
    ("argb1", "Chroma ARGB · 1"),
    ("argb2", "Chroma ARGB · 2"),
    ("argb3", "Chroma ARGB · 3"),
    ("argb4", "Chroma ARGB · 4"),
    ("argb5", "Chroma ARGB · 5"),
    ("argb6", "Chroma ARGB · 6"),
    ("board1", "ASRock · ARGB 1"),
    ("board2", "ASRock · ARGB 2"),
    ("board3", "ASRock · ARGB 3"),
    ("board12v", "ASRock · 12 V"),
    ("ram89", "Vengeance Pro · A"),
    ("ram91", "Vengeance Pro · B"),
    ("gpu", "EVGA RTX 3080"),
    ("govee", "Govee"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scene {
    #[default]
    Screen,
    Aurora,
    Spectrum,
    Gradient,
    Solid,
    Breathe,
    Neon,
    Sweep,
    Flame,
    Ocean,
    Prism,
    Stars,
    Audio,
    Camera,
    Heat,
    Game,
    Timeline,
    Art(crate::art::Art),
}

// Indices stables pour les règles enregistrées. Ne jamais réordonner.
const SOURCES: [Scene; 17] = [
    Scene::Screen,
    Scene::Aurora,
    Scene::Spectrum,
    Scene::Gradient,
    Scene::Solid,
    Scene::Breathe,
    Scene::Neon,
    Scene::Sweep,
    Scene::Flame,
    Scene::Ocean,
    Scene::Prism,
    Scene::Stars,
    Scene::Audio,
    Scene::Camera,
    Scene::Heat,
    Scene::Game,
    Scene::Timeline,
];

pub const SCENES: [Scene; SOURCES.len() + crate::art::STYLES.len()] = {
    let mut scenes = [Scene::Screen; SOURCES.len() + crate::art::STYLES.len()];
    let mut i = 0;
    while i < SOURCES.len() {
        scenes[i] = SOURCES[i];
        i += 1;
    }
    while i < scenes.len() {
        scenes[i] = Scene::Art(crate::art::STYLES[i - SOURCES.len()]);
        i += 1;
    }
    scenes
};

/// Choix de lecture sans répétition immédiate lorsqu’il reste une alternative.
pub(crate) fn shuffled_index(count: usize, previous: Option<usize>) -> Option<usize> {
    use std::hash::{BuildHasher, RandomState};
    let draw = RandomState::new().hash_one(()) as usize;
    ranked_choice(count, previous, draw)
}

fn ranked_choice(count: usize, previous: Option<usize>, draw: usize) -> Option<usize> {
    let skip = previous.filter(|&i| count > 1 && i < count);
    let rank = draw.checked_rem(count - usize::from(skip.is_some()))?;
    Some(rank + usize::from(skip.is_some_and(|i| rank >= i)))
}

impl Scene {
    pub fn index(self) -> usize {
        SCENES.iter().position(|&scene| scene == self).unwrap_or(0)
    }
    pub(crate) fn retired(self) -> bool {
        matches!(self, Self::Camera | Self::Game | Self::Timeline)
    }
    pub fn uses_screen(self) -> bool {
        self == Self::Screen
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Screen => "Ambiance écran",
            Self::Aurora => "Aurore boréale",
            Self::Spectrum => "Arc-en-ciel",
            Self::Gradient => "Dégradé",
            Self::Solid => "Couleur fixe",
            Self::Breathe => "Respiration",
            Self::Neon => "Néon",
            Self::Sweep => "Balayage",
            Self::Flame => "Braises",
            Self::Ocean => "Marée",
            Self::Prism => "Prisme",
            Self::Stars => "Constellation",
            Self::Audio => "Audio",
            Self::Heat => "Température GPU",
            Self::Camera | Self::Game | Self::Timeline => "",
            Self::Art(art) => art.name(),
        }
    }
    pub fn animates(self) -> bool {
        !matches!(
            self,
            Self::Screen
                | Self::Gradient
                | Self::Solid
                | Self::Audio
                | Self::Camera
                | Self::Heat
                | Self::Game
                | Self::Timeline
        )
    }
    pub fn needs_consent(self) -> bool {
        self == Self::Audio
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tint {
    pub hue: i16,
    pub saturation: u8,
    pub brightness: u8,
}

impl Default for Tint {
    fn default() -> Self {
        Self {
            hue: 0,
            saturation: 100,
            brightness: 100,
        }
    }
}

impl Tint {
    pub fn correct(self, rgb: Color) -> Color {
        let [r, g, b] = rgb.map(f32::from);
        let upper = r.max(g).max(b);
        let diff = upper - r.min(g).min(b);
        let h = if diff == 0. {
            0.
        } else if upper == r {
            (g - b) / diff
        } else if upper == g {
            2. + (b - r) / diff
        } else {
            4. + (r - g) / diff
        };
        let pure = wheel(h / 6. + f32::from(self.hue) / 360.);
        let range = (diff * f32::from(self.saturation) * 0.01).min(upper);
        pure.map(|v| {
            ((upper - range * (1. - f32::from(v) / 255.)) * f32::from(self.brightness) * 0.01)
                .round() as u8
        })
    }
    pub(crate) fn valid(self) -> bool {
        (-180..=180).contains(&self.hue) && self.saturation <= 200 && self.brightness <= 100
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Placement {
    x: f32,
    y: f32,
    sx: f32,
    sy: f32,
    degrees: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Look {
    pub scene: Scene,
    pub first: Color,
    pub second: Color,
    pub level: u8,
    pub speed: u8,
    pub vertical: bool,
    pub blur: Option<u8>,
    pub smoothing: Option<u8>,
    pub fps: Option<u32>,
    pub display: Option<u32>,
    #[serde(skip_serializing_if = "sampling::Plan::neutral")]
    pub sampling: sampling::Plan,
    pub visual: u8,
    #[serde(skip_serializing_if = "flat_gains")]
    pub audio_gains: [u8; 3],
    #[serde(skip_serializing_if = "crate::audio::Response::neutral")]
    pub audio_response: crate::audio::Response,
    pub focus: [u8; 4],
    pub strength: u8,
    pub grade: crate::grade::Grade,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline: Option<crate::timeline::Timeline>,
    pub hud: crate::hud::Hud,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<crate::games::Title>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<crate::face::Face>,
    pub dashboard: Dashboard,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dial: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<u8>,
    pub overlay: Option<crate::art::Art>,
    pub opacity: u8,
    pub blend_mode: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<layers::Layer>,
    pub paint: crate::paint::Paint,
    pub motion: crate::motion::Motion,
    pub cold: u8,
    pub hot: u8,
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub mirrored: std::collections::BTreeSet<String>,
    places: BTreeMap<String, Placement>,
    areas: BTreeMap<usize, [usize; 4]>,
    pub calibration: BTreeMap<String, Tint>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub balance: BTreeMap<String, crate::balance::WhitePoint>,
}

fn flat_gains(gains: &[u8; 3]) -> bool {
    *gains == [100; 3]
}

impl Default for Look {
    fn default() -> Self {
        Self {
            scene: Scene::Screen,
            first: PALETTES[0].1[0],
            second: PALETTES[0].1[1],
            level: 100,
            speed: 50,
            vertical: false,
            blur: None,
            smoothing: None,
            fps: None,
            display: None,
            sampling: Default::default(),
            visual: 0,
            audio_gains: [100; 3],
            audio_response: Default::default(),
            focus: [6, 84, 24, 8],
            strength: 65,
            grade: Default::default(),
            timeline: None,
            hud: Default::default(),
            game: None,
            face: None,
            dashboard: Default::default(),
            dial: None,
            theme: None,
            overlay: None,
            opacity: 35,
            blend_mode: 0,
            layers: Vec::new(),
            paint: Default::default(),
            motion: Default::default(),
            cold: 35,
            hot: 85,
            mirrored: Default::default(),
            places: BTreeMap::new(),
            areas: BTreeMap::new(),
            calibration: BTreeMap::new(),
            balance: BTreeMap::new(),
        }
    }
}

pub fn size(key: &str) -> [u16; 2] {
    match key {
        "ram89" | "ram91" => [2, 10],
        "gpu" => [5, 2],
        "board12v" => [3, 3],
        _ => hardware::MODELS
            .iter()
            .find_map(|&(device, _)| {
                hardware::keys(device)
                    .iter()
                    .position(|&k| k == key)
                    .map(|n| usb::size(device, n))
            })
            .unwrap_or([1, 1]),
    }
}

pub fn center(zone: &Zone, key: &str) -> [f32; 2] {
    let [w, h] = size(key).map(f32::from);
    [zone.x + zone.sx * w / 2., zone.y + zone.sy * h / 2.]
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

fn wheel(hue: f32) -> Color {
    let h = hue.rem_euclid(1.) * 6.;
    [0., 4., 2.]
        .map(|offset| (((h + offset) % 6. - 3.).abs() - 1.).clamp(0., 1.))
        .map(|v| (v * 255.).round() as u8)
}

fn member(key: &str) -> bool {
    ZONES.iter().any(|&(k, _)| k == key)
}

#[derive(Clone, Copy)]
pub struct CaptureSettings {
    pub fps: u32,
    pub display: u32,
    pub smoothing: u8,
    pub blur: u8,
}

impl Look {
    pub fn follows_motion(&self) -> bool {
        self.scene.uses_screen() && self.motion.mode != crate::motion::Mode::Off
    }
    pub fn valid(&self) -> bool {
        let movable = |key: &str| member(key) && key != "govee";
        [self.level, self.opacity, self.speed, self.strength]
            .into_iter()
            .all(|v| v <= 100)
            && self
                .timeline
                .as_ref()
                .is_none_or(crate::timeline::Timeline::valid)
            && self.hud.valid()
            && self.face.as_ref().is_none_or(crate::face::Face::valid)
            && self.dashboard.valid()
            && self.dial.is_none_or(|dial| dial < 6)
            && self.theme.is_none_or(|theme| theme < 5)
            && self.grade.valid()
            && self.blend_mode <= 3
            && self.layers.len() <= layers::MAX_LAYERS
            && self.layers.iter().all(layers::Layer::valid)
            && self.paint.valid()
            && self.motion.valid()
            && self.cold < self.hot
            && self.hot <= 120
            && self.visual < 24
            && self.audio_gains.iter().all(|&gain| gain <= 200)
            && self.audio_response.valid()
            && crate::engine::fits_grid(self.focus, [100, 100])
            && self.blur.is_none_or(|v| v <= 20)
            && self.smoothing.is_none_or(|v| v <= 100)
            && self.fps.is_none_or(|v| (1..=60).contains(&v))
            && self.display.is_none_or(|v| v < 16)
            && self.sampling.valid()
            && self.mirrored.iter().all(|k| movable(k))
            && self.places.iter().all(|(key, p)| {
                movable(key) && crate::profile::valid_transform([p.x, p.y, p.degrees], [p.sx, p.sy])
            })
            && self.areas.iter().all(|(&i, &area)| {
                i < crate::govee::MAX_SEGMENTS && crate::engine::fits_grid(area, [12, 9])
            })
            && self.balance.iter().all(|(k, t)| member(k) && t.valid())
            && self.calibration.iter().all(|(k, t)| member(k) && t.valid())
    }
    pub fn capture(&self, p: &Profile) -> CaptureSettings {
        CaptureSettings {
            fps: self.fps.unwrap_or(p.fps),
            display: self.display.unwrap_or(p.display),
            smoothing: self.smoothing.unwrap_or(p.smoothing),
            blur: self.blur.unwrap_or(p.blur),
        }
    }
    fn position(&self, key: &str, z: &mut Zone) {
        if let Some(t) = self.places.get(key) {
            z.x = t.x;
            z.y = t.y;
            z.sx = t.sx;
            z.sy = t.sy;
            z.degrees = t.degrees;
        }
    }
    pub fn zone(&self, p: &Profile, key: &str) -> Option<Zone> {
        let mut z = p.zones.get(key)?.clone();
        self.position(key, &mut z);
        Some(z)
    }
    pub fn same_layout(&self, other: &Self) -> bool {
        self.places == other.places && self.mirrored == other.mirrored
    }
    pub fn apply_capture(&self, original: &Profile, p: &mut Profile) {
        let c = self.capture(original);
        p.fps = c.fps;
        p.display = c.display;
        p.smoothing = c.smoothing;
        p.blur = c.blur;
    }
    pub fn apply(&self, p: &Profile) -> Profile {
        let mut v = p.clone();
        self.apply_capture(p, &mut v);
        for (key, z) in &mut v.zones {
            self.position(key, z);
        }
        v
    }
    pub fn rope(&self, orig: &Areas) -> Vec<[usize; 4]> {
        let mut areas = orig.to_vec();
        for (&i, &area) in self.areas.range(..areas.len()) {
            areas[i] = area;
        }
        areas
    }
    pub fn reset_areas(&mut self) {
        self.areas.clear();
    }
    pub fn move_center(&mut self, p: &Profile, key: &str, target: [f32; 2]) {
        let Some(z) = self.zone(p, key) else { return };
        self.place(key, target, z.sx, z.sy, z.degrees);
    }
    fn place(&mut self, key: &str, target: [f32; 2], sx: f32, sy: f32, degrees: f32) {
        let [w, h] = size(key).map(f32::from);
        let x = target[0].clamp(0., 320.) - sx * w / 2.;
        let y = target[1].clamp(0., 200.) - sy * h / 2.;
        let pose = Placement {
            x,
            y,
            sx,
            sy,
            degrees: degrees.rem_euclid(360.),
        };
        self.places.insert(key.into(), pose);
    }
    pub fn transform(&mut self, p: &Profile, key: &str, factor: f32, turn: f32) {
        self.resize(p, key, [factor, factor], turn);
    }
    pub fn resize(&mut self, p: &Profile, key: &str, factor: [f32; 2], turn: f32) {
        let Some(z) = self.zone(p, key) else { return };
        let [w, h] = size(key).map(f32::from);
        let sx = (z.sx * factor[0]).clamp(0.1, 640. / w);
        let sy = (z.sy * factor[1]).clamp(0.1, 400. / h);
        self.place(key, center(&z, key), sx, sy, z.degrees + turn);
    }
    pub fn reset_zone(&mut self, key: &str, part: usize) {
        if key == "govee" {
            self.areas.remove(&part);
        } else {
            self.places.remove(key);
            self.mirrored.remove(key);
        }
    }
    pub fn rope_edit(&mut self, orig: &Areas, i: usize, target: Option<[f32; 2]>, delta: [i32; 2]) {
        if i >= orig.len() {
            return;
        }
        let [x, y, w, h] = self.areas.get(&i).copied().unwrap_or(orig[i]);
        let [cx, cy] = target
            .map(|[a, b]| [a * 12. / 320., b * 9. / 200.])
            .unwrap_or([x as f32 + w as f32 / 2., y as f32 + h as f32 / 2.]);
        let w = (w as i32 + delta[0]).clamp(1, 12) as usize;
        let h = (h as i32 + delta[1]).clamp(1, 9) as usize;
        let x = ((cx - w as f32 / 2.).round() as usize).min(12 - w);
        let y = ((cy - h as f32 / 2.).round() as usize).min(9 - h);
        self.areas.insert(i, [x, y, w, h]);
    }
    pub fn tune(&self, values: &mut Frame) {
        for (key, &t) in &self.calibration {
            if t != Tint::default()
                && let Some(colors) = values.get_mut(key)
            {
                for pixel in colors {
                    *pixel = t.correct(*pixel);
                }
            }
        }
        for (key, &point) in &self.balance {
            if let Some(colors) = values.get_mut(key) {
                point.process(colors);
            }
        }
    }
}

#[cfg(test)]
mod tests;
