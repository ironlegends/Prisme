//! Coffre chiffré des téléphones approuvés : ouverture, verrou, enregistrement et révocation.
use super::*;
use std::os::windows::fs::FileExt;

pub(super) const VAULT: &str = "mobile-trust-v1.dpapi";

pub(super) const LOCK: &str = ".mobile-trust.lock";

pub(super) const REVOKE_HOLD: &str = ".mobile-trust-revoke.pending";

pub(super) const RUN_HOLD: &str = ".mobile-trust-running.pending";

pub(super) const RUN_CONTENT: &[u8] = b"run-v2";

/// Verrou des versions d’avant, qui ne notaient pas l’état du coffre : jamais repris seul.
pub(super) const RUN_BEFORE: &[u8] = b"run-v1";

/// Écrite dans le fichier de verrou tant qu’aucun enregistrement n’a échoué. Sans elle, une
/// session interrompue ne se reprend pas : un téléphone à retirer pourrait revenir.
const SOUND: &[u8] = b"sound-v1";

pub(super) const LIMIT: u64 = 32 * 1024;

pub(super) struct Vault {
    pub(super) dir: PathBuf,
    lock: File,
}

/// Un refus passager ne prouve rien : réessaie jusqu’au délai, seule une réussite compte.
pub(super) fn retried(wait: std::time::Duration, mut attempt: impl FnMut() -> bool) -> bool {
    let start = std::time::Instant::now();
    loop {
        if attempt() {
            return true;
        }
        if start.elapsed() >= wait {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

pub(super) fn studio_vault(dir: &Path) -> bool {
    dir.file_name() == Some(std::ffi::OsStr::new(STUDIO_VAULT_DIR))
}

impl Vault {
    pub(super) fn version(&self) -> u8 {
        1 + u8::from(studio_vault(&self.dir))
    }

    pub(super) fn open(dir: &Path, origin: &str) -> Outcome<(Self, Registry)> {
        let vault = Self::locked(dir)?;
        let run = vault.running()?;
        let doubtful = |run: &[u8]| run != RUN_CONTENT || !vault.sound();
        if vault.pending()?.is_some() || run.as_deref().is_some_and(doubtful) {
            return Err(Denied::Storage);
        }
        let registry = vault
            .load(origin)?
            .unwrap_or_else(|| Registry::empty(origin, vault.version()));
        // Coupure ou plantage. Plus rien ne sert ce coffre, sinon le verrou serait encore tenu.
        // La route est relue avant toute nouvelle ouverture, par `Route::open`.
        if run.is_some() {
            vault.clean_run()?;
        }
        Ok((vault, registry))
    }

    pub(super) fn locked(dir: &Path) -> Outcome<Self> {
        let path = dir.join(LOCK);
        let parents = crate::local_file::check(&path, LOCK).map_err(|_| Denied::Storage)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(0)
            .open(path)
            .map_err(|_| Denied::Storage)?;
        if !lock
            .metadata()
            .is_ok_and(|m| m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
        {
            return Err(Denied::Storage);
        }
        drop(parents);
        Ok(Self {
            dir: dir.into(),
            lock,
        })
    }

    fn sound(&self) -> bool {
        let mut seen = [0; SOUND.len() + 1];
        self.lock
            .seek_read(&mut seen, 0)
            .is_ok_and(|size| &seen[..size] == SOUND)
    }

    /// Passe par le verrou déjà ouvert : ni un dossier occupé ni un disque plein n’empêchent
    /// de retirer la trace.
    pub(super) fn vouch(&self, sound: bool) -> Outcome<()> {
        self.lock
            .set_len(0)
            .and_then(|()| {
                if sound {
                    self.lock.seek_write(SOUND, 0)?;
                }
                self.lock.sync_all()
            })
            .map_err(|_| Denied::Storage)
    }

    pub(super) fn pending(&self) -> Outcome<Option<Vec<u8>>> {
        crate::local_file::read_optional(&self.dir.join(REVOKE_HOLD), REVOKE_HOLD, 36)
            .map_err(|_| Denied::Storage)
    }

    pub(super) fn running(&self) -> Outcome<Option<Vec<u8>>> {
        crate::local_file::read_optional(
            &self.dir.join(RUN_HOLD),
            RUN_HOLD,
            RUN_CONTENT.len() as u64,
        )
        .map_err(|_| Denied::Storage)
    }

    /// Un retrait hors ligne n’est pas `served` : coupé en route, il attend une décision sur le PC.
    pub(super) fn mark_run(&self, served: bool) -> Outcome<()> {
        self.vouch(served)?;
        crate::local_file::write_new(&self.dir.join(RUN_HOLD), RUN_HOLD, RUN_CONTENT)
            .map_err(|_| Denied::Storage)?;
        if self.running()?.as_deref() != Some(RUN_CONTENT) {
            return Err(Denied::Storage);
        }
        Ok(())
    }

    // Renoncer au premier refus garderait l’accès fermé jusqu’à une réparation à la main.
    pub(super) fn clean_run(&self) -> Outcome<()> {
        retried(std::time::Duration::from_secs(1), || {
            self.pending() == Ok(None)
                && self
                    .running()
                    .is_ok_and(|run| run.as_deref() == Some(RUN_CONTENT))
                && self.remove_marker(RUN_HOLD).is_ok()
        })
        .then_some(())
        .ok_or(Denied::Storage)
    }

    pub(super) fn load(&self, origin: &str) -> Outcome<Option<Registry>> {
        let Some(sealed) = crate::local_file::read_optional(&self.dir.join(VAULT), ".dpapi", LIMIT)
            .map_err(|_| Denied::Storage)?
        else {
            return Ok(None);
        };
        let decoded = crate::cooling::dpapi(&sealed, false).map_err(|_| Denied::Storage)?;
        let registry: Registry = serde_json::from_slice(&decoded).map_err(|_| Denied::Storage)?;
        if registry.origin != origin
            || registry.version != self.version()
            || registry.grants.len() > DEVICES
        {
            return Err(Denied::Storage);
        }
        Ok(Some(registry))
    }

    pub(super) fn revoke(&self, registry: &Registry, id: Uuid) -> Outcome<()> {
        let hold = self.dir.join(REVOKE_HOLD);
        // Never acknowledge success or clear a persisted hold after a failed save.
        crate::local_file::write_new(&hold, REVOKE_HOLD, id.to_string().as_bytes())
            .map_err(|_| Denied::Storage)?;
        self.save_verified(registry)?;
        self.remove_marker(REVOKE_HOLD)
    }

    pub(super) fn revoke_disarmed(&self, registry: &mut Registry, id: Uuid) -> Outcome<()> {
        let current = self.load(&registry.origin)?.ok_or(Denied::Storage)?;
        *registry = current;
        if !registry.grants.contains_key(&id) {
            return Err(Denied::Unauthorized);
        }
        self.mark_run(false)?;
        registry.grants.remove(&id);
        self.revoke(registry, id)?;
        self.clean_run()
    }

    pub(super) fn save_verified(&self, registry: &Registry) -> Outcome<()> {
        self.save(registry)?;
        let stored = self.load(&registry.origin)?.ok_or(Denied::Storage)?;
        let snapshot = |value: &Registry| serde_json::to_value(value).map_err(|_| Denied::Storage);
        if snapshot(&stored)? != snapshot(registry)? {
            return Err(Denied::Storage);
        }
        Ok(())
    }

    pub(super) fn remove_marker(&self, name: &str) -> Outcome<()> {
        let hold = self.dir.join(name);
        let _parents = crate::local_file::check(&hold, name).map_err(|_| Denied::Storage)?;
        std::fs::remove_file(hold).map_err(|_| Denied::Storage)
    }

    pub(super) fn save(&self, registry: &Registry) -> Outcome<()> {
        let plain = serde_json::to_vec(registry).map_err(|_| Denied::Storage)?;
        let sealed = crate::cooling::dpapi(&plain, true).map_err(|_| Denied::Storage)?;
        if sealed.len() as u64 > LIMIT {
            return Err(Denied::Storage);
        }
        crate::studio::safe_write(&self.dir, VAULT, &sealed).map_err(|_| Denied::Storage)
    }
}
