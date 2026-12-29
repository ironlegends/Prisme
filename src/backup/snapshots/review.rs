//! Le code court porte sur les octets relus, jamais sur le nom ou le chemin du poste.
use super::*;
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

pub(super) type Digest = [u8; 32];
pub(super) fn digest(data: &[u8]) -> Result<Digest, String> {
    let mut hash = [0; 32];
    // SAFETY: tampons valides jusqu’au retour de BCryptHash, longueurs vérifiées.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            data.as_ptr(),
            data.len().try_into().map_err(|_| BAD)?,
            hash.as_mut_ptr(),
            32,
        )
    };
    if status != 0 {
        return Err(BAD.into());
    }
    Ok(hash)
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Edit {
    pub target: Target,
    pub old: Option<Digest>,
    pub new: Digest,
}

#[derive(Serialize)]
pub(crate) struct Preview {
    pub slot: u8,
    pub created: u64,
    pub code: String,
    pub changes: usize,
    pub needs_free_slot: bool,
    pub files: usize,
    pub details: Vec<Detail>,
}

#[derive(Serialize)]
pub(crate) struct Detail {
    pub file: String,
    pub present: bool,
    pub changed: bool,
}

pub(super) struct Plan {
    pub archive: Archive,
    pub previous: Archive,
    pub edits: Vec<Edit>,
    pub preview: Preview,
}

impl Plan {
    pub fn read(dir: &Path, slot: u8) -> Result<Self, String> {
        ready(dir)?;
        let (mut archive, stamp) = checked(&path(dir, slot)?)?;
        let (previous, baseline) = Archive::scan(dir)?;
        archive.prepare_merge(&previous)?;
        let mut details = Vec::new();
        let mut edits = Vec::new();
        for entry in &archive.entries {
            let target = entry.target;
            let old = baseline.get(&target).copied();
            let new = digest(entry.data.as_bytes())?;
            let changed = old != Some(new);
            details.push(Detail {
                file: target.file(),
                present: old.is_some(),
                changed,
            });
            edits.push(Edit { target, old, new });
        }
        let state = serde_json::to_vec(&(
            slot,
            stamp,
            archive.created,
            &edits,
            baseline.iter().collect::<Vec<_>>(),
        ))
        .map_err(|_| BAD)?;
        let code = digest(&state)?[..8]
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect();
        edits.retain(|e| e.old != Some(e.new));
        let preview = Preview {
            slot,
            created: archive.created,
            code,
            changes: edits.len(),
            needs_free_slot: !edits.is_empty() && !previous.entries.is_empty(),
            files: details.len(),
            details,
        };
        Ok(Self {
            archive,
            previous,
            edits,
            preview,
        })
    }
}
