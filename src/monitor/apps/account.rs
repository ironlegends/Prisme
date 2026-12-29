//! Le compte qui fait tourner un processus. Lu à l’ouverture d’un détail, jamais à chaque relevé.
use super::{Facts, KERNEL};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Security::*,
    System::{RemoteDesktop::*, Threading::*},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Account {
    Mine,
    /// Système, service local ou service réseau.
    System,
    Other,
}

/// Le détail se redessine chaque seconde : la dernière réponse sert tant qu’il ne change pas.
pub(crate) fn of(f: &Facts) -> Option<Account> {
    // Windows ne nomme pas le compte de son noyau, qui est le sien.
    if f.pid == KERNEL {
        return Some(Account::System);
    }
    thread_local!(static LAST: Cell<Option<(u32, u64, Option<Account>)>> = const { Cell::new(None) });
    if let Some((pid, created, found)) = LAST.get()
        && (pid, created) == (f.pid, f.created)
    {
        return found;
    }
    let found = read(f.pid);
    LAST.set(Some((f.pid, f.created, found)));
    found
}
fn read(pid: u32) -> Option<Account> {
    let (mut list, mut count) = (null_mut(), 0);
    // SAFETY: la liste appartient à ce bloc ; ses identifiants ne sont lus qu’avant sa libération.
    unsafe {
        if WTSEnumerateProcessesW(WTS_CURRENT_SERVER_HANDLE, 0, 1, &mut list, &mut count) == 0 {
            return None;
        }
        let found = std::slice::from_raw_parts(list, count as usize)
            .iter()
            .find(|p| p.ProcessId == pid && !p.pUserSid.is_null())
            .map(|p| {
                let system = [WinLocalSystemSid, WinLocalServiceSid, WinNetworkServiceSid];
                if system.iter().any(|k| IsWellKnownSid(p.pUserSid, *k) != 0) {
                    Account::System
                } else if own(|mine| EqualSid(p.pUserSid, mine) != 0) == Some(true) {
                    Account::Mine
                } else {
                    Account::Other
                }
            });
        WTSFreeMemory(list.cast());
        found
    }
}

fn own<T>(read: impl FnOnce(PSID) -> T) -> Option<T> {
    // SAFETY: jeton du processus courant, fermé ici ; le SID pointe dans `block`.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut block = [0u64; 32];
        let mut n = 0;
        let size = size_of_val(&block) as u32;
        let done = GetTokenInformation(token, TokenUser, block.as_mut_ptr().cast(), size, &mut n);
        CloseHandle(token);
        (done != 0).then(|| read((*block.as_ptr().cast::<TOKEN_USER>()).User.Sid))
    }
}

#[test]
fn own_process_runs_under_this_account() {
    assert_eq!(read(std::process::id()), Some(Account::Mine));
    assert_eq!(read(u32::MAX), None);
}
