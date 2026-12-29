//! Chaque déplacement de reprise exige le contenu et l’identité journalisés.
use super::*;
use physical::{Draft, id_at, owned};
use review::{Digest, Edit, digest};
use std::path::PathBuf;

const MARKER_LIMIT: usize = 64 * 1024;
const STALE: &str = "Settings changed. Inspect the snapshot again.";
const REVERTED: &str = "Restore failed. The original files were restored.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u8,
    id: Digest,
    edits: Vec<Staged>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Staged {
    edit: Edit,
    original: Option<Digest>,
    replacement: Digest,
}

pub(super) struct Prepared {
    pub marker: Digest,
    journal: Journal,
    drafts: Vec<Draft>,
}

fn fingerprint(path: &Path, limit: usize) -> Result<Option<Digest>, String> {
    local_file::read_optional(path, "", limit as u64)
        .map_err(|_| BAD)?
        .as_deref()
        .map(digest)
        .transpose()
}

impl Edit {
    fn paths(&self, dir: &Path) -> [PathBuf; 3] {
        let name = self.target.file();
        [
            dir.join(&name),
            dir.join(format!(".restore-{name}.previous")),
            dir.join(format!(".restore-{name}.next")),
        ]
    }
    fn verify(&self, dir: &Path) -> Result<(), String> {
        let [file, old, next] = self.paths(dir);
        if !absent(&old) || !absent(&next) || fingerprint(&file, self.target.limit())? != self.old {
            return Err(STALE.into());
        }
        Ok(())
    }
}

impl Staged {
    fn install(&self, dir: &Path) -> Result<(), String> {
        let [file, old, next] = self.edit.paths(dir);
        let limit = self.edit.target.limit();
        if let Some(expected) = self.edit.old {
            owned(
                &file,
                Some(&old),
                expected,
                limit,
                self.original.ok_or(BAD)?,
            )?;
        }
        owned(&next, Some(&file), self.edit.new, limit, self.replacement)
    }
    fn installed(&self, file: &Path) -> Result<(), String> {
        if fingerprint(file, self.edit.target.limit())? != Some(self.edit.new)
            || id_at(file)? != self.replacement
        {
            return Err(PENDING.into());
        }
        Ok(())
    }
    fn recover(&self, dir: &Path, committed: bool) -> Result<(), String> {
        let [file, old, next] = self.edit.paths(dir);
        let limit = self.edit.target.limit();
        let original = fingerprint(&old, limit)?;
        if original.is_some() && (original != self.edit.old || Some(id_at(&old)?) != self.original)
        {
            return Err(PENDING.into());
        }
        if committed {
            self.installed(&file)?;
            if let Some(value) = original {
                owned(&old, None, value, limit, self.original.ok_or(PENDING)?)?;
            }
        } else if original.is_some() || self.edit.old.is_none() {
            if !absent(&file) {
                owned(&file, None, self.edit.new, limit, self.replacement)?;
            }
            if let Some(value) = original {
                owned(
                    &old,
                    Some(&file),
                    value,
                    limit,
                    self.original.ok_or(PENDING)?,
                )?;
            }
        }
        if !absent(&next) {
            owned(&next, None, self.edit.new, limit, self.replacement)?;
        }
        if committed {
            self.installed(&file)?;
        } else if fingerprint(&file, limit)? != self.edit.old
            || self.edit.old.is_some() && Some(id_at(&file)?) != self.original
        {
            return Err(PENDING.into());
        }
        Ok(())
    }
}

pub(super) fn recover(dir: &Path) -> Result<Value, String> {
    finish(dir, None)
}

pub(super) fn finish(dir: &Path, expected: Option<Digest>) -> Result<Value, String> {
    let pending = dir.join(JOURNAL);
    let done = dir.join(COMMITTED);
    let (marker, committed) = match (absent(&pending), absent(&done)) {
        (false, true) => (pending, false),
        (true, false) => (done, true),
        _ => return Err("No unique recovery journal.".into()),
    };
    let sealed = local_file::read(&marker, ".dpapi", MARKER_LIMIT as u64).map_err(|_| PENDING)?;
    let hash = digest(&sealed)?;
    if expected.is_some_and(|v| v != hash) {
        return Err(PENDING.into());
    }
    let plain = crate::cooling::dpapi(&sealed, false).map_err(|_| PENDING)?;
    let journal: Journal = serde_json::from_slice(&plain).map_err(|_| PENDING)?;
    if journal.version != 2
        || journal.id != id_at(&marker).map_err(|_| PENDING)?
        || journal.edits.is_empty()
        || journal.edits.len() > Target::all().count()
        || !journal
            .edits
            .windows(2)
            .all(|v| v[0].edit.target < v[1].edit.target)
        || journal.edits.iter().any(|e| {
            !e.edit.target.valid()
                || e.edit.old == Some(e.edit.new)
                || e.original.is_some() != e.edit.old.is_some()
                || e.original == Some(e.replacement)
        })
    {
        return Err(PENDING.into());
    }
    // Une collision bloque cette entrée et le déverrouillage. Les autres
    // originaux vérifiables peuvent néanmoins retrouver leur place.
    let mut blocked = false;
    for edit in journal.edits.iter().rev() {
        blocked |= edit.recover(dir, committed).is_err();
    }
    if blocked {
        return Err(PENDING.into());
    }
    owned(&marker, None, hash, MARKER_LIMIT, journal.id).map_err(|_| PENDING)?;
    Ok(json!({"committed":committed,"files":journal.edits.len()}))
}

impl Plan {
    pub(super) fn prepare(&self, dir: &Path) -> Result<Prepared, String> {
        ready(dir)?;
        let marker = Draft::reserve(&dir.join(JOURNAL))?;
        let mut journal = Journal {
            version: 2,
            id: marker.id,
            edits: Vec::new(),
        };
        let mut drafts = Vec::new();
        for edit in &self.edits {
            edit.verify(dir)?;
            let [file, _, next] = edit.paths(dir);
            let original = edit.old.map(|_| id_at(&file)).transpose()?;
            let draft = Draft::reserve(&next)?;
            journal.edits.push(Staged {
                edit: edit.clone(),
                original,
                replacement: draft.id,
            });
            drafts.push(draft);
        }
        let plain = serde_json::to_vec(&journal).map_err(|_| BAD)?;
        let sealed = crate::cooling::dpapi(&plain, true).map_err(|_| BAD)?;
        if sealed.len() > MARKER_LIMIT {
            return Err(BAD.into());
        }
        let hash = digest(&sealed)?;
        marker.publish(&sealed)?;
        if fingerprint(&dir.join(JOURNAL), MARKER_LIMIT)? != Some(hash)
            || id_at(&dir.join(JOURNAL))? != journal.id
        {
            return Err(PENDING.into());
        }
        Ok(Prepared {
            marker: hash,
            journal,
            drafts,
        })
    }
}

impl Prepared {
    pub(super) fn stage(&mut self, plan: &Plan) -> Result<(), String> {
        if self.drafts.len() != self.journal.edits.len() {
            return Err(BAD.into());
        }
        for (staged, draft) in self.journal.edits.iter().zip(self.drafts.drain(..)) {
            let bytes = plan.archive.get(staged.edit.target).ok_or(BAD)?.as_bytes();
            draft.publish(bytes)?;
        }
        Ok(())
    }
    pub(super) fn install(&self, dir: &Path) -> Result<(), String> {
        for staged in &self.journal.edits {
            staged.install(dir)?;
        }
        Ok(())
    }
    pub(super) fn commit(&self, dir: &Path) -> Result<(), String> {
        for staged in &self.journal.edits {
            let [file, old, _] = staged.edit.paths(dir);
            staged.installed(&file)?;
            if fingerprint(&old, staged.edit.target.limit())? != staged.edit.old
                || staged.edit.old.is_some() && Some(id_at(&old)?) != staged.original
            {
                return Err(PENDING.into());
            }
        }
        owned(
            &dir.join(JOURNAL),
            Some(&dir.join(COMMITTED)),
            self.marker,
            MARKER_LIMIT,
            self.journal.id,
        )
    }
}

pub(super) fn restore(dir: &Path, slot: u8, code: &str) -> Result<Value, String> {
    let plan = Plan::read(dir, slot)?;
    if plan.preview.code != code {
        return Err(STALE.into());
    }
    if plan.edits.is_empty() {
        return Ok(json!({"restored":0,"previous":null}));
    }
    for edit in &plan.edits {
        edit.verify(dir)?;
    }
    let previous = if plan.previous.entries.is_empty() {
        None
    } else {
        Some(save(dir, &plan.previous)?)
    };
    if Plan::read(dir, slot)?.preview.code != code {
        return Err(STALE.into());
    }
    let mut prepared = plan.prepare(dir)?;
    let marker = prepared.marker;
    let result = prepared.stage(&plan).and_then(|()| {
        prepared.install(dir)?;
        if let Some(saved) = &previous
            && fingerprint(&path(dir, saved.slot)?, SEALED_LIMIT as usize)? != saved.stamp
        {
            return Err(BAD.into());
        }
        prepared.commit(dir)
    });
    if result.is_err() {
        finish(dir, Some(marker))?;
        return Err(REVERTED.into());
    }
    finish(dir, Some(marker))?;
    Ok(json!({"restored":plan.edits.len(),"previous":previous.map(|s|s.slot)}))
}
