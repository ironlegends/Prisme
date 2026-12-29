//! The caller validates the file chosen for a local read or a new export.
use super::*;
use crate::i18n::tr;
use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::UI::Controls::Dialogs::*;

pub(super) fn dialog_title(heading: &str, action: &str) -> String {
    format!("Prisme · {} · {}", tr(heading), tr(action))
}

pub(super) fn choose(
    hwnd: HWND,
    save: bool,
    heading: &str,
    suffix: &str,
) -> Result<Option<PathBuf>, String> {
    let action = if save { "Exporter" } else { "Importer" };
    choose_as(hwnd, save, action, heading, suffix)
}

/// `action` nomme l’intention affichée dans le titre : Importer, Exporter ou Aperçu.
pub(super) fn choose_as(
    hwnd: HWND,
    save: bool,
    action: &str,
    heading: &str,
    suffix: &str,
) -> Result<Option<PathBuf>, String> {
    let filter = format!("Prisme · *{suffix}\0*{suffix}\0");
    let Some(mut path) = pick(
        hwnd,
        save,
        &dialog_title(heading, action),
        &filter,
        None,
        OFN_NOTESTFILECREATE,
        UNAVAILABLE,
    )?
    else {
        return Ok(None);
    };
    if save
        && !path
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(suffix)
    {
        path.as_mut_os_string().push(suffix);
    }
    Ok(Some(path))
}

const UNAVAILABLE: &str = "Sélecteur de fichier indisponible.";

pub(super) fn open(
    hwnd: HWND,
    title: &str,
    filter: &str,
    folder: Option<&Path>,
    incomplete: &str,
) -> Result<Option<PathBuf>, String> {
    pick(hwnd, false, &tr(title), filter, folder, 0, incomplete)
}

fn pick(
    hwnd: HWND,
    save: bool,
    title: &str,
    filter: &str,
    folder: Option<&Path>,
    flags: u32,
    incomplete: &str,
) -> Result<Option<PathBuf>, String> {
    let mut buf = vec![0u16; 32768];
    let title = wide(title);
    let filter = wide(filter);
    let folder = folder.map(|path| wide(&path.to_string_lossy()));
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: title.as_ptr(),
        lpstrInitialDir: folder.as_ref().map_or(std::ptr::null(), |dir| dir.as_ptr()),
        Flags: OFN_DONTADDTORECENT
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_EXPLORER
            | OFN_NODEREFERENCELINKS
            | flags
            | if save { 0 } else { OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    // SAFETY: les tampons UTF-16 appartiennent à ce fil jusqu’au retour du dialogue.
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    let error = (ok == 0).then(|| unsafe { CommDlgExtendedError() });
    picked_path(&buf, error, incomplete)
}

fn picked_path(
    buf: &[u16],
    error: Option<u32>,
    incomplete: &str,
) -> Result<Option<PathBuf>, String> {
    match error {
        Some(0) => Ok(None),
        Some(_) => Err(UNAVAILABLE.into()),
        None => {
            let end = buf.iter().position(|&word| word == 0).ok_or(incomplete)?;
            Ok(Some(std::ffi::OsString::from_wide(&buf[..end]).into()))
        }
    }
}

#[cfg(test)]
#[test]
fn selection_preserves_unicode_and_separates_cancel_from_errors() {
    let path = PathBuf::from(r"C:\Prisme\lumière.prisme.json");
    let mut data = wide(path.to_str().unwrap());
    data.push(42);
    assert_eq!(picked_path(&data, None, "incomplet"), Ok(Some(path)));
    assert_eq!(picked_path(&[], Some(0), "incomplet"), Ok(None));
    assert_eq!(
        picked_path(&[], Some(1), "incomplet"),
        Err("Sélecteur de fichier indisponible.".into())
    );
    assert_eq!(
        picked_path(&[42], None, "incomplet"),
        Err("incomplet".into())
    );
}
