//! Mutation du fichier déjà ouvert et vérifié, sans résolution ultérieure de la source.
use super::*;
use review::{Digest, digest};
use std::{
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, io::AsRawHandle},
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_GENERIC_READ,
    FILE_GENERIC_WRITE, FILE_RENAME_INFO, FILE_SHARE_WRITE, FileDispositionInfo, FileRenameInfo,
    SetFileInformationByHandle,
};

fn pin_for_rename(held: &mut [File], parent: &Path) -> Result<(), String> {
    // Même discipline que local_file::replace_in_place pour le répertoire immédiat.
    *held.last_mut().ok_or(BAD)? = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(parent)
        .map_err(|_| BAD)?;
    Ok(())
}

fn discard(file: &File, delete: bool) -> Result<(), String> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: delete };
    // SAFETY: le fichier est ouvert en exclusivité et son handle reste vivant.
    let ok = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(BAD.into());
    }
    Ok(())
}

// Le journal ne contient que l’empreinte de l’identité Windows. Un contenu
// identique ne suffit jamais pour retirer un fichier pendant une reprise.
fn identity(file: &File) -> Result<Digest, String> {
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ID_INFO, FileIdInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx,
    };
    let mut links = BY_HANDLE_FILE_INFORMATION::default();
    let mut info = FILE_ID_INFO::default();
    // SAFETY: handle vivant, structures de sortie de taille et type Win32 exacts.
    let ok = unsafe {
        GetFileInformationByHandle(file.as_raw_handle(), &mut links) != 0
            && GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                std::ptr::from_mut(&mut info).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            ) != 0
    };
    if !ok || links.nNumberOfLinks != 1 || info.FileId.Identifier == [0; 16] {
        return Err(BAD.into());
    }
    let mut bytes = [0u8; 24];
    bytes[..8].copy_from_slice(&info.VolumeSerialNumber.to_le_bytes());
    bytes[8..].copy_from_slice(&info.FileId.Identifier);
    digest(&bytes)
}

pub(super) fn id_at(path: &Path) -> Result<Digest, String> {
    let _held = local_file::check(path, "").map_err(|_| BAD)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|_| BAD)?;
    let m = file.metadata().map_err(|_| BAD)?;
    if !m.is_file() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(BAD.into());
    }
    identity(&file)
}

// L’identité de chaque brouillon est connue et journalisée avant que son
// nom de travail soit publié. Une coupure pendant l’écriture ferme le handle
// et le système supprime le brouillon encore marqué pour suppression.
pub(super) struct Draft {
    file: File,
    target: std::path::PathBuf,
    pub id: Digest,
}
impl Draft {
    pub(super) fn reserve(target: &Path) -> Result<Self, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let _held = local_file::check(target, "").map_err(|_| BAD)?;
        let parent = target.parent().ok_or(BAD)?;
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| BAD)?
            .as_nanos();
        let path = parent.join(format!(".prisme-{}-{n}-{seq}.tmp", std::process::id()));
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(0)
            .open(path)
            .map_err(|_| BAD)?;
        let id = identity(&file);
        discard(&file, true)?;
        Ok(Self {
            file,
            target: target.to_path_buf(),
            id: id?,
        })
    }
    pub(super) fn publish(mut self, bytes: &[u8]) -> Result<(), String> {
        let mut held = local_file::check(&self.target, "").map_err(|_| BAD)?;
        self.file
            .write_all(bytes)
            .and_then(|_| self.file.sync_all())
            .map_err(|_| BAD)?;
        pin_for_rename(&mut held, self.target.parent().ok_or(BAD)?)?;
        discard(&self.file, false)?;
        if let Err(e) = rename(&self.file, &self.target) {
            discard(&self.file, true)?;
            return Err(e);
        }
        Ok(())
    }
}

pub(super) fn publish(target: &Path, bytes: &[u8]) -> Result<(), String> {
    Draft::reserve(target)?.publish(bytes)
}

pub(super) fn relocate(
    path: &Path,
    to: &Path,
    expected: Digest,
    limit: usize,
) -> Result<(), String> {
    verified_modify(path, Some(to), expected, limit, None)
}

pub(super) fn owned(
    path: &Path,
    to: Option<&Path>,
    expected: Digest,
    limit: usize,
    id: Digest,
) -> Result<(), String> {
    verified_modify(path, to, expected, limit, Some(id))
}

fn verified_modify(
    path: &Path,
    to: Option<&Path>,
    expected: Digest,
    limit: usize,
    id: Option<Digest>,
) -> Result<(), String> {
    let mut held = local_file::check(path, "").map_err(|_| BAD)?;
    let file = fs::OpenOptions::new()
        .access_mode(FILE_GENERIC_READ | DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(0)
        .open(path)
        .map_err(|_| BAD)?;
    let m = file.metadata().map_err(|_| BAD)?;
    if !m.is_file()
        || m.len() > limit as u64
        || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Err(BAD.into());
    }
    let mut bytes = Vec::new();
    (&file)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() > limit || digest(&bytes)? != expected {
        return Err(BAD.into());
    }
    if let Some(id) = id
        && identity(&file)? != id
    {
        return Err(PENDING.into());
    }
    if let Some(target) = to {
        let parent = target.parent().ok_or(BAD)?;
        let mut destination = local_file::check(target, "").map_err(|_| BAD)?;
        pin_for_rename(&mut destination, parent)?;
        // La corbeille est un enfant direct. Pour rétablir une copie,
        // l’ancêtre commun doit aussi autoriser le renommage.
        if path.starts_with(parent) {
            let count = destination.len();
            pin_for_rename(held.get_mut(..count).ok_or(BAD)?, parent)?;
        }
        rename(&file, target)
    } else if id.is_some() {
        discard(&file, true)
    } else {
        Err(PENDING.into())
    }
}

fn rename(file: &File, target: &Path) -> Result<(), String> {
    let name: Vec<u16> = target.as_os_str().encode_wide().collect();
    if name.len() > 32767 || name.contains(&0) {
        return Err(BAD.into());
    }
    let bytes = name.len() * size_of::<u16>();
    let size = size_of::<FILE_RENAME_INFO>() + bytes;
    let mut space = vec![0usize; size.div_ceil(size_of::<usize>())];
    let info = space.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: tampon aligné et initialisé à zéro (ReplaceIfExists = false).
    // L’espace supplémentaire contient le nom UTF-16 entier. Le noyau ne
    // conserve pas le tampon après l’appel synchrone.
    let ok = unsafe {
        (*info).FileNameLength = bytes as u32;
        let tail = space
            .as_mut_ptr()
            .cast::<u8>()
            .add(std::mem::offset_of!(FILE_RENAME_INFO, FileName));
        std::ptr::copy_nonoverlapping(name.as_ptr().cast::<u8>(), tail, bytes);
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileRenameInfo,
            info.cast(),
            size as u32,
        )
    };
    if ok == 0 {
        return Err(BAD.into());
    }
    Ok(())
}
