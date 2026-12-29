//! File exchange on fixed local volumes. Reject shares, device names, streams and junctions.
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
    time::Duration,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, GetFinalPathNameByHandleW,
};

/// Hold each verified directory until the final handle is open. Denying write
/// and delete sharing prevents an intermediate rename or reparse-point change.
pub fn check(path: &Path, suffix: &str) -> Result<Vec<fs::File>, ()> {
    ancestors(path, suffix, false)?.ok_or(())
}
fn ancestors(path: &Path, suffix: &str, feed: bool) -> Result<Option<Vec<fs::File>>, ()> {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(());
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(());
    };
    if parts.next() != Some(Component::RootDir)
        || parts.any(|part| {
            let Component::Normal(s) = part else {
                return true;
            };
            let s = s.to_string_lossy();
            let base = s
                .split('.')
                .next()
                .unwrap_or("")
                .trim_end()
                .to_ascii_uppercase();
            s.contains([':', '\0'])
                || s.ends_with([' ', '.'])
                || matches!(
                    base.as_str(),
                    "CON" | "AUX" | "PRN" | "NUL" | "CONIN$" | "CONOUT$"
                )
                || (base.starts_with("COM") || base.starts_with("LPT"))
                    && base.chars().count() == 4
                    && base.ends_with([
                        '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
                    ])
        })
        || !path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().ends_with(suffix))
    {
        return Err(());
    }
    let root = [u16::from(letter), 58, 92, 0];
    // SAFETY: chemin de racine UTF-16 terminé par zéro. DRIVE_FIXED = 3.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != 3 {
        return Err(());
    }
    let mut held = Vec::new();
    for ancestor in path
        .ancestors()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if held.len() >= 128 {
            return Err(());
        }
        // Un flux remplacé par renommage atomique exige le partage en écriture de son dossier
        // parent. La suppression reste refusée : aucun dossier tenu ne peut changer de chemin.
        let write = feed && path.parent() == Some(ancestor);
        let dir = match OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ | if write { FILE_SHARE_WRITE } else { 0 })
            .open(ancestor)
        {
            Ok(dir) => dir,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(()),
        };
        let meta = dir.metadata().map_err(|_| ())?;
        if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(());
        }
        held.push(dir);
    }
    Ok(Some(held))
}

/// Commit a flushed file in the same private settings folder. Windows needs
/// write sharing on the immediate parent for the rename. Take the second
/// handle before releasing the first, while the temporary file keeps the
/// directory non-empty. The directory itself remains protected from deletion.
pub fn replace_in_place(
    temp: &Path,
    target: &Path,
    mut held: Vec<fs::File>,
) -> std::io::Result<()> {
    let Some(dir) = target.parent().filter(|d| Some(*d) == temp.parent()) else {
        return Err(std::io::ErrorKind::InvalidInput.into());
    };
    let last = held.last_mut().ok_or(std::io::ErrorKind::InvalidInput)?;
    *last = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(dir)?;
    fs::rename(temp, target)
}

pub fn read(path: &Path, suffix: &str, limit: u64) -> Result<Vec<u8>, ()> {
    read_optional(path, suffix, limit)?.ok_or(())
}
pub fn read_optional(path: &Path, suffix: &str, limit: u64) -> Result<Option<Vec<u8>>, ()> {
    Ok(read_observed(path, suffix, limit, None)?.map(|(bytes, _)| bytes))
}

// Ask Windows for the normalized name of the object already open, not a second path lookup.
fn final_path(file: &fs::File) -> Result<PathBuf, ()> {
    let handle = file.as_raw_handle();
    // SAFETY: the file owns the handle throughout; a null buffer only requests the size.
    let size = unsafe { GetFinalPathNameByHandleW(handle, std::ptr::null_mut(), 0, 0) };
    if !(1..=32768).contains(&size) {
        return Err(());
    }
    let mut buf = vec![0u16; size as usize];
    // SAFETY: buf contains size writable UTF-16 code units.
    let len = unsafe { GetFinalPathNameByHandleW(handle, buf.as_mut_ptr(), size, 0) };
    if len == 0 || len >= size {
        return Err(());
    }
    Ok(std::ffi::OsString::from_wide(&buf[..len as usize]).into())
}

fn verify_feed_parent(file: &fs::File, dir: &fs::File) -> Result<(), ()> {
    (final_path(file)?.parent() == Some(final_path(dir)?.as_path()))
        .then_some(())
        .ok_or(())
}

/// Return bytes and freshness from the same handle. Checking age also denies concurrent writes.
pub(crate) fn read_observed(
    path: &Path,
    suffix: &str,
    limit: u64,
    max_age: Option<Duration>,
) -> Result<Option<(Vec<u8>, bool)>, ()> {
    let Some(directories) = ancestors(path, suffix, max_age.is_some())? else {
        return Ok(None);
    };
    let mut options = OpenOptions::new();
    options
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    if max_age.is_some() {
        options.share_mode(FILE_SHARE_READ);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    let meta = file.metadata().map_err(|_| ())?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || meta.len() > limit
    {
        return Err(());
    }
    if max_age.is_some() {
        verify_feed_parent(&file, directories.last().ok_or(())?)?;
    }
    let mut bytes = vec![];
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.len() as u64 > limit {
        return Err(());
    }
    let fresh = match max_age {
        Some(limit) => {
            meta.modified()
                .ok()
                .and_then(|t| t.elapsed().ok())
                .ok_or(())?
                <= limit
        }
        None => true,
    };
    Ok(Some((bytes, fresh)))
}
pub fn write_new(path: &Path, suffix: &str, bytes: &[u8]) -> Result<(), ()> {
    let _directories = check(path, suffix)?;
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(0)
        .open(path)
        .map_err(|_| ())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_file_allows_missing_parent_but_not_redirection_or_wrong_type() {
        let root = std::env::temp_dir().join(format!(
            "prisme-optional-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = root.join("app").join("light.ini");
        assert!(read_optional(&path, ".ini", 1024).unwrap().is_none());
        assert!(read_optional(Path::new(r"\\invalid\share\light.ini"), ".ini", 1024).is_err());
        assert!(read_optional(&root.join("../light.ini"), ".ini", 1024).is_err());
        fs::create_dir(&root).unwrap();
        let file = root.join("app");
        fs::write(&file, b"").unwrap();
        assert!(read_optional(&path, ".ini", 1024).is_err());
        fs::remove_file(file).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn directory_guard_prevents_parent_replacement_until_the_file_opens() {
        let root = std::env::temp_dir().join(format!(
            "prisme-check-parent-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let dir = root.join("one");
        let other = root.join("two");
        fs::create_dir(&dir).unwrap();
        let held = check(&dir.join("file.json"), ".json").unwrap();
        let moved = fs::rename(&dir, &other);
        drop(held);
        if moved.is_err() {
            fs::rename(&dir, &other).unwrap();
        }
        fs::remove_dir(other).unwrap();
        fs::remove_dir(root).unwrap();
        assert!(matches!(moved.unwrap_err().raw_os_error(), Some(5 | 32)));
    }
    #[test]
    fn feed_reads_let_a_publisher_rename_into_the_parent_but_not_move_it() {
        let root = std::env::temp_dir().join(format!("prisme-feed-{}", std::process::id()));
        let dir = root.join("feed");
        fs::create_dir_all(&dir).unwrap();
        let (temp, path) = (dir.join("feed.tmp"), dir.join("feed.json"));
        fs::write(&temp, b"{}").unwrap();
        let held = check(&path, ".json").unwrap();
        assert!(fs::rename(&temp, &path).is_err());
        drop(held);
        let held = ancestors(&path, ".json", true).unwrap().unwrap();
        fs::rename(&temp, &path).unwrap();
        let file = fs::File::open(&path).unwrap();
        verify_feed_parent(&file, held.last().unwrap()).unwrap();
        assert!(verify_feed_parent(&file, &held[held.len() - 2]).is_err());
        drop(file);
        assert!(fs::rename(&dir, root.join("moved")).is_err());
        drop(held);
        fs::remove_dir_all(root).unwrap();
    }
}
