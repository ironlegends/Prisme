//! Instantanés locaux indépendants de profile.json et de tout accès matériel.
use crate::{local_file, studio};
use std::io::ErrorKind;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::{
    fs::{self, File},
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
};
mod data;
mod physical;
mod review;
mod transaction;
use data::{Archive, Target};
use review::Plan;
pub(crate) use review::Preview;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const BAD: &str = "Invalid or incompatible snapshot data.";
pub(crate) const FULL: &str = "All snapshot slots are occupied.";
pub(crate) const EMPTY: &str = "No recoverable data.";
pub(crate) const CAPACITY: u8 = 16;
const SEALED_LIMIT: u64 = data::LIMIT as u64 + 65536;

const BUSY: &str = "Close Prisme before restoring data.";
const PENDING: &str = "Run Prisme.exe --recover-snapshot --confirm before opening Prisme.";
const JOURNAL: &str = ".prisme-restore-v1.dpapi";
const COMMITTED: &str = ".prisme-committed-v1.dpapi";
const LOCK: &str = ".prisme-data.lock";

fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path),Err(e) if e.kind()==ErrorKind::NotFound)
}

fn claim(dir: &Path, exclusive: bool, recovery: bool) -> Result<File, String> {
    let path = dir.join(LOCK);
    let _held = local_file::check(&path, ".lock").map_err(|_| BUSY)?;
    // Un partage en lecture autorise une autre consultation mais aucune écriture
    // ni suppression. Une ouverture exclusive échoue immédiatement en cas de conflit.
    if absent(&path) {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => (),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(_) => return Err(BUSY.into()),
        }
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .write(exclusive)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(if exclusive { 0 } else { FILE_SHARE_READ })
        .open(&path)
        .map_err(|_| BUSY)?;
    let m = file.metadata().map_err(|_| BUSY)?;
    if !m.is_file() || m.len() != 0 || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(BUSY.into());
    }
    if !recovery {
        ready(dir)?;
    }
    Ok(file)
}

// Un profil indisponible ou un dossier sans droit de création ne doit pas
// empêcher une consultation, sauf si une restauration reste à terminer.
pub(crate) fn session() -> Result<Option<File>, String> {
    let Ok(dir) = studio::folder(false) else {
        return Ok(None);
    };
    if absent(&dir) && studio::folder(true).is_err() {
        return Ok(None);
    }
    match claim(&dir, false, false) {
        Ok(guard) => Ok(Some(guard)),
        Err(_) if absent(&dir.join(LOCK)) && ready(&dir).is_ok() => Ok(None),
        Err(e) => Err(e),
    }
}

fn exclusive(dir: &Path, recovery: bool) -> Result<File, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    #[cfg(feature = "studio-lab")]
    let class = windows_sys::w!("PrismeLabIsolated");
    #[cfg(not(feature = "studio-lab"))]
    let class = windows_sys::w!("PrismeAuroraLocal");
    let guard = claim(dir, true, recovery)?;
    // SAFETY: classe UTF-16 statique, aucun accès au contenu de la fenêtre.
    // Les versions antérieures au verrou peuvent encore avoir une fenêtre ouverte.
    if !unsafe { FindWindowW(class, std::ptr::null()) }.is_null() {
        return Err(BUSY.into());
    }
    Ok(guard)
}

pub(crate) fn mutation() -> Result<File, String> {
    exclusive(&studio::folder(true)?, false)
}

pub(crate) fn cli(op: &str, tail: &[String]) -> Result<serde_json::Value, String> {
    if op == "--create-snapshot" && tail.is_empty() {
        let _guard = mutation()?;
        return Ok(json!(create(&studio::folder(false)?)?));
    }
    let dir = studio::folder(false)?;
    let _guard = match op {
        "--restore-snapshot" => Some(exclusive(&dir, false)?),
        "--recover-snapshot" => Some(exclusive(&dir, true)?),
        _ => None,
    };
    dispatch(&dir, op, tail)
}
fn ready(dir: &Path) -> Result<(), String> {
    if !absent(&dir.join(JOURNAL)) || !absent(&dir.join(COMMITTED)) {
        return Err(PENDING.into());
    }
    Ok(())
}

#[derive(Serialize)]
pub(crate) struct Slot {
    pub slot: u8,
    pub created: Option<u64>,
    pub files: usize,
    #[serde(skip)]
    stamp: Option<review::Digest>,
}

pub(crate) struct Retired {
    path: std::path::PathBuf,
    stamp: review::Digest,
}

fn checked(path: &Path) -> Result<(Archive, review::Digest), String> {
    let sealed = local_file::read(path, ".dpapi", SEALED_LIMIT).map_err(|_| BAD)?;
    let plain = crate::cooling::dpapi(&sealed, false).map_err(|_| BAD)?;
    Ok((Archive::decode(&plain)?, review::digest(&sealed)?))
}

pub(crate) fn retire(dir: &Path, slot: &Slot) -> Result<Retired, String> {
    ready(dir)?;
    let source = path(dir, slot.slot)?;
    let stamp = slot.stamp.ok_or(BAD)?;
    if checked(&source)?.1 != stamp {
        return Err(BAD.into());
    }
    let trash = dir.join("snapshot-trash");
    let held = local_file::check(&trash, "").map_err(|_| BAD)?;
    if let Err(e) = fs::create_dir(&trash)
        && e.kind() != ErrorKind::AlreadyExists
    {
        return Err(BAD.into());
    }
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| BAD)?
        .as_nanos();
    let path = trash.join(format!("snapshot-{:02}-{n}.dpapi", slot.slot));
    physical::relocate(&source, &path, stamp, SEALED_LIMIT as usize)?;
    drop(held);
    Ok(Retired { path, stamp })
}

pub(crate) fn undo(dir: &Path, retired: &Retired) -> Result<u8, String> {
    ready(dir)?;
    if retired.path.parent() != Some(dir.join("snapshot-trash").as_path())
        || checked(&retired.path)?.1 != retired.stamp
    {
        return Err(BAD.into());
    }
    for slot in 1..=CAPACITY {
        let target = path(dir, slot)?;
        if absent(&target) {
            physical::relocate(&retired.path, &target, retired.stamp, SEALED_LIMIT as usize)?;
            return Ok(slot);
        }
    }
    Err(FULL.into())
}

pub(crate) fn list(dir: &Path) -> Result<Vec<Slot>, String> {
    ready(dir)?;
    let mut slots = Vec::new();
    for slot in 1..=CAPACITY {
        if absent(&path(dir, slot)?) {
            continue;
        }
        let data = checked(&path(dir, slot)?).ok();
        slots.push(Slot {
            slot,
            created: data.as_ref().map(|(a, _)| a.created),
            files: data.as_ref().map_or(0, |(a, _)| a.entries.len()),
            stamp: data.map(|(_, hash)| hash),
        });
    }
    slots.sort_by_key(|s| std::cmp::Reverse((s.created, s.slot)));
    Ok(slots)
}

pub(crate) fn inspect(dir: &Path, slot: u8) -> Result<Preview, String> {
    Ok(Plan::read(dir, slot)?.preview)
}

fn number(s: &str) -> Result<u8, String> {
    s.parse::<u8>()
        .ok()
        .filter(|v| (1..=CAPACITY).contains(v) && v.to_string() == s)
        .ok_or_else(|| BAD.into())
}

fn dispatch(dir: &Path, op: &str, tail: &[String]) -> Result<Value, String> {
    match (op, tail) {
        ("--list-snapshots", []) => Ok(json!({"snapshots":list(dir)?})),
        ("--inspect-snapshot", [slot]) => Ok(json!(inspect(dir, number(slot)?)?)),
        ("--restore-snapshot", [slot, confirm, code]) if confirm == "--confirm" => {
            transaction::restore(dir, number(slot)?, code)
        }
        ("--recover-snapshot", [confirm]) if confirm == "--confirm" => transaction::recover(dir),
        _ => Err("Invalid snapshot command.".into()),
    }
}

fn path(dir: &Path, slot: u8) -> Result<std::path::PathBuf, String> {
    if !(1..=CAPACITY).contains(&slot) {
        return Err(BAD.into());
    }
    Ok(dir.join(format!("snapshot-{slot:02}.dpapi")))
}

#[cfg(test)]
fn read(dir: &Path, slot: u8) -> Result<Archive, String> {
    Ok(checked(&path(dir, slot)?)?.0)
}

fn save(dir: &Path, archive: &Archive) -> Result<Slot, String> {
    if archive.entries.is_empty() {
        return Err(EMPTY.into());
    }
    let plain = serde_json::to_vec(archive).map_err(|_| BAD)?;
    Archive::decode(&plain)?;
    let sealed = crate::cooling::dpapi(&plain, true).map_err(|_| BAD)?;
    if sealed.len() as u64 > SEALED_LIMIT {
        return Err(BAD.into());
    }
    for slot in 1..=CAPACITY {
        let target = path(dir, slot)?;
        if absent(&target) {
            physical::publish(&target, &sealed)?;
            let (stored, stamp) = checked(&target)?;
            if stamp != review::digest(&sealed)? || stored.entries != archive.entries {
                return Err(BAD.into());
            }
            return Ok(Slot {
                slot,
                files: stored.entries.len(),
                created: Some(stored.created),
                stamp: Some(stamp),
            });
        }
    }
    Err(FULL.into())
}

pub(crate) fn create(dir: &Path) -> Result<Slot, String> {
    ready(dir)?;
    let (data, baseline) = Archive::scan(dir)?;
    if baseline != Archive::scan(dir)?.1 {
        return Err(BUSY.into());
    }
    save(dir, &data)
}

#[cfg(test)]
mod tests;
