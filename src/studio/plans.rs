//! Plans indépendants des scènes, des sorties et des autorisations.
use super::{Areas, Look, Placement, Profile, ZONES, folder, safe_write};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, io::Read, path::Path};

const FILE: &str = "plans.json";
const LIMIT: usize = 256 * 1024;
const MAX_PLANS: usize = 32;
const INVALID: &str = "Plans locaux invalides. Fichier conservé.";

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub name: String,
    pub level: u8,
    // Les listes gardent les doublons visibles jusqu’à la validation.
    places: Vec<(String, Placement)>,
    areas: Vec<(usize, [usize; 4])>,
    mirrored: Vec<String>,
}

impl Plan {
    pub fn apply(&self, look: &mut Look) {
        look.level = self.level;
        look.places = self.places.iter().cloned().collect();
        look.areas = self.areas.iter().copied().collect();
        look.mirrored = self.mirrored.iter().cloned().collect();
    }

    fn valid(&self) -> bool {
        if self.name.trim() != self.name
            || self.name.is_empty()
            || self.name.chars().count() > 32
            || self.name.chars().any(char::is_control)
            || self.places.len() >= ZONES.len()
            || self.areas.len() > crate::govee::MAX_SEGMENTS
            || self.mirrored.len() >= ZONES.len()
        {
            return false;
        }
        let mut geometry = Look::default();
        self.apply(&mut geometry);
        geometry.places.len() == self.places.len()
            && geometry.areas.len() == self.areas.len()
            && geometry.mirrored.len() == self.mirrored.len()
            && geometry.valid()
    }

    fn capture(name: &str, look: &Look, original: Option<&Profile>, areas: Option<&Areas>) -> Self {
        let mut geometry = Look::default();
        // Certaines positions importées peuvent dépasser les limites de Prisme.
        // Conserver chaque position compatible, même si sa sortie est désactivée.
        if let Some(profile) = original {
            for (key, zone) in &profile.zones {
                let pose = Placement {
                    x: zone.x,
                    y: zone.y,
                    sx: zone.sx,
                    sy: zone.sy,
                    degrees: zone.degrees,
                };
                geometry.places.insert(key.clone(), pose);
                if !geometry.valid() {
                    geometry.places.remove(key);
                }
            }
        }
        if let Some(areas) = areas {
            for (i, &area) in areas.iter().enumerate() {
                geometry.areas.insert(i, area);
                if !geometry.valid() {
                    geometry.areas.remove(&i);
                }
            }
        }
        geometry.places.extend(look.places.clone());
        geometry.areas.extend(&look.areas);
        Self {
            name: name.trim().into(),
            level: look.level,
            places: geometry.places.into_iter().collect(),
            areas: geometry.areas.into_iter().collect(),
            mirrored: look.mirrored.iter().cloned().collect(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plans {
    version: u8,
    plans: Vec<Plan>,
}

impl Default for Plans {
    fn default() -> Self {
        Self {
            version: 1,
            plans: Vec::new(),
        }
    }
}

impl Plans {
    pub fn all(&self) -> &[Plan] {
        &self.plans
    }

    pub fn put(
        &mut self,
        replace: Option<usize>,
        name: &str,
        look: &Look,
        original: Option<&Profile>,
        areas: Option<&Areas>,
    ) -> Result<usize, String> {
        if replace.is_some_and(|i| i >= self.plans.len()) {
            return Err("Choisis un plan.".into());
        }
        if replace.is_none() && self.plans.len() >= MAX_PLANS {
            return Err("La collection contient déjà 32 plans.".into());
        }
        let plan = Plan::capture(name, look, original, areas);
        if !plan.valid() {
            return Err("Vérifie la disposition et le nom du plan (1 à 32 caractères).".into());
        }
        let key = plan.name.to_lowercase();
        if self
            .plans
            .iter()
            .enumerate()
            .any(|(i, p)| Some(i) != replace && p.name.to_lowercase() == key)
        {
            return Err("Un plan porte déjà ce nom.".into());
        }
        if let Some(i) = replace {
            self.plans[i] = plan;
            Ok(i)
        } else {
            self.plans.push(plan);
            Ok(self.plans.len() - 1)
        }
    }

    pub fn remove(&mut self, i: usize) -> Result<(), String> {
        if i >= self.plans.len() {
            return Err("Choisis un plan.".into());
        }
        self.plans.remove(i);
        Ok(())
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > LIMIT {
            return Err(INVALID.into());
        }
        let saved: Self = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        let mut names = BTreeSet::new();
        if saved.version != 1
            || saved.plans.len() > MAX_PLANS
            || !saved
                .plans
                .iter()
                .all(|p| p.valid() && names.insert(p.name.to_lowercase()))
        {
            return Err(INVALID.into());
        }
        Ok(saved)
    }

    fn read(dir: &Path) -> Result<Self, String> {
        use std::os::windows::fs::MetadataExt;
        let path = dir.join(FILE);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Lecture impossible ({e}).")),
            Ok(meta) if !meta.is_file() || meta.file_attributes() & 0x400 != 0 => {
                return Err(INVALID.into());
            }
            Ok(_) => {}
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .and_then(|f| f.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("Lecture impossible ({e})."))?;
        Self::decode(&bytes)
    }

    pub fn load() -> Result<Self, String> {
        Self::read(&folder(false)?)
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = folder(true)?;
        Self::read(&dir)?;
        let bytes = serde_json::to_vec(self).map_err(|_| INVALID)?;
        Self::decode(&bytes)?;
        safe_write(&dir, FILE, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Zone;
    use crate::studio::Scene;
    use serde_json::json;

    #[test]
    fn full_plan_preserves_disabled_zones_and_only_changes_geometry_and_level() {
        let zone = Zone {
            x: 22.,
            y: 35.,
            sx: 1.,
            sy: 2.,
            degrees: 95.,
            enabled: false,
            count: 10,
        };
        let mut profile = Profile {
            fps: 30,
            display: 0,
            brightness: 80,
            smoothing: 10,
            blur: 0,
            warnings: vec![],
            zones: [("ram89".into(), zone.clone()), ("ram91".into(), zone)].into(),
        };
        let areas = [[1, 2, 3, 4]; 10];
        let mut source = Look {
            level: 17,
            ..Default::default()
        };
        source.mirrored.insert("ram91".into());
        source.move_center(&profile, "ram91", [140., 60.]);
        source.areas.insert(4, [7, 1, 2, 3]);
        let expected = source.apply(&profile);
        let mut plans = Plans::default();
        plans
            .put(None, "Bureau", &source, Some(&profile), Some(&areas))
            .unwrap();
        let restored = Plans::decode(&serde_json::to_vec(&plans).unwrap()).unwrap();
        let mut active = Look {
            scene: Scene::Camera,
            speed: 2,
            display: Some(3),
            layers: vec![Default::default()],
            ..Default::default()
        };
        active.calibration.insert("gpu".into(), Default::default());
        let mut untouched = active.clone();
        active.mirrored.insert("keyboard".into());
        active.areas.insert(8, [1, 1, 1, 1]);
        profile.zones.get_mut("ram89").unwrap().x = 0.;
        restored.all()[0].apply(&mut active);
        let actual = active.apply(&profile);
        assert!(!actual.zones["ram89"].enabled);
        for key in ["ram89", "ram91"] {
            assert_eq!(actual.zones[key].x, expected.zones[key].x);
            assert_eq!(actual.zones[key].degrees, 95.);
        }
        assert_eq!(active.rope(&[[0, 0, 1, 1]; 10]), source.rope(&areas));
        untouched.level = 17;
        untouched.mirrored = source.mirrored;
        active.places.clear();
        active.areas.clear();
        assert_eq!(active, untouched);
    }

    #[test]
    fn partial_plan_round_trips_without_originals_and_replaces_old_overrides() {
        let mut source: Look =
            serde_json::from_str(r#"{"level":0,"areas":{"1":[0,0,1,1]}}"#).unwrap();
        source.places.insert(
            "pad".into(),
            Placement {
                x: 1.,
                y: 2.,
                sx: 3.,
                sy: 4.,
                degrees: 5.,
            },
        );
        let mut plans = Plans::default();
        plans.put(None, "Soir", &source, None, None).unwrap();
        let mut target = Look::default();
        target.areas.insert(6, [2, 2, 1, 1]);
        let saved = Plans::decode(&serde_json::to_vec(&plans).unwrap()).unwrap();
        saved.all()[0].apply(&mut target);
        assert_eq!(source, target);
    }

    #[test]
    fn invalid_edits_leave_the_list_intact() {
        let mut plans = Plans::default();
        let look = Look::default();
        assert_eq!(plans.put(None, " Été ", &look, None, None), Ok(0));
        for invalid in ["ÉTÉ", " ", "A\nB", &"x".repeat(33)] {
            assert!(plans.put(None, invalid, &look, None, None).is_err());
        }
        assert!(plans.put(Some(1), "Autre", &look, None, None).is_err());
        assert!(plans.remove(1).is_err());
        assert_eq!(plans.all()[0].name, "Été");
        for i in 1..MAX_PLANS {
            plans.put(None, &i.to_string(), &look, None, None).unwrap();
        }
        assert!(plans.put(None, "Autre", &look, None, None).is_err());
        assert!(plans.put(Some(1), "été", &look, None, None).is_err());
        assert_eq!(plans.put(Some(0), "été", &look, None, None), Ok(0));
        plans.remove(0).unwrap();
        assert_eq!(plans.all()[0].name, "1");
    }

    #[test]
    fn rejects_corruption_duplicate_names_and_non_geometry_fields() {
        let mut plans = Plans::default();
        plans
            .put(None, "Jeu", &Look::default(), None, None)
            .unwrap();
        let data = serde_json::to_value(&plans).unwrap();
        for (key, value) in [
            ("level", json!(101)),
            ("scene", json!("Camera")),
            ("enabled", json!(true)),
            ("mirrored", json!(["govee"])),
            ("mirrored", json!(["gpu", "gpu"])),
            ("areas", json!([[0, [11, 0, 2, 1]]])),
            ("areas", json!([[0, [0, 0, 1, 1]], [0, [0, 0, 2, 2]]])),
            (
                "places",
                json!([["usb", {"x":0,"y":0,"sx":1,"sy":1,"degrees":0}]]),
            ),
        ] {
            let mut bad = data.clone();
            bad["plans"][0][key] = value;
            assert!(
                Plans::decode(&serde_json::to_vec(&bad).unwrap()).is_err(),
                "{key}"
            );
        }
        let mut duplicate = data["plans"][0].clone();
        duplicate["name"] = json!("JEU");
        let bad = json!({"version":1,"plans":[data["plans"][0], duplicate]});
        assert!(Plans::decode(&serde_json::to_vec(&bad).unwrap()).is_err());
        assert!(Plans::decode(br#"{"version":2,"plans":[]}"#).is_err());
        assert!(Plans::decode(&vec![b' '; LIMIT + 1]).is_err());
    }
}
