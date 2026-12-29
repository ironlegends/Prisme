//! Local-only recovery. No listener, trust session, or implicit reset.
use super::*;

pub(super) enum Decision {
    FinishPending(Uuid),
    #[cfg(all(test, feature = "mobile-trust-lab"))]
    ResetAll,
    #[cfg(feature = "mobile-trust-experimental")]
    ResetKnown,
}

pub(super) fn recover(dir: &Path, origin: &str, decision: Decision) -> Outcome<()> {
    if !private_origin(origin) {
        return Err(Denied::Invalid);
    }
    let vault = Vault::locked(dir)?;
    let run = vault.running()?;
    let pending = vault.pending()?;
    if run.is_none() && pending.is_none() {
        return Err(Denied::Invalid);
    }
    let registry = match decision {
        Decision::FinishPending(expected) => {
            let id = recoverable_id(run.as_deref(), pending.as_deref()).ok_or(Denied::Storage)?;
            if id != expected {
                return Err(Denied::Invalid);
            }
            let mut registry = vault.load(origin)?.ok_or(Denied::Storage)?;
            registry.grants.remove(&id).ok_or(Denied::Storage)?;
            registry
        }
        #[cfg(all(test, feature = "mobile-trust-lab"))]
        Decision::ResetAll => Registry::empty(origin, vault.version()),
        #[cfg(feature = "mobile-trust-experimental")]
        Decision::ResetKnown => {
            vault.load(origin)?.ok_or(Denied::Storage)?;
            Registry::empty(origin, vault.version())
        }
    };
    vault.save_verified(&registry)?;
    if pending.is_some() {
        vault.remove_marker(REVOKE_HOLD)?;
    }
    if run.is_some() {
        vault.remove_marker(RUN_HOLD)?;
    }
    Ok(())
}

pub(super) fn recoverable_id(run: Option<&[u8]>, pending: Option<&[u8]>) -> Option<Uuid> {
    if run.is_some_and(|bytes| bytes != RUN_CONTENT && bytes != vault::RUN_BEFORE) {
        return None;
    }
    marker_id(pending?)
}

fn marker_id(marker: &[u8]) -> Option<Uuid> {
    let id = Uuid::parse_str(std::str::from_utf8(marker).ok()?).ok()?;
    (id.to_string().as_bytes() == marker).then_some(id)
}
