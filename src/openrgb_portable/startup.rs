//! Accord local au compte Windows, distinct des profils et des sauvegardes.
use super::{Check, FILTER, INVALID, PACKAGE, PORT, Scope, digest, ordinary_user, verified};
use crate::{cooling::dpapi, local_file, studio};
use std::path::Path;

const FILE: &str = if cfg!(any(test, feature = "studio-lab")) {
    "openrgb-start-lab.bin"
} else {
    "openrgb-start.bin"
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Approval([u8; 33]);

impl Approval {
    pub fn scope(self) -> Scope {
        Scope(self.0[0])
    }
    pub fn matches(self, root: &Path) -> Check<bool> {
        let scope = self.scope();
        Ok(self == Self::bind(root, scope, &super::preset(root, scope)?)?)
    }
    pub(crate) fn bind(root: &Path, scope: Scope, preset: &[u8]) -> Check<Self> {
        // Incrémenter la version si les droits, les arguments ou l’isolation changent.
        let mut policy = format!("Prisme/OpenRGB/1/{FILE}/{PACKAGE}/{FILTER}/127.0.0.1:{PORT}/");
        policy.push_str(root.to_str().ok_or(INVALID)?);
        let mut bytes = policy.into_bytes();
        bytes.extend(digest(preset)?);
        bytes.push(scope.0);
        let mut record = [scope.0; 33];
        record[1..].copy_from_slice(&digest(&bytes)?);
        Ok(Self(record))
    }
    pub fn request(root: &Path, scope: Scope, ask: impl FnOnce() -> bool) -> Check<Option<Self>> {
        ordinary_user()?;
        let (_guards, preset) = verified(root, scope)?;
        let approval = Self::bind(root, scope, &preset)?;
        if !ask() {
            return Ok(None);
        }
        studio::safe_write(&studio::folder(true)?, FILE, &dpapi(&approval.0, true)?)?;
        Ok(Some(approval))
    }
    pub fn load() -> Check<Option<Self>> {
        let path = studio::folder(false)?.join(FILE);
        let Some(bytes) = local_file::read_optional(&path, ".bin", 4096).map_err(|_| INVALID)?
        else {
            return Ok(None);
        };
        if bytes.is_empty() {
            return Ok(None);
        }
        let record = dpapi(&bytes, false).map_err(|_| INVALID)?;
        let approved = Self(record.try_into().map_err(|_| INVALID)?);
        approved.scope().check()?;
        Ok(Some(approved))
    }
    pub fn revoke() -> Check<()> {
        studio::safe_write(&studio::folder(true)?, FILE, &[])
    }
}

#[test]
fn approval_covers_the_kit_location_detector_set_and_settings() {
    let stamp =
        |dir: &str, bits, data: &[u8]| Approval::bind(Path::new(dir), Scope(bits), data).unwrap();
    let saved = stamp("A", 3, b"settings");
    assert!(saved != stamp("B", 3, b"settings"));
    assert!(saved != stamp("A", 1, b"settings"));
    assert!(saved != stamp("A", 3, b"other"));
}
