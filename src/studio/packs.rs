//! A pack contains generated visuals only. Stored profiles and output settings are never deserialized.
use super::{
    Look, Scene,
    layers::{Layer, MAX_LAYERS},
    modulation::Signal,
};
use crate::{art::Art, engine::Color, local_file, timeline::Timeline};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::{Component, Path, PathBuf},
};

pub const SUFFIX: &str = ".prisme-pack.json";
const VERSION: &str = "prisme.pack.v1";
const LIMIT: u64 = 512 * 1024;
const MAX_EFFECTS: usize = 24;
const INVALID: &str = "Fichier incompatible.";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    format: String,
    pub name: String,
    pub effects: Vec<Effect>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    pub name: String,
    pub scene: Scene,
    pub colors: [Color; 2],
    speed: u8,
    #[serde(default)]
    vertical: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    overlay: Option<Overlay>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline: Option<Timeline>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Overlay {
    art: Art,
    opacity: u8,
    blend_mode: u8,
}

fn label(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.encode_utf16().count() <= 32
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

fn art_shape(value: &Value) -> bool {
    value.is_string()
        || value
            .as_object()
            .is_some_and(|variant| variant.values().all(Value::is_string))
}

// Serde also accepts positional arrays for structs and tagged nulls for unit
// variants. The public format requires named fields and plain enum strings.
fn named_objects(value: &Value) -> bool {
    value.as_object().is_some_and(|fields| {
        fields.iter().all(|(key, v)| match key.as_str() {
            "effects" | "layers" | "links" | "cues" => v
                .as_array()
                .is_some_and(|entries| entries.iter().all(named_objects)),
            "timeline" | "overlay" => named_objects(v),
            "scene" => v.is_string() || v.get("Art").is_some_and(art_shape),
            "art" => v.is_null() || art_shape(v),
            "source" | "target" | "curve" | "transition" => v.is_string(),
            _ => true,
        })
    })
}

impl Effect {
    fn retired(&self) -> bool {
        self.scene.retired()
            || self
                .layers
                .iter()
                .flat_map(|l| &l.links)
                .any(|link| link.source.retired())
    }

    fn valid(&self) -> bool {
        use Scene::*;
        let generated = matches!(
            self.scene,
            Aurora
                | Spectrum
                | Gradient
                | Solid
                | Breathe
                | Neon
                | Sweep
                | Flame
                | Ocean
                | Prism
                | Stars
                | Art(_)
                | Timeline
        );
        generated
            && label(&self.name)
            && self.speed <= 100
            && self
                .overlay
                .as_ref()
                .is_none_or(|o| o.opacity <= 100 && o.blend_mode <= 3)
            && (self.scene == Timeline) == self.timeline.is_some()
            && self.timeline.as_ref().is_none_or(|t| t.valid())
            && self.layers.len() <= MAX_LAYERS
            && self.layers.iter().all(|layer| {
                layer.valid()
                    && layer.links.iter().all(|link| {
                        link.source.timed()
                            || link.source.picture()
                            || (self.scene == Timeline
                                && matches!(link.source, Signal::Timeline | Signal::Cue))
                    })
            })
    }

    // Change only the visual recipe. Local limits, layout, monitors and calibration survive.
    pub fn apply(&self, base: &Look) -> Result<Look, String> {
        if !self.valid() || self.retired() {
            return Err(INVALID.into());
        }
        let mut look = base.clone();
        look.scene = self.scene;
        [look.first, look.second] = self.colors;
        look.speed = self.speed;
        look.vertical = self.vertical;
        look.overlay = self.overlay.as_ref().map(|o| o.art);
        if let Some(o) = &self.overlay {
            look.opacity = o.opacity;
            look.blend_mode = o.blend_mode;
        }
        look.layers.clone_from(&self.layers);
        look.valid().then_some(look).ok_or_else(|| INVALID.into())
    }
}

impl Pack {
    fn valid(&self) -> bool {
        let mut names = HashSet::new();
        self.format == VERSION
            && label(&self.name)
            && (1..=MAX_EFFECTS).contains(&self.effects.len())
            && self
                .effects
                .iter()
                .all(|e| e.valid() && names.insert(e.name.to_lowercase()))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > LIMIT
            || bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{')
        {
            return Err(INVALID.into());
        }
        let pack: Self = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        if !pack.valid() || !named_objects(&serde_json::from_slice(bytes).map_err(|_| INVALID)?) {
            return Err(INVALID.into());
        }
        Ok(pack)
    }

    pub fn example(index: usize) -> Result<Self, String> {
        let bytes: &[u8] = match index {
            0 => include_bytes!("../../examples/packs/Fjord.prisme-pack.json"),
            1 => include_bytes!("../../examples/packs/Lanterns.prisme-pack.json"),
            _ => return Err(INVALID.into()),
        };
        Self::decode(bytes)
    }
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = local_file::read(&absolute(path)?, SUFFIX, LIMIT).map_err(|_| INVALID)?;
        Self::decode(&bytes)
    }
    pub fn write(&self, path: &Path) -> Result<(), String> {
        if !self.valid() || self.effects.iter().any(Effect::retired) {
            return Err(INVALID.into());
        }
        let bytes = serde_json::to_vec(self).map_err(|_| INVALID)?;
        if bytes.len() as u64 > LIMIT {
            return Err(INVALID.into());
        }
        local_file::write_new(&absolute(path)?, SUFFIX, &bytes)
            .map_err(|_| "Choisis un nouveau nom de fichier.".into())
    }
    pub fn current(name: &str, look: &Look) -> Result<Self, String> {
        let item = Effect {
            name: name.into(),
            scene: look.scene,
            colors: [look.first, look.second],
            speed: look.speed,
            vertical: look.vertical,
            overlay: look.overlay.map(|art| Overlay {
                art,
                opacity: look.opacity,
                blend_mode: look.blend_mode,
            }),
            layers: look.layers.clone(),
            timeline: None,
        };
        if !item.valid() || item.retired() {
            return Err(INVALID.into());
        }
        Ok(Self {
            format: VERSION.into(),
            name: "Prisme".into(),
            effects: vec![item],
        })
    }
    pub fn single(&self, index: usize) -> Result<Self, String> {
        let item = self
            .effects
            .get(index)
            .filter(|e| !e.retired())
            .ok_or(INVALID)?
            .clone();
        Ok(Self {
            format: VERSION.into(),
            name: item.name.clone(),
            effects: vec![item],
        })
    }
    pub fn visible(mut self) -> Self {
        self.effects.retain(|e| !e.retired());
        self
    }
    fn report(&self) -> Value {
        let visible = self.effects.iter().filter(|e| !e.retired());
        let layers = visible.clone().map(|e| e.layers.len()).sum::<usize>();
        json!({"format":VERSION,"effects":visible.count(),"layers":layers})
    }
}

// Keep the file guard in charge of every ancestor. Canonicalizing first could follow a junction.
fn absolute(path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute() {
        return Ok(path.to_owned());
    }
    if !path
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(INVALID.into());
    }
    Ok(std::env::current_dir().map_err(|_| INVALID)?.join(path))
}

pub fn check(path: &Path) -> Result<Value, String> {
    Pack::open(path)
        .map(|p| p.report())
        .map_err(|_| "Invalid effect pack or inaccessible local file.".into())
}

pub fn extract(source: &Path, number: &str, destination: &Path) -> Result<Value, String> {
    let invalid = "Invalid effect pack or item number.";
    let n = number
        .parse::<usize>()
        .ok()
        .filter(|n| n.to_string() == number)
        .and_then(|n| n.checked_sub(1))
        .ok_or(invalid)?;
    let pack = Pack::open(source)
        .and_then(|p| p.single(n))
        .map_err(|_| invalid)?;
    pack.write(destination)
        .map_err(|_| "Choose a new local .prisme-pack.json file.")?;
    Ok(pack.report())
}

#[cfg(test)]
mod tests;
