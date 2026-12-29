//! Import explicite et réversible. Le rapport public omet toutes les valeurs privées.
use crate::{
    profile::{self, Profile},
    studio::{self, Look, Scene},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

mod archive;
pub(crate) mod copies;
pub(crate) use archive::comparison::{Before, Fidelity, Setting};
pub(crate) use archive::presentation::{CurveInfo, Presentation, Reference};
use archive::{Archive, Kind};
#[cfg(test)]
mod tests;

const FILE: &str = "signalrgb.json";
const INVALID: &str = "Copie SignalRGB invalide ou incompatible.";
const LIMIT: usize = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    version: u8,
    pub profile: Profile,
    archive: Archive,
}

#[derive(Default, Serialize)]
pub struct Report {
    #[serde(skip)]
    pub(crate) presentation: Presentation,
    #[serde(skip)]
    pub(crate) device_rows: Vec<String>,
    #[serde(skip)]
    pub(crate) variants: Vec<(usize, Scene, bool)>,
    pub coverage: Coverage,
    pub mapped: Vec<String>,
    pub retained: Vec<String>,
    pub missing: Vec<String>,
    pub warnings: Vec<String>,
    pub zones: usize,
}

#[derive(Default, Serialize)]
pub struct Coverage {
    pub fidelity: archive::comparison::Counts,
    pub layouts: usize,
    pub linked_zones: usize,
    pub channels: usize,
    pub linked_channels: usize,
    pub reversed_channels: usize,
    pub calibrated_zones: usize,
    pub mirrored_zones: usize,
    pub hidden_zones: usize,
    pub compatible_effects: usize,
    pub incompatible_effects: usize,
    pub foreign_fields: Option<usize>,
    pub foreign_devices: Option<usize>,
    pub foreign_endpoints: Option<usize>,
    pub foreign_effects: Option<usize>,
}

impl Report {
    pub fn summary(&self) -> String {
        let count = |n: usize, one: &str, many: &str| {
            let label = if n == 1 { one } else { many };
            format!("{n} {label}")
        };
        [
            count(self.zones, "zone", "zones"),
            count(self.mapped.len(), "groupe repris", "groupes repris"),
            count(self.retained.len(), "conservé", "conservés"),
            count(self.missing.len(), "absent", "absents"),
            count(self.warnings.len(), "alerte", "alertes"),
        ]
        .join(" · ")
    }
}

pub fn read_current() -> Result<Snapshot, String> {
    let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(profile::ROOT)
        .map_err(|_| "Réglages SignalRGB introuvables ou inaccessibles.")?;
    let capture = || -> Result<Vec<u8>, String> {
        let (mut profile, sources) = profile::installed_with_sources(&root)?;
        // Les alertes du mode direct ne décrivent pas la scène convertie.
        // Le rapport est reconstruit sans texte provenant de la copie privée.
        profile.warnings.clear();
        let snapshot = Snapshot {
            version: 1,
            profile,
            archive: Archive::read(&root, &sources)?,
        };
        serde_json::to_vec(&snapshot).map_err(|_| INVALID.into())
    };
    let bytes = capture()?;
    if capture()? != bytes {
        return Err("Les réglages SignalRGB changent pendant la lecture. Réessaie.".into());
    }
    Snapshot::decode(&bytes)
}

impl Snapshot {
    pub(crate) fn compare(&self, before: Option<&Before<'_>>) -> Vec<Setting> {
        let gated;
        let profile = if let Some(live) = before.and_then(|b| b.live) {
            gated = Self::guard(self.profile.clone(), live);
            &gated
        } else {
            &self.profile
        };
        self.archive
            .compare(profile, &self.look(), before, &self.archive.presentation())
    }

    pub(crate) fn variants(&self) -> Vec<(usize, Scene, bool)> {
        self.archive
            .effects
            .iter()
            .enumerate()
            .filter_map(|(index, effect)| Some((index, effect.convertible()?, effect.selected)))
            .collect()
    }

    pub(crate) fn variant_names(&self) -> Vec<String> {
        self.variants()
            .into_iter()
            .map(|(index, scene, _)| {
                let caption = self.archive.effects[index].caption(scene);
                format!("{caption}  ·  {}", index + 1)
            })
            .collect()
    }

    pub(crate) fn select(&mut self, index: usize) -> Result<(), String> {
        self.archive
            .effects
            .get(index)
            .and_then(|e| e.convertible())
            .ok_or(INVALID)?;
        for (i, effect) in self.archive.effects.iter_mut().enumerate() {
            effect.selected = i == index;
        }
        Ok(())
    }
    pub fn report(&self) -> Report {
        let mut r = Report {
            zones: self.profile.zones.len(),
            variants: self.variants(),
            ..Report::default()
        };
        self.archive.describe(&mut r);
        r.coverage.layouts = usize::from(!self.profile.zones.is_empty());
        let look = self.look();
        for row in self
            .archive
            .compare(&self.profile, &look, None, &r.presentation)
        {
            r.coverage.fidelity.add(row.fidelity);
        }
        self.archive.describe_routes(&self.profile, &look, &mut r);
        if r.zones == 0 {
            r.missing.push("Aucune zone dans ce profil.".into());
        } else {
            r.mapped
                .push(format!("Disposition et activation de {} zones", r.zones));
        }
        if self.profile.fps > 60 {
            r.warnings
                .push("Cadence limitée à 60 images/s dans Prisme.".into());
        }
        match self.archive.selected() {
            Some(e) if e.kind == Kind::Screen => {
                r.mapped.push("Ambiance écran".into());
                let [brightness, saturation, contrast, boost] = e.corrections;
                if [brightness, saturation, contrast]
                    .iter()
                    .flatten()
                    .any(|v| *v != 0)
                {
                    r.mapped
                        .push("Corrections de couleur approximatives".into());
                }
                if boost.is_some() {
                    r.mapped.push("Amplification des couleurs".into());
                }
            }
            Some(e) if e.convertible() == Some(Scene::Solid) => {
                r.mapped.push("Couleur fixe".into());
            }
            Some(e) if let Some(scene) = e.convertible() => {
                r.mapped.push(e.caption(scene));
                r.warnings.push("Animation locale approximative.".into());
            }
            _ => r
                .warnings
                .push("Effet absent ou incompatible. Ambiance écran utilisée.".into()),
        }
        r
    }

    pub fn look(&self) -> Look {
        let mut look = Look::default();
        look.display = Some(self.profile.display);
        look.fps = Some(self.profile.fps.min(60));
        look.smoothing = Some(self.profile.smoothing);
        look.blur = Some(self.profile.blur);
        // Le moteur multiplie déjà le niveau de la scène par la luminosité du profil.
        self.archive.apply(&mut look);
        look
    }

    pub(crate) fn checked_profile(self, live: &Profile) -> Profile {
        Self::guard(self.profile, live)
    }

    fn guard(mut profile: Profile, live: &Profile) -> Profile {
        for (key, zone) in &mut profile.zones {
            if zone.enabled
                && !live
                    .zones
                    .get(key)
                    .is_some_and(|v| v.enabled && v.count == zone.count)
            {
                zone.enabled = false;
                profile
                    .warnings
                    .push(format!("{key} — zone indisponible ou désactivée."));
            }
        }
        profile
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > LIMIT {
            return Err(INVALID.into());
        }
        let data: Self = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        let p = &data.profile;
        if data.version != 1 || !p.portable() || !data.archive.valid(p) {
            return Err(INVALID.into());
        }
        Ok(data)
    }

    pub(crate) fn checked_bytes(&self) -> Result<Vec<u8>, String> {
        let bytes = serde_json::to_vec(self).map_err(|_| INVALID)?;
        Self::decode(&bytes)?;
        Ok(bytes)
    }

    fn write(&self, dir: &Path) -> Result<(), String> {
        let bytes = self.checked_bytes()?;
        check_file(dir)?;
        studio::safe_write(dir, FILE, &bytes)
    }

    pub fn persist(&self) -> Result<(), String> {
        self.write(&studio::folder(true)?)
    }
}

/// Le mode autonome ne doit pas bloquer une disposition portable en l’absence de SignalRGB.
pub(crate) fn live_constraints() -> Result<Option<Profile>, String> {
    match winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(profile::ROOT) {
        Ok(root) => profile::installed_at(&root).map(Some),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Profil SignalRGB inaccessible.".into()),
    }
}

fn check_file(dir: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(dir.join(FILE)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Ok(m) if m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => Ok(true),
        _ => Err(INVALID.into()),
    }
}

fn read(dir: &Path) -> Result<Option<Snapshot>, String> {
    if !check_file(dir)? {
        return Ok(None);
    }
    let _dirs = crate::local_file::check(&dir.join(FILE), ".json").map_err(|_| INVALID)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(dir.join(FILE))
        .map_err(|_| INVALID)?;
    Snapshot::decode(&bounded_read(&file, LIMIT)?).map(Some)
}

fn bounded_read(file: &fs::File, maximum: usize) -> Result<Vec<u8>, String> {
    let meta = file.metadata().map_err(|_| INVALID)?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || meta.len() > maximum as u64
    {
        return Err(INVALID.into());
    }
    let mut bytes = Vec::new();
    file.take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > maximum {
        return Err(INVALID.into());
    }
    Ok(bytes)
}

pub fn saved() -> Result<Option<Snapshot>, String> {
    read(&studio::folder(false)?)
}

fn remove(dir: &Path) -> Result<(), String> {
    if check_file(dir)? {
        let _dirs = crate::local_file::check(&dir.join(FILE), ".json").map_err(|_| INVALID)?;
        fs::remove_file(dir.join(FILE)).map_err(|_| "Retrait de la copie SignalRGB impossible.")?;
    }
    Ok(())
}

pub fn forget() -> Result<(), String> {
    remove(&studio::folder(false)?)
}
