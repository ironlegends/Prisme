//! One bounded Toolhelp snapshot. A partial enumeration never establishes absence.
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::{
    Foundation::{ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE},
    System::{Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId},
};

pub(crate) fn session(pid: u32) -> Option<u32> {
    let mut id = 0;
    // SAFETY: the out-parameter lives through the synchronous call.
    (unsafe { ProcessIdToSessionId(pid, &mut id) } != 0).then_some(id)
}

pub(crate) fn visit(mut f: impl FnMut(&PROCESSENTRY32W) -> Option<()>) -> Result<(), &'static str> {
    // SAFETY: taille exigée par Toolhelp, tampon UTF-16 borné, fermeture unique du cliché.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err("Liste des processus indisponible");
        }
        let handle = OwnedHandle::from_raw_handle(snap);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(handle.as_raw_handle(), &mut entry) == 0 {
            return Err("Liste des processus illisible");
        }
        loop {
            f(&entry).ok_or("Liste des processus illisible")?;
            if Process32NextW(handle.as_raw_handle(), &mut entry) == 0 {
                return if GetLastError() == ERROR_NO_MORE_FILES {
                    Ok(())
                } else {
                    Err("Liste des processus incomplète")
                };
            }
        }
    }
}
