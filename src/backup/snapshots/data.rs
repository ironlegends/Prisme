//! Chaque destination est un type fermé. Aucun chemin ne vient de l’archive.
use super::*;
use crate::{rules, signal_import, studio::Library};
use review::{Digest, digest};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
pub(super) type Baseline = std::collections::BTreeMap<Target, Digest>;

pub(super) const LIMIT: usize = 48 * 1024 * 1024;
const MAX_FILES: usize = 7 + signal_import::copies::CAPACITY;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) enum Target {
    Scenes,
    Plans,
    Macros,
    Language,
    Favorites,
    Muted,
    Signal,
    Named(u8),
}

impl Target {
    pub(super) fn all() -> impl Iterator<Item = Self> {
        [
            Self::Scenes,
            Self::Plans,
            Self::Macros,
            Self::Language,
            Self::Favorites,
            Self::Muted,
            Self::Signal,
        ]
        .into_iter()
        .chain((1..=signal_import::copies::CAPACITY as u8).map(Self::Named))
    }
    pub(super) fn valid(self) -> bool {
        match self {
            Self::Named(i) => (1..=signal_import::copies::CAPACITY).contains(&usize::from(i)),
            _ => true,
        }
    }
    pub(super) fn file(self) -> String {
        match self {
            Self::Scenes => studio::FILE,
            Self::Plans => "plans.json",
            Self::Macros => "macros.json",
            Self::Language => "langue.txt",
            Self::Favorites => "favoris.json",
            Self::Muted => "favoris-signalrgb.json",
            Self::Signal => "signalrgb.json",
            Self::Named(i) => return format!("signalrgb-copy-{i:02}.json"),
        }
        .into()
    }
    pub(super) fn limit(self) -> usize {
        match self {
            Self::Scenes | Self::Macros => 4 * 1024 * 1024,
            Self::Plans => 256 * 1024,
            Self::Language => 16,
            Self::Favorites | Self::Muted => 16 * 1024,
            Self::Signal => 2 * 1024 * 1024,
            Self::Named(_) => 2 * 1024 * 1024 + 256,
        }
    }
    pub(super) fn read(self, dir: &Path) -> Result<Option<Vec<u8>>, String> {
        local_file::read_optional(&dir.join(self.file()), "", self.limit() as u64)
            .map_err(|_| BAD.into())
    }
    fn normalize(self, raw: &[u8], lib: &Library) -> Result<String, String> {
        if raw.len() > self.limit() || !self.valid() {
            return Err(BAD.into());
        }
        let normalized = match self {
            Self::Scenes => {
                serde_json::to_string(&Library::decode(raw).map_err(|_| BAD)?).map_err(|_| BAD)?
            }
            Self::Plans => {
                serde_json::to_string(&studio::plans::Plans::decode(raw).map_err(|_| BAD)?)
                    .map_err(|_| BAD)?
            }
            Self::Macros => {
                let mut books: Vec<rules::Book> = serde_json::from_slice(raw).map_err(|_| BAD)?;
                if !rules::files::valid(&books) {
                    return Err(BAD.into());
                }
                for rule in books.iter_mut().flat_map(|b| &mut b.rules) {
                    if rule
                        .steps()
                        .any(|s| matches!(s.action, rules::Action::Media(_)))
                        || !rule.profiles_available(lib)
                    {
                        return Err(BAD.into());
                    }
                    rule.enabled = false;
                }
                serde_json::to_string(&books).map_err(|_| BAD)?
            }
            Self::Language => {
                let code = std::str::from_utf8(raw).map_err(|_| BAD)?.trim();
                if !crate::i18n::LANGUAGES.iter().any(|(c, _)| *c == code) {
                    return Err(BAD.into());
                }
                code.to_string()
            }
            Self::Favorites | Self::Muted => {
                let slots: BTreeSet<usize> = serde_json::from_slice(raw).map_err(|_| BAD)?;
                if slots.iter().any(|&i| i >= studio::SCENES.len()) {
                    return Err(BAD.into());
                }
                serde_json::to_string(&slots).map_err(|_| BAD)?
            }
            Self::Signal | Self::Named(_) => {
                let bytes = signal_import::copies::for_backup(raw, self != Self::Signal)
                    .map_err(|_| BAD)?;
                String::from_utf8(bytes).map_err(|_| BAD)?
            }
        };
        if normalized.len() > self.limit() {
            return Err(BAD.into());
        }
        Ok(normalized)
    }
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub target: Target,
    pub data: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Archive {
    version: u8,
    pub created: u64,
    pub entries: Vec<Entry>,
}

impl Archive {
    pub fn get(&self, target: Target) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.target == target)
            .map(|e| e.data.as_str())
    }
    pub fn prepare_merge(&mut self, previous: &Self) -> Result<(), String> {
        // Une scène remplacée ne doit pas réactiver les règles actuelles.
        if self.get(Target::Macros).is_none()
            && let Some(data) = previous.get(Target::Macros)
        {
            self.entries.push(Entry {
                target: Target::Macros,
                data: data.into(),
            });
            self.entries.sort_by_key(|e| e.target);
        }
        let merged = |t| self.get(t).or_else(|| previous.get(t));
        if let Some(macros) = merged(Target::Macros) {
            let lib = merged(Target::Scenes)
                .map(|s| Library::decode(s.as_bytes()))
                .transpose()?
                .unwrap_or_default();
            Target::Macros.normalize(macros.as_bytes(), &lib)?;
        }
        self.validate_names(Some(previous))
    }
    fn validate_names(&self, previous: Option<&Self>) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for target in Target::all().filter(|t| matches!(t, Target::Named(_))) {
            if let Some(raw) = self
                .get(target)
                .or_else(|| previous.and_then(|p| p.get(target)))
            {
                let data: Value = serde_json::from_str(raw).map_err(|_| BAD)?;
                if !names.insert(data["name"].as_str().ok_or(BAD)?.to_lowercase()) {
                    return Err(BAD.into());
                }
            }
        }
        Ok(())
    }
    pub fn scan(dir: &Path) -> Result<(Self, Baseline), String> {
        let mut entries = Vec::new();
        let mut baseline = Baseline::new();
        let mut library = Library::default();
        for target in Target::all() {
            let Some(raw) = target.read(dir)? else {
                continue;
            };
            baseline.insert(target, digest(&raw)?);
            if target == Target::Scenes {
                library = Library::decode(&raw).map_err(|_| BAD)?;
            }
            entries.push(Entry {
                target,
                data: target.normalize(&raw, &library)?,
            });
        }
        let created = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| BAD)?
            .as_secs();
        let archive = Self {
            version: 1,
            created,
            entries,
        };
        archive.validate_names(None)?;
        Ok((archive, baseline))
    }
    pub fn decode(plain: &[u8]) -> Result<Self, String> {
        if plain.len() > LIMIT {
            return Err(BAD.into());
        }
        let archive: Self = serde_json::from_slice(plain).map_err(|_| BAD)?;
        if archive.version != 1
            || archive.created == 0
            || !(1..=MAX_FILES).contains(&archive.entries.len())
            || !archive
                .entries
                .windows(2)
                .all(|v| v[0].target < v[1].target)
        {
            return Err(BAD.into());
        }
        let mut lib = Library::default();
        for entry in &archive.entries {
            let raw = entry.data.as_bytes();
            if entry.target == Target::Scenes {
                lib = Library::decode(raw).map_err(|_| BAD)?;
            }
            if entry.target.normalize(raw, &lib)? != entry.data {
                return Err(BAD.into());
            }
        }
        archive.validate_names(None)?;
        Ok(archive)
    }
}
