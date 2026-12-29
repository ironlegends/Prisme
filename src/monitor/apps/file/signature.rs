//! Signature d’un fichier : dans le fichier lui-même, sinon dans les catalogues de Windows.
//! Rien ne part sur le réseau : ni téléchargement, ni demande de révocation.
use super::{line, wide};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{
        Cryptography::{Catalog::*, *},
        WinTrust::*,
    },
    Storage::FileSystem::*,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Signature {
    Valid(String),
    Invalid,
    Missing,
    /// Le fichier n’a pas pu être lu.
    Unknown,
}

pub(super) fn check(path: &str) -> Signature {
    let path = wide(path);
    // SAFETY: le fichier est ouvert en lecture ici et fermé ici.
    unsafe {
        let file = CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return Signature::Unknown;
        }
        let mut info = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: path.as_ptr(),
            hFile: file,
            pgKnownSubject: null_mut(),
        };
        let mut found = verify(WTD_CHOICE_FILE, (&raw mut info).cast());
        if found == Signature::Missing {
            found = in_catalogs(file, &path);
        }
        CloseHandle(file);
        found
    }
}

/// # Safety
/// `subject` décrit un fichier ouvert, sous la forme annoncée par `choice`.
unsafe fn verify(choice: WINTRUST_DATA_UNION_CHOICE, subject: *mut c_void) -> Signature {
    unsafe {
        let mut data: WINTRUST_DATA = std::mem::zeroed();
        data.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = choice;
        data.Anonymous.pFile = subject.cast();
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let status = WinVerifyTrust(null_mut(), &mut action, (&raw mut data).cast());
        let found = match status {
            0 => signer(data.hWVTStateData).map_or(Signature::Unknown, Signature::Valid),
            TRUST_E_NOSIGNATURE | TRUST_E_SUBJECT_FORM_UNKNOWN | TRUST_E_PROVIDER_UNKNOWN => {
                Signature::Missing
            }
            _ => Signature::Invalid,
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(null_mut(), &mut action, (&raw mut data).cast());
        found
    }
}
unsafe fn signer(state: HANDLE) -> Option<String> {
    unsafe {
        let proof = WTHelperProvDataFromStateData(state);
        let signer = (!proof.is_null()).then(|| WTHelperGetProvSignerFromChain(proof, 0, 0, 0))?;
        if signer.is_null() || (*signer).csCertChain == 0 {
            return None;
        }
        let mut name = [0u16; 160];
        let n = CertGetNameStringW(
            (*(*signer).pasCertChain).pCert,
            CERT_NAME_SIMPLE_DISPLAY_TYPE,
            0,
            null(),
            name.as_mut_ptr(),
            name.len() as u32,
        );
        (n > 1).then(|| line(&name[..n as usize - 1]))
    }
}

/// La plupart des fichiers de Windows ne portent pas leur signature : un catalogue la garde.
unsafe fn in_catalogs(file: HANDLE, path: &[u16]) -> Signature {
    unsafe {
        let mut admin = 0;
        if CryptCATAdminAcquireContext2(&mut admin, null(), windows_sys::w!("SHA256"), null(), 0)
            == 0
        {
            return Signature::Unknown;
        }
        let (mut hash, mut n) = ([0u8; 64], 64);
        let mut found = Signature::Missing;
        if CryptCATAdminCalcHashFromFileHandle2(admin, file, &mut n, hash.as_mut_ptr(), 0) == 0 {
            found = Signature::Unknown;
        } else {
            let entry = CryptCATAdminEnumCatalogFromHash(admin, hash.as_ptr(), n, 0, null_mut());
            let mut catalog: CATALOG_INFO = std::mem::zeroed();
            catalog.cbStruct = size_of::<CATALOG_INFO>() as u32;
            if entry != 0 && CryptCATCatalogInfoFromContext(entry, &mut catalog, 0) != 0 {
                let tag: String = hash[..n as usize]
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect();
                let tag = wide(&tag);
                let mut info: WINTRUST_CATALOG_INFO = std::mem::zeroed();
                info.cbStruct = size_of::<WINTRUST_CATALOG_INFO>() as u32;
                info.pcwszCatalogFilePath = catalog.wszCatalogFile.as_ptr();
                info.pcwszMemberTag = tag.as_ptr();
                info.pcwszMemberFilePath = path.as_ptr();
                info.hMemberFile = file;
                info.pbCalculatedFileHash = hash.as_mut_ptr();
                info.cbCalculatedFileHash = n;
                info.hCatAdmin = admin;
                found = verify(WTD_CHOICE_CATALOG, (&raw mut info).cast());
            }
            if entry != 0 {
                CryptCATAdminReleaseCatalogContext(admin, entry, 0);
            }
        }
        CryptCATAdminReleaseContext(admin, 0);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_file_is_signed_and_a_test_program_is_not() {
        let root = std::env::var("SystemRoot").unwrap();
        assert!(matches!(
            check(&format!("{root}\\System32\\cmd.exe")),
            Signature::Valid(name) if name.starts_with("Microsoft")
        ));
        let own = std::env::current_exe().unwrap();
        assert_eq!(check(&own.to_string_lossy()), Signature::Missing);
        assert_eq!(check("C:\\absent.exe"), Signature::Unknown);
    }
}
