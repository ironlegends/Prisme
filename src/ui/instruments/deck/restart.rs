//! Redémarrage à la demande, en dehors de la boucle graphique.
use super::owner;
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_CANCELLED, GetLastError, WAIT_OBJECT_0},
    System::{
        SystemInformation::GetSystemDirectoryW,
        Threading::{GetExitCodeProcess, WaitForSingleObject},
    },
    UI::Shell::*,
};

pub(super) const FAILED: &str = "Échec du redémarrage";
pub(super) type Result = std::result::Result<(), &'static str>;

pub(super) fn run(previous: Option<u32>) -> Result {
    let mut dir = [0; 261];
    // SAFETY: le tampon contient bien le nombre d’unités UTF-16 indiqué.
    let len = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), dir.len() as u32) } as usize;
    if len == 0 || len >= dir.len() {
        return Err(FAILED);
    }
    let path: Vec<_> = dir[..len]
        .iter()
        .copied()
        .chain(r"\WindowsPowerShell\v1.0\powershell.exe".encode_utf16())
        .chain([0])
        .collect();
    // Script intégré au binaire, sans paramètre provenant du profil ni fichier externe.
    let args: Vec<_> = concat!(
        "-NoProfile -NonInteractive -WindowStyle Hidden -Command \"",
        include_str!("task.ps1"),
        "\n",
        include_str!("restart.ps1"),
        "\""
    )
    .encode_utf16()
    .chain([0])
    .collect();
    let mut launch = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS
            | SEE_MASK_NOASYNC
            | SEE_MASK_FLAG_NO_UI
            | SEE_MASK_NO_CONSOLE,
        lpVerb: windows_sys::w!("runas"),
        lpFile: path.as_ptr(),
        lpDirectory: dir.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: 0,
        ..Default::default()
    };
    // SAFETY: les chaînes sont terminées et le handle rendu est transféré une seule fois.
    unsafe {
        if ShellExecuteExW(&mut launch) == 0 || launch.hProcess.is_null() {
            return Err(if GetLastError() == ERROR_CANCELLED {
                "Redémarrage annulé"
            } else {
                FAILED
            });
        }
        let child = OwnedHandle::from_raw_handle(launch.hProcess);
        let mut code = 0;
        if WaitForSingleObject(child.as_raw_handle(), 30_000) != WAIT_OBJECT_0
            || GetExitCodeProcess(child.as_raw_handle(), &mut code) == 0
            || code != 0
        {
            return Err(FAILED);
        }
    }
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until {
        if let Some(live) = crate::cooling::readings::unix_now().and_then(owner::live)
            && Some(live.pid) != previous
            && live.profile_ok
        {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Err("Relevé indisponible")
}
