//! Trusted-device storage and explicitly armed, scoped mobile preview.
#[cfg(any(
    all(test, feature = "mobile-trust-panel-lab"),
    feature = "mobile-trust-experimental"
))]
pub(crate) mod owner;
mod recovery;
mod vault;
pub(crate) use crate::mobile_origin::studio as private_origin;
#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
use crate::mobile_pairing::{Verifier, equal_hash, opaque_credential, verifier};
use serde::{Deserialize, Serialize};
#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
use std::time::{Duration, Instant};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
use webauthn_rs::prelude::*;
#[cfg(not(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
)))]
use webauthn_rs::prelude::{Passkey, Uuid};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};
#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-preview-lab")
))]
mod preview;
#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-preview-lab")
))]
use crate::{desktop::MobileAccess, runtime::mobile::Permit};
#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-preview-lab")
))]
use std::sync::Arc;
#[cfg(feature = "mobile-trust-router")]
use vault::studio_vault;
#[cfg(all(test, feature = "mobile-trust-lab"))]
use vault::{LOCK, VAULT};
use vault::{REVOKE_HOLD, RUN_CONTENT, RUN_HOLD, Vault};

pub(crate) const STUDIO_VAULT_DIR: &str = "mobile-trust-studio";

const DEVICES: usize = 8;

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
const GRANT_SECS: u64 = 30 * 24 * 3600;

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
const SESSION: Duration = Duration::from_secs(90);

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
const CHALLENGE: Duration = Duration::from_secs(60);

#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(test, feature = "mobile-trust-lab")
))]
const QUEUE: Duration = Duration::from_secs(1);

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
#[derive(Clone, Copy)]
struct Host {
    // None for lock, suspended power, missing input desktop or unknown state.
    desktop: Option<u64>,
    now: Instant,
    unix: u64,
}

#[cfg(feature = "mobile-trust-router")]
impl Host {
    fn unix_now() -> u64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.as_secs())
    }
    fn native() -> Self {
        Self {
            desktop: crate::desktop::mobile_epoch(),
            now: Instant::now(),
            unix: Self::unix_now(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Denied {
    #[cfg(any(
        feature = "mobile-trust-router",
        all(test, feature = "mobile-trust-lab")
    ))]
    Inactive,
    Unauthorized,
    Invalid,
    Storage,
    #[cfg(any(
        feature = "mobile-trust-router",
        all(test, feature = "mobile-trust-preview-lab")
    ))]
    Conflict,
}

type Outcome<T> = Result<T, Denied>;

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    lighting: bool,
    devices: bool,
    metrics: bool,
}

#[derive(Clone, Copy)]
#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
enum Right {
    Read,
    Lighting,
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-lab")
    ))]
    Devices,
    #[cfg(all(test, feature = "mobile-trust-lab"))]
    Metrics,
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
impl Scope {
    fn permits(self, right: Right) -> bool {
        match right {
            Right::Read => true,
            Right::Lighting => self.lighting,
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(test, feature = "mobile-trust-lab")
            ))]
            Right::Devices => self.devices,
            #[cfg(all(test, feature = "mobile-trust-lab"))]
            Right::Metrics => self.metrics,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    name: String,
    scope: Scope,
    issued: u64,
    credential: Passkey,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    lighting_sessions: Vec<[u8; 32]>,
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
impl Grant {
    fn valid(&self, time: u64) -> bool {
        time.checked_sub(self.issued)
            .is_some_and(|age| self.scope.devices || age < GRANT_SECS)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    version: u8,
    origin: String,
    grants: BTreeMap<Uuid, Grant>,
}

impl Registry {
    fn empty(origin: &str, version: u8) -> Self {
        Self {
            version,
            origin: origin.into(),
            grants: BTreeMap::new(),
        }
    }
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
struct Pending<T> {
    id: Uuid,
    until: Instant,
    value: T,
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
impl<T> Pending<T> {
    fn matches(&self, id: Uuid, now: Instant) -> bool {
        self.id == id && now < self.until
    }
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
mod challenges;

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
struct Challenge {
    selector: Uuid,
    desktop: Option<u64>,
    phones: Vec<Uuid>,
    until: Instant,
    state: PasskeyAuthentication,
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
struct Enrollment {
    name: String,
    scope: Scope,
    replaces: Option<Uuid>,
    state: EnrollmentState,
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
enum EnrollmentState {
    Start(Box<PasskeyRegistration>),
    Compare(Box<Passkey>),
}

#[cfg(feature = "mobile-trust-thermal-owner")]
pub(crate) type ThermalFeed = Arc<dyn Fn() -> Option<crate::monitor::Metrics> + Send + Sync>;

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
struct Lease {
    desktop: Option<u64>,
    hash: Verifier,
    until: Instant,
    #[cfg(feature = "mobile-trust-thermal-owner")]
    thermals: Option<ThermalFeed>,
    #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-preview-lab"))]
    permit: Option<std::sync::Arc<crate::runtime::mobile::Permit>>,
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(
            test,
            feature = "mobile-trust-router",
            feature = "mobile-trust-panel-lab"
        )
    ))]
    targeted_rgb: Option<Arc<crate::runtime::mobile::targeted_rgb::LocalRgbApproval>>,
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-preview-lab")
))]
impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(permit) = &self.permit {
            permit.revoke();
        }
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(
                test,
                feature = "mobile-trust-router",
                feature = "mobile-trust-panel-lab"
            )
        ))]
        if let Some(permit) = &self.targeted_rgb {
            permit.revoke();
        }
    }
}

#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(test, feature = "mobile-trust-lab")
))]
struct Queued {
    grant: Uuid,
    hash: Verifier,
    right: Right,
    issued: Instant,
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
enum Arm {
    #[cfg(all(test, feature = "mobile-trust-lab"))]
    Simulated(u64),
    #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-preview-lab"))]
    Desktop(Arc<MobileAccess>),
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
impl Arm {
    fn live(&self, observed: Option<u64>) -> bool {
        match self {
            #[cfg(all(test, feature = "mobile-trust-lab"))]
            Self::Simulated(epoch) => observed == Some(*epoch),
            #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-preview-lab"))]
            Self::Desktop(access) => access.check(observed),
        }
    }
    fn close(self) {
        match self {
            #[cfg(all(test, feature = "mobile-trust-lab"))]
            Self::Simulated(_) => {}
            #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-preview-lab"))]
            Self::Desktop(access) => access.close(),
        }
    }
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
struct Trust {
    vault: Vault,
    registry: Registry,
    auth: Webauthn,
    arm: Option<Arm>,
    storage_fault: bool,
    run_marked: bool,
    listener: Option<Uuid>,
    enrollment: Option<Pending<Enrollment>>,
    // Nouvel accès approuvé, puis l’ancien du même téléphone, retiré à la première connexion.
    replacing: BTreeMap<Uuid, Uuid>,
    challenges: BTreeMap<Uuid, Challenge>,
    sessions: BTreeMap<Uuid, Lease>,
    // Dernière demande admise de chaque téléphone, gardée en mémoire seulement.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    seen: BTreeMap<Uuid, u64>,
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
impl Trust {
    fn open(dir: &Path, origin: &str) -> Outcome<Self> {
        if !private_origin(origin) {
            return Err(Denied::Invalid);
        }
        let url = Url::parse(origin).map_err(|_| Denied::Invalid)?;
        let host = url.host_str().ok_or(Denied::Invalid)?;
        let auth = WebauthnBuilder::new(host, &url)
            .map_err(|_| Denied::Invalid)?
            .rp_name("Prisme")
            .timeout(CHALLENGE)
            .build()
            .map_err(|_| Denied::Invalid)?;
        let (vault, registry) = Vault::open(dir, origin)?;
        Ok(Self {
            vault,
            registry,
            auth,
            arm: None,
            storage_fault: false,
            run_marked: false,
            listener: None,
            enrollment: None,
            replacing: BTreeMap::new(),
            challenges: BTreeMap::new(),
            sessions: BTreeMap::new(),
            #[cfg(feature = "mobile-trust-rgb-owner")]
            seen: BTreeMap::new(),
        })
    }
    fn storage_result(&mut self, result: Outcome<()>) -> Outcome<()> {
        if result.is_err() {
            self.storage_fault = true;
            self.stop_local();
            let _ = self.vault.vouch(false);
        }
        result
    }
    fn persist(&mut self) -> Outcome<()> {
        self.storage_result(self.vault.save(&self.registry))
    }
    fn ensure_run(&mut self) -> Outcome<()> {
        if self.storage_fault {
            return Err(Denied::Storage);
        }
        if !self.run_marked {
            let saved = self.vault.mark_run(true);
            self.storage_result(saved)?;
            self.run_marked = true;
        }
        Ok(())
    }
    #[cfg(all(test, feature = "mobile-trust-lab"))]
    fn arm_local(&mut self, host: Host) -> Outcome<()> {
        self.arm_with(host, host.desktop.map(Arm::Simulated))
    }
    #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-preview-lab"))]
    fn arm_for_desktop(&mut self, host: Host, desktop: Arc<MobileAccess>) -> Outcome<()> {
        self.arm_with(host, Some(Arm::Desktop(desktop)))
    }
    fn arm_with(&mut self, host: Host, arm: Option<Arm>) -> Outcome<()> {
        self.stop_local();
        let arm = arm
            .filter(|arm| arm.live(host.desktop))
            .ok_or(Denied::Inactive)?;
        self.ensure_run()?;
        self.arm = Some(arm);
        Ok(())
    }
    #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-panel-lab"))]
    fn before_bind(&mut self) -> Outcome<Uuid> {
        if self.listener.is_some() {
            return Err(Denied::Inactive);
        }
        self.ensure_run()?;
        let id = Uuid::new_v4();
        self.listener = Some(id);
        Ok(id)
    }
    #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-panel-lab"))]
    fn listener_joined(&mut self, id: Uuid) -> Outcome<()> {
        if self.listener != Some(id) {
            return Err(Denied::Invalid);
        }
        self.stop_local();
        self.listener = None;
        Ok(())
    }
    fn clean_stop(&mut self) -> Outcome<()> {
        self.stop_local();
        if self.listener.is_some() {
            return Err(Denied::Inactive);
        }
        if self.storage_fault {
            return Err(Denied::Storage);
        }
        if self.run_marked {
            // Un verrou resté posé ne met pas la liste en doute : le prochain lancement le reprend.
            let cleaned = self.vault.clean_run();
            self.storage_fault = cleaned.is_err();
            cleaned?;
            self.run_marked = false;
        }
        Ok(())
    }
    fn stop_local(&mut self) {
        if let Some(arm) = self.arm.take() {
            arm.close();
        }
        {
            self.enrollment = None;
        }
        self.challenges.clear();
        self.sessions.clear();
    }
    fn sample(&mut self, clock: impl FnOnce() -> Host) -> Outcome<Host> {
        let host = clock();
        self.ready(host)?;
        Ok(host)
    }
    fn ready(&mut self, host: Host) -> Outcome<()> {
        if !self.arm.as_ref().is_some_and(|arm| arm.live(host.desktop)) {
            self.stop_local();
            return Err(Denied::Inactive);
        }
        // Une observation inconnue termine les baux courts, même si la même génération revient.
        self.sessions
            .retain(|_, s| s.desktop.is_some() && s.desktop == host.desktop);
        let grants = &self.registry.grants;
        self.challenges.retain(|_, c| {
            if c.desktop.is_none() || c.desktop != host.desktop {
                c.phones
                    .retain(|id| grants.get(id).is_some_and(|g| g.scope.devices));
            }
            !c.phones.is_empty()
        });
        Ok(())
    }
    fn enroll_local(
        &mut self,
        host: Host,
        name: &str,
        scope: Scope,
        replaces: Option<Uuid>,
    ) -> Outcome<(Uuid, CreationChallengeResponse)> {
        self.ready(host)?;
        if self.registry.grants.len() == DEVICES
            || !valid_name(name)
            || self.enrollment.as_ref().is_some_and(|p| p.until > host.now)
        {
            return Err(Denied::Invalid);
        }
        let id = Uuid::new_v4();
        // Une clé déjà approuvée ne s’ajoute pas deux fois. Seules celles que ce téléphone
        // remplace, l’ancienne et un essai jamais utilisé, le laissent en créer une autre.
        let excluded = self
            .registry
            .grants
            .iter()
            .filter(|(id, _)| {
                replaces.is_none_or(|old| **id != old && self.replacing.get(id) != Some(&old))
            })
            .map(|(_, g)| g.credential.cred_id().clone())
            .collect();
        let (options, state) = self
            .auth
            .start_passkey_registration(id, &id.to_string(), name, Some(excluded))
            .map_err(|_| Denied::Invalid)?;
        self.enrollment = Some(Pending {
            id,
            until: host.now + CHALLENGE,
            value: Enrollment {
                name: name.into(),
                scope,
                replaces,
                state: EnrollmentState::Start(Box::new(state)),
            },
        });
        Ok((id, options))
    }
    fn take_enrollment(
        &mut self,
        host: Host,
        id: Uuid,
        expected: impl FnOnce(&EnrollmentState) -> bool,
    ) -> Outcome<Pending<Enrollment>> {
        self.ready(host)?;
        if self
            .enrollment
            .as_ref()
            .is_some_and(|p| p.matches(id, host.now) && expected(&p.value.state))
        {
            self.enrollment.take().ok_or(Denied::Unauthorized)
        } else {
            Err(Denied::Unauthorized)
        }
    }
    fn register(
        &mut self,
        clock: impl Fn() -> Host,
        id: Uuid,
        answer: &RegisterPublicKeyCredential,
    ) -> Outcome<()> {
        let mut pending =
            self.take_enrollment(clock(), id, |s| matches!(s, EnrollmentState::Start(_)))?;
        let EnrollmentState::Start(state) = &pending.value.state else {
            return Err(Denied::Unauthorized);
        };
        let credential = self
            .auth
            .finish_passkey_registration(answer, state)
            .map_err(|_| Denied::Unauthorized)?;
        let host = clock();
        self.ready(host)?;
        if !pending.matches(id, host.now) {
            return Err(Denied::Unauthorized);
        }
        pending.value.state = EnrollmentState::Compare(Box::new(credential));
        self.enrollment = Some(pending);
        Ok(())
    }
    // Called only by a future local UI after confirming the existing supervised comparison.
    fn approve_local(&mut self, host: Host, id: Uuid) -> Outcome<()> {
        let Enrollment {
            name,
            scope,
            replaces,
            state,
        } = self
            .take_enrollment(host, id, |s| matches!(s, EnrollmentState::Compare(_)))?
            .value;
        let EnrollmentState::Compare(credential) = state else {
            return Err(Denied::Unauthorized);
        };
        if self.registry.grants.contains_key(&id)
            || self
                .registry
                .grants
                .values()
                .any(|g| g.credential.cred_id() == credential.cred_id())
        {
            return Err(Denied::Unauthorized);
        }
        if let Some(old) = replaces {
            // Un essai approuvé mais jamais utilisé laisse sa place à celui-ci.
            let grants = &mut self.registry.grants;
            self.replacing.retain(|unused, replaced| {
                *replaced != old || {
                    grants.remove(unused);
                    false
                }
            });
            self.replacing.insert(id, old);
        }
        self.registry.grants.insert(
            id,
            Grant {
                name,
                scope,
                issued: host.unix,
                credential: *credential,
                lighting_sessions: Vec::new(),
            },
        );
        self.persist()
    }
    fn revoke_local(&mut self, id: Uuid) -> Outcome<()> {
        if self.storage_fault {
            return Err(Denied::Storage);
        }
        if !self.registry.grants.contains_key(&id) {
            return Err(Denied::Unauthorized);
        }
        self.sessions.remove(&id);
        self.cancel_auth(id);
        if !self.run_marked {
            let revoked = self.vault.revoke_disarmed(&mut self.registry, id);
            return self.storage_result(revoked);
        }
        self.registry.grants.remove(&id);
        self.storage_result(self.vault.revoke(&self.registry, id))
    }
    fn grant(&self, host: Host, id: Uuid) -> Outcome<&Grant> {
        self.registry
            .grants
            .get(&id)
            .filter(|g| g.valid(host.unix))
            .ok_or(Denied::Unauthorized)
    }
    fn authenticate(
        &mut self,
        clock: impl Fn() -> Host,
        selector: Uuid,
        ceremony: Uuid,
        answer: &PublicKeyCredential,
    ) -> Outcome<(Uuid, String)> {
        let host = self.sample(&clock)?;
        if !self
            .challenges
            .get(&ceremony)
            .is_some_and(|c| c.selector == selector && host.now < c.until)
        {
            return Err(Denied::Unauthorized);
        }
        let pending = self
            .challenges
            .remove(&ceremony)
            .ok_or(Denied::Unauthorized)?;
        let id = pending
            .phones
            .into_iter()
            .find(|id| {
                self.grant(host, *id)
                    .is_ok_and(|g| g.credential.cred_id()[..] == answer.raw_id[..])
            })
            .ok_or(Denied::Unauthorized)?;
        let result = self
            .auth
            .finish_passkey_authentication(answer, &pending.state)
            .map_err(|_| Denied::Unauthorized)?;
        let recheck = |trust: &mut Self| {
            let host = trust.sample(&clock)?;
            let grant = trust.grant(host, id)?;
            (host.now < pending.until
                && (grant.scope.devices
                    || (pending.desktop.is_some() && pending.desktop == host.desktop)))
                .then_some(host)
                .ok_or(Denied::Unauthorized)
        };
        recheck(self)?;
        let grant = self
            .registry
            .grants
            .get_mut(&id)
            .ok_or(Denied::Unauthorized)?;
        if grant
            .credential
            .update_credential(&result)
            .ok_or(Denied::Unauthorized)?
        {
            self.persist()?;
        }
        let token = opaque_credential().ok_or(Denied::Inactive)?;
        let host = recheck(self)?;
        let hash = verifier(&token, Some(&self.registry.origin)).ok_or(Denied::Inactive)?;
        let until = host.now + SESSION;
        #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-preview-lab"))]
        let permit = {
            let grant = self.grant(host, id)?;
            let arm = self.arm.as_ref().ok_or(Denied::Inactive)?;
            let expires = grant.issued.saturating_add(GRANT_SECS);
            let bound =
                host.now + SESSION.min(Duration::from_secs(expires.saturating_sub(host.unix)));
            grant.scope.lighting.then(|| {
                let permit = match arm {
                    #[cfg(all(test, feature = "mobile-trust-lab"))]
                    Arm::Simulated(epoch) => Permit::new(bound, *epoch),
                    Arm::Desktop(access) => Permit::for_desktop(bound, access.clone()),
                };
                Arc::new(permit.with_grant_clock(grant.issued..expires, self.vault.version() == 2))
            })
        };
        self.sessions.insert(
            id,
            Lease {
                desktop: host.desktop,
                hash,
                until,
                #[cfg(feature = "mobile-trust-thermal-owner")]
                thermals: None,
                #[cfg(any(feature = "mobile-trust-router", feature = "mobile-trust-preview-lab"))]
                permit,
                #[cfg(any(
                    feature = "mobile-trust-rgb-owner",
                    all(
                        test,
                        feature = "mobile-trust-router",
                        feature = "mobile-trust-panel-lab"
                    )
                ))]
                targeted_rgb: None,
            },
        );
        // La nouvelle clé vient de servir : l’accès qu’elle remplace peut partir.
        if let Some(old) = self.replacing.remove(&id)
            && self.registry.grants.contains_key(&old)
        {
            self.revoke_local(old)?;
        }
        Ok((id, token))
    }
    fn permitted(&mut self, host: Host, id: Uuid, hash: &Verifier, right: Right) -> bool {
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if matches!(right, Right::Devices)
            && self.grant(host, id).is_ok_and(|g| {
                g.scope.devices && g.lighting_sessions.iter().any(|s| equal_hash(s, hash))
            })
        {
            return self.ready(host).is_ok();
        }
        self.ready(host).is_ok()
            && self.grant(host, id).is_ok_and(|g| g.scope.permits(right))
            && self.sessions.get(&id).is_some_and(|s| {
                s.desktop.is_some()
                    && s.desktop == host.desktop
                    && host.now < s.until
                    && equal_hash(&s.hash, hash)
            })
    }
    fn permits(&mut self, host: Host, id: Uuid, token: &str, right: Right) -> bool {
        verifier(token, Some(&self.registry.origin))
            .is_some_and(|h| self.permitted(host, id, &h, right))
    }
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-lab")
    ))]
    fn queue(&mut self, host: Host, id: Uuid, token: &str, right: Right) -> Option<Queued> {
        let hash = verifier(token, Some(&self.registry.origin))?;
        let admitted = self.permitted(host, id, &hash, right);
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if admitted {
            self.seen.insert(id, host.unix);
        }
        admitted.then_some(Queued {
            grant: id,
            hash,
            right,
            issued: host.now,
        })
    }
    // Keep the same authorization lock across this dispatch and the callback.
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-lab")
    ))]
    fn commit<T>(&mut self, host: Host, ticket: Queued, apply: impl FnOnce() -> T) -> Option<T> {
        (self.ready(host).is_ok()
            && host
                .now
                .checked_duration_since(ticket.issued)
                .is_some_and(|age| age < QUEUE)
            && self.permitted(host, ticket.grant, &ticket.hash, ticket.right))
        .then(apply)
    }
    fn leave(&mut self, id: Uuid, token: &str) {
        let proof = verifier(token, Some(&self.registry.origin));
        if self
            .sessions
            .get(&id)
            .is_some_and(|s| proof.is_some_and(|h| equal_hash(&s.hash, &h)))
        {
            self.sessions.remove(&id);
            self.cancel_auth(id);
        }
    }
}

#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(
        test,
        feature = "mobile-trust-router",
        feature = "mobile-trust-panel-lab"
    )
))]
impl Trust {
    fn approve_selected_rgb(
        &mut self,
        host: Host,
        phone: Uuid,
        target: Arc<crate::runtime::mobile::targeted_rgb::LocalRgbApproval>,
    ) -> Outcome<()> {
        self.ready(host)?;
        let grant = self.grant(host, phone)?;
        let valid = grant.issued..grant.issued.saturating_add(GRANT_SECS);
        let Some(Arm::Desktop(desktop)) = &self.arm else {
            return Err(Denied::Inactive);
        };
        let lease = self.sessions.get_mut(&phone).ok_or(Denied::Unauthorized)?;
        if host.now >= lease.until
            || lease.targeted_rgb.is_some()
            || !target.bind_to_desktop(desktop, lease.until, &valid)
        {
            return Err(Denied::Unauthorized);
        }
        lease.targeted_rgb = Some(target);
        Ok(())
    }

    fn selected_rgb(
        &mut self,
        host: Host,
        phone: Uuid,
        proof: &str,
    ) -> Outcome<Arc<crate::runtime::mobile::targeted_rgb::LocalRgbApproval>> {
        if !self.permits(host, phone, proof, Right::Read) {
            return Err(Denied::Unauthorized);
        }
        self.sessions
            .get(&phone)
            .and_then(|lease| lease.targeted_rgb.clone())
            .ok_or(Denied::Unauthorized)
    }

    fn queue_selected_rgb(
        &mut self,
        host: Host,
        phone: Uuid,
        proof: &str,
        value: u8,
        control: &crate::runtime::mobile::Control,
    ) -> Outcome<crate::runtime::mobile::targeted_rgb::RgbPending> {
        // One Trust borrow covers proof, exact session and admission to the queue.
        // Revocation after this handoff closes the same opaque target at the renderer.
        let target = self.selected_rgb(host, phone, proof)?;
        control
            .stage_bound_rgb(target, value)
            .map_err(preview::engine_denied)
    }
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-lab")
))]
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 64 && !name.contains(char::is_control)
}

#[cfg(all(test, feature = "mobile-trust-lab"))]
pub(crate) mod tests;

#[cfg(all(test, feature = "mobile-trust-panel-lab"))]
mod wire;

#[cfg(all(test, feature = "mobile-trust-panel-lab"))]
pub(crate) use wire::owner_panel;

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-panel-lab")
))]
mod protocol;

#[cfg(feature = "mobile-trust-router")]
pub(crate) mod router;

#[cfg(all(
    test,
    feature = "mobile-trust-router",
    feature = "mobile-trust-panel-lab"
))]
pub(crate) use router::tests::{RgbStep, targeted_rgb_roundtrip};

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-panel-lab")
))]
mod invites;

#[cfg(feature = "mobile-trust-router")]
pub(crate) mod private_route;

#[cfg(feature = "mobile-trust-router")]
mod server;
