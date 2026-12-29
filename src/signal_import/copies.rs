//! Copies nommées indépendantes de la copie de travail et de la bibliothèque de scènes.
use super::*;
use std::{io::Write, os::windows::io::AsRawHandle};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_INFO, FILE_GENERIC_READ, FileDispositionInfo,
    SetFileInformationByHandle,
};

pub const CAPACITY: usize = 16;
const NAMED_LIMIT: usize = LIMIT + 256;
const NAME_ERROR: &str = "Choisis un nom unique de 1 à 32 caractères.";
const CHANGED: &str = "Copie modifiée";
const WRITE_ERROR: &str = "Création du fichier local impossible.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named<T> {
    name: String,
    snapshot: T,
}

struct Entry {
    slot: usize,
    name: String,
    bytes: Vec<u8>,
}

fn file_name(slot: usize) -> String {
    format!("signalrgb-copy-{:02}.json", slot + 1)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.chars().count() <= 32
        && !name.contains(['/', '\\'])
        && !name.contains(char::is_control)
        && !name.contains([
            '\u{2028}', '\u{2029}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}',
            '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
        ])
}

fn open(path: &Path) -> Result<fs::File, String> {
    let _dirs = crate::local_file::check(path, ".json").map_err(|_| INVALID)?;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| INVALID.into())
}

fn create(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let _dirs = crate::local_file::check(path, ".json").map_err(|_| WRITE_ERROR)?;
    let mut file = fs::File::create_new(path).map_err(|_| WRITE_ERROR)?;
    if file.write_all(bytes).and_then(|_| file.sync_all()).is_err() {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(WRITE_ERROR.into());
    }
    Ok(())
}

fn unpack(bytes: &[u8]) -> Result<Named<Snapshot>, String> {
    let item: Named<Snapshot> = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    if !valid_name(&item.name) {
        return Err(INVALID.into());
    }
    item.snapshot.checked_bytes()?;
    Ok(item)
}

/// Les instantanés du studio excluent aussi les anciennes permissions de référence.
pub(crate) fn for_backup(bytes: &[u8], named: bool) -> Result<Vec<u8>, String> {
    if !named {
        let mut profile = Snapshot::decode(bytes)?;
        profile.archive.strip_permissions();
        return profile.checked_bytes();
    }
    let mut item = unpack(bytes)?;
    item.snapshot.archive.strip_permissions();
    let output = serde_json::to_vec(&item).map_err(|_| INVALID)?;
    unpack(&output)?;
    Ok(output)
}

#[derive(Default)]
pub(crate) struct Shelf {
    entries: Vec<Entry>,
    used: [bool; CAPACITY],
}

impl Shelf {
    pub fn read(dir: &Path) -> Result<Self, String> {
        let mut shelf = Self::default();
        for slot in 0..CAPACITY {
            let path = dir.join(file_name(slot));
            match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(_) => return Err(INVALID.into()),
                Ok(_) => shelf.used[slot] = true,
            }
            let Ok(bytes) = open(&path).and_then(|file| bounded_read(&file, NAMED_LIMIT)) else {
                continue;
            };
            if let Ok(item) = unpack(&bytes) {
                shelf.entries.push(Entry {
                    slot,
                    name: item.name,
                    bytes,
                });
            }
        }
        Ok(shelf)
    }
    pub fn has_invalid(&self) -> bool {
        self.used.iter().filter(|v| **v).count() != self.entries.len()
    }
    pub fn full(&self) -> bool {
        self.used.iter().all(|v| *v)
    }
    pub fn names(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect()
    }
    pub fn save(&mut self, dir: &Path, name: &str, snapshot: &Snapshot) -> Result<usize, String> {
        let name = name.trim();
        if !valid_name(name)
            || self
                .entries
                .iter()
                .any(|e| e.name.to_lowercase() == name.to_lowercase())
        {
            return Err(NAME_ERROR.into());
        }
        let slot = self
            .used
            .iter()
            .position(|v| !*v)
            .ok_or("Les 16 emplacements sont occupés.")?;
        let item = Named {
            name: name.to_owned(),
            snapshot,
        };
        let bytes = serde_json::to_vec(&item).map_err(|_| INVALID)?;
        if bytes.len() > NAMED_LIMIT {
            return Err(INVALID.into());
        }
        unpack(&bytes)?;
        create(&dir.join(file_name(slot)), &bytes)?;
        self.used[slot] = true;
        self.entries.push(Entry {
            slot,
            name: item.name,
            bytes,
        });
        Ok(self.entries.len() - 1)
    }
    pub fn snapshot(&self, index: usize) -> Result<Snapshot, String> {
        let entry = self.entries.get(index).ok_or(INVALID)?;
        Ok(unpack(&entry.bytes)?.snapshot)
    }
    pub fn current(&self, dir: &Path, index: usize) -> Result<Snapshot, String> {
        let entry = self.entries.get(index).ok_or(INVALID)?;
        let file = open(&dir.join(file_name(entry.slot)))?;
        if bounded_read(&file, NAMED_LIMIT)? != entry.bytes {
            return Err(CHANGED.into());
        }
        self.snapshot(index)
    }
    pub fn export(&self, dir: &Path, index: usize) -> Result<String, String> {
        let bytes = self.snapshot(index)?.checked_bytes()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| WRITE_ERROR)?
            .as_millis();
        for n in 1..=CAPACITY {
            let name = format!("Prisme-{now}-{n}.signalrgb.json");
            let path = dir.join(&name);
            if fs::symlink_metadata(&path).is_ok() {
                continue;
            }
            create(&path, &bytes)?;
            return Ok(name);
        }
        Err(WRITE_ERROR.into())
    }
    pub fn delete(&mut self, dir: &Path, index: usize) -> Result<(), String> {
        let entry = self.entries.get(index).ok_or(INVALID)?;
        let path = dir.join(file_name(entry.slot));
        let _dirs = crate::local_file::check(&path, ".json").map_err(|_| CHANGED)?;
        let file = fs::OpenOptions::new()
            .access_mode(FILE_GENERIC_READ | DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(0)
            .open(path)
            .map_err(|_| CHANGED)?;
        if bounded_read(&file, NAMED_LIMIT)? != entry.bytes {
            return Err(CHANGED.into());
        }
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: la suppression cible exclusivement le fichier ouvert et comparé,
        // sans nouvelle résolution du chemin après avoir vérifié son contenu.
        if unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::from_ref(&info).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        } == 0
        {
            return Err("Retrait de la copie SignalRGB impossible.".into());
        }
        drop(file);
        self.used[entry.slot] = false;
        self.entries.remove(index);
        Ok(())
    }
}

// Les archives portables ne transportent ni nom personnel ni autorisation.
// Refuser les partages, espaces de noms spéciaux, flux NTFS et redirections
// avant d’ouvrir un fichier choisi dans la boîte de dialogue.
pub(crate) fn import(path: &Path) -> Result<Snapshot, String> {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(INVALID)?
        .to_ascii_lowercase();
    if file_name != FILE && !file_name.ends_with(".signalrgb.json") {
        return Err(INVALID.into());
    }
    let data = crate::local_file::read(path, ".json", LIMIT as u64).map_err(|_| INVALID)?;
    Snapshot::decode(&data)
}
