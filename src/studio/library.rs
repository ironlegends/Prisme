//! Profils enregistrés : lecture, écriture sûre, import, export et liste de lecture.
use super::*;

pub const FILE: &str = "collections.json";

pub(super) const LIMIT: u64 = 4 * 1024 * 1024;

pub(super) const INVALID: &str = "Profils ou macros illisibles. Fichiers conservés.";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub name: String,
    pub look: Look,
}

impl Saved {
    const MAX_SIZE: u64 = 512 * 1024;

    pub(super) fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > Self::MAX_SIZE {
            return Err("Le profil dépasse 512 Kio.".into());
        }
        let data: Self =
            serde_json::from_slice(bytes).map_err(|_| "Format de profil Prisme invalide.")?;
        if !data.valid() {
            return Err("Vérifie le nom et les réglages du profil.".into());
        }
        Ok(data)
    }

    pub fn import(path: &Path) -> Result<Self, String> {
        let bytes = crate::local_file::read(path, ".prisme.json", Self::MAX_SIZE)
            .map_err(|_| "Sélectionne un fichier .prisme.json local.")?;
        Self::decode(&bytes)
    }

    pub fn export(&self, dir: &Path) -> Result<String, String> {
        let data = serde_json::to_vec_pretty(self).map_err(|_| "Échec de l’export (JSON).")?;
        Self::decode(&data)?;
        let slug: String = self
            .name
            .chars()
            .map(|ch| if ch.is_alphanumeric() { ch } else { '-' })
            .collect();
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "Échec de l’export (clock).")?
            .as_millis();
        let name = format!("Prisme-{slug}-{millis}.prisme.json");
        let path = dir.join(&name);
        let _dirs = crate::local_file::check(&path, ".prisme.json")
            .map_err(|_| "Création du fichier local impossible.")?;
        let mut file =
            fs::File::create_new(&path).map_err(|_| "Création du fichier local impossible.")?;
        if let Err(e) = file.write_all(&data).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(path);
            return Err(format!("Échec de l’export ({e})."));
        }
        Ok(name)
    }

    pub(super) fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.chars().count() <= 32
            && !self.name.chars().any(char::is_control)
            && self.look.valid()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    version: u8,
    #[serde(default)]
    pub startup: Option<Arc<Look>>,
    // Une écriture prépare un brouillon qui partage les profils inchangés.
    pub slots: Vec<Option<Arc<Saved>>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    excluded: BTreeSet<usize>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            version: 1,
            startup: None,
            slots: vec![None; 3],
            excluded: BTreeSet::new(),
        }
    }
}

impl Library {
    pub fn can_advance(&self, page: usize) -> bool {
        let remaining = &self.slots[page * 3..];
        remaining.len() > 3 || remaining.iter().any(Option::is_some)
    }

    pub fn profile(&self, i: usize) -> Option<&Saved> {
        self.slots.get(i)?.as_deref()
    }

    pub fn profiles(&self) -> impl Iterator<Item = (usize, &Saved)> {
        (0..self.slots.len()).filter_map(|i| {
            self.profile(i)
                .filter(|p| !p.look.scene.retired())
                .map(|p| (i, p))
        })
    }

    pub fn automatic(&self, i: usize) -> Option<&Saved> {
        self.profile(i).filter(|p| !p.look.scene.needs_consent())
    }

    pub fn automatic_profiles(&self) -> impl Iterator<Item = (usize, &Saved)> {
        self.profiles()
            .filter(|(_, p)| !p.look.scene.needs_consent())
    }

    pub fn in_playlist(&self, i: usize) -> bool {
        self.automatic(i).is_some_and(|p| !p.look.scene.retired()) && !self.excluded.contains(&i)
    }

    pub fn toggle_playlist(&mut self, i: usize) -> Result<(), String> {
        let p = self.profile(i).ok_or("Profil introuvable.")?;
        if p.look.scene.needs_consent() || p.look.scene.retired() {
            return Err("Cette source doit être activée manuellement.".into());
        }
        if !self.excluded.remove(&i) {
            self.excluded.insert(i);
        }
        Ok(())
    }

    pub fn rename(&mut self, i: usize, name: &str) -> Result<(), String> {
        let look = &self.profile(i).ok_or("Profil introuvable.")?.look;
        self.set(i, name, look.clone())
    }

    pub fn remove(&mut self, i: usize) -> Result<(), String> {
        self.slots
            .get_mut(i)
            .and_then(Option::take)
            .ok_or("Profil introuvable.")?;
        self.excluded.remove(&i);
        Ok(())
    }

    pub fn set(&mut self, i: usize, name: &str, look: Look) -> Result<(), String> {
        let saved = Saved {
            name: name.trim().into(),
            look,
        };
        if !saved.valid() {
            return Err("Choisis un nom de 1 à 32 caractères et des réglages valides.".into());
        }
        *self.slots.get_mut(i).ok_or("Cet emplacement est vide.")? = Some(Arc::new(saved));
        Ok(())
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > LIMIT {
            return Err(INVALID.into());
        }
        let v: Self = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        if v.version != 1
            || v.startup
                .as_ref()
                .is_some_and(|s| !s.valid() || s.scene.needs_consent())
            || v.slots.is_empty()
            || !v.slots.len().is_multiple_of(3)
            || !v.slots.iter().flatten().all(|p| p.valid())
            || v.excluded.iter().any(|&i| v.profile(i).is_none())
        {
            return Err(INVALID.into());
        }
        Ok(v)
    }

    pub(super) fn read(dir: &Path) -> Result<Self, String> {
        let mut bytes = vec![];
        let path = dir.join(FILE);
        match fs::File::open(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Lecture impossible ({e}).")),
            Ok(file) => file
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?,
        };
        Self::decode(&bytes)
    }

    pub(super) fn write(&self, dir: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|_| INVALID)?;
        Self::decode(&bytes)?;
        safe_write(dir, FILE, &bytes)
    }

    pub fn load() -> Result<Self, String> {
        Self::read(&folder(false)?)
    }

    pub fn commit(&mut self, next: Self) -> Result<(), String> {
        next.write(&folder(true)?)?;
        *self = next;
        Ok(())
    }
}

pub fn folder(create: bool) -> Result<PathBuf, String> {
    let root =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Dossier local inaccessible.")?);
    if !root.is_absolute() {
        return Err("Dossier local inaccessible.".into());
    }
    let path = root.join(if cfg!(all(feature = "mobile-studio-pilot", not(test))) {
        "PrismeMobilePilot"
    } else {
        "Prisme"
    });
    let _dirs = crate::local_file::check(&path, "").map_err(|_| "Dossier local inaccessible.")?;
    if create
        && let Err(e) = fs::create_dir(&path)
        && e.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(e.to_string());
    }
    use std::os::windows::fs::MetadataExt;
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_dir() && meta.file_attributes() & 0x400 == 0 => {}
        Err(e) if !create && e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err("Fichier ou dossier redirigé ou incompatible.".into()),
    }
    Ok(path)
}

pub fn safe_write(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    if name.contains(['/', '\\']) {
        return Err("Dossier local inaccessible.".into());
    }
    let dirs =
        crate::local_file::check(&dir.join(name), "").map_err(|_| "Dossier local inaccessible.")?;
    let temp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp).map_err(|e| e.to_string())?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) =
        result.and_then(|_| crate::local_file::replace_in_place(&temp, &dir.join(name), dirs))
    {
        let _ = fs::remove_file(temp);
        return Err(format!("Enregistrement impossible ({e})."));
    }
    Ok(())
}
