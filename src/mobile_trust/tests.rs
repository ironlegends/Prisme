use super::*;
use std::fs;
use webauthn_authenticator_rs::{WebauthnAuthenticator, softpasskey::SoftPasskey};

pub(super) const ORIGIN: &str = "https://mobile.fixture.ts.net:10443";

pub(super) struct FixtureDir(pub(super) PathBuf);
impl FixtureDir {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("prisme-trust-test-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for FixtureDir {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join(VAULT));
        let _ = fs::remove_file(self.0.join(LOCK));
        let _ = fs::remove_file(self.0.join(REVOKE_HOLD));
        let _ = fs::remove_file(self.0.join(RUN_HOLD));
        let _ = fs::remove_dir(&self.0);
    }
}
pub(super) fn host(epoch: u64) -> Host {
    Host {
        desktop: Some(epoch),
        now: Instant::now(),
        unix: 1_800_000_000,
    }
}
pub(super) fn enroll(
    trust: &mut Trust,
    host: Host,
    name: &str,
    scope: Scope,
) -> (Uuid, SoftPasskey) {
    enroll_again(trust, host, name, scope, None)
}
fn enroll_again(
    trust: &mut Trust,
    host: Host,
    name: &str,
    scope: Scope,
    replaces: Option<Uuid>,
) -> (Uuid, SoftPasskey) {
    let mut phone = SoftPasskey::new(true); // Test-only software authenticator; no platform prompts.
    let (id, options) = trust.enroll_local(host, name, scope, replaces).unwrap();
    let credential = phone
        .do_registration(ORIGIN.parse().unwrap(), options)
        .unwrap();
    assert!(trust.approve_local(host, id).is_err());
    trust.register(|| host, id, &credential).unwrap();
    assert!(trust.register(|| host, id, &credential).is_err());
    assert!(trust.auth_options(host, id).is_err());
    trust.approve_local(host, id).unwrap();
    (id, phone)
}
pub(super) fn auth_answer(
    trust: &mut Trust,
    host: Host,
    id: Uuid,
    phone: &mut SoftPasskey,
) -> (Uuid, PublicKeyCredential) {
    let (ceremony, options) = trust.auth_options(host, id).unwrap();
    let answer = phone
        .do_authentication(ORIGIN.parse().unwrap(), options)
        .unwrap();
    (ceremony, answer)
}
pub(super) fn sign_in(trust: &mut Trust, host: Host, id: Uuid, phone: &mut SoftPasskey) -> String {
    let (ceremony, answer) = auth_answer(trust, host, id, phone);
    let (signed, bearer) = trust.authenticate(|| host, id, ceremony, &answer).unwrap();
    assert_eq!(signed, id);
    assert!(trust.authenticate(|| host, id, ceremony, &answer).is_err());
    bearer
}

#[test]
fn paired_devices_renew_only_their_rights_and_revoke_across_restart() {
    let dir = FixtureDir::new();
    let now = host(1);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    assert!(Trust::open(&dir.0, ORIGIN).is_err());
    assert!(
        trust
            .enroll_local(now, "Alpha", Scope::default(), None)
            .is_err()
    );
    trust.arm_local(now).unwrap();
    let (a, mut phone_a) = enroll(&mut trust, now, "Alpha", Scope::default());
    let (b, mut phone_b) = enroll(
        &mut trust,
        now,
        "Beta",
        Scope {
            lighting: true,
            metrics: true,
            devices: false,
        },
    );
    let old_a = sign_in(&mut trust, now, a, &mut phone_a);
    let bb = sign_in(&mut trust, now, b, &mut phone_b);
    assert!(trust.permits(now, a, &old_a, Right::Read));
    assert!(!trust.permits(now, a, &old_a, Right::Lighting));
    assert!(!trust.permits(now, b, &old_a, Right::Read));
    assert!(trust.permits(now, b, &bb, Right::Metrics));
    assert!(!trust.permits(now, b, &bb, Right::Devices));
    let ready = trust.queue(now, b, &bb, Right::Lighting).unwrap();
    assert_eq!(trust.commit(now, ready, || 7), Some(7));
    let slow = trust.queue(now, b, &bb, Right::Lighting).unwrap();
    assert_eq!(
        trust.commit(
            Host {
                now: now.now + QUEUE,
                ..now
            },
            slow,
            || 7
        ),
        None
    );
    let from_phone = trust.queue(now, b, &bb, Right::Lighting).unwrap();
    trust.revoke_local(b).unwrap();
    assert_eq!(trust.commit(now, from_phone, || 7), None);
    assert!(trust.permits(now, a, &old_a, Right::Read));

    let after_lease = Host {
        now: now.now + SESSION,
        ..now
    };
    assert!(!trust.permits(after_lease, a, &old_a, Right::Read));
    let new_a = sign_in(&mut trust, after_lease, a, &mut phone_a);
    assert!(trust.permits(after_lease, a, &new_a, Right::Read));
    trust.leave(a, &new_a);
    assert!(!trust.permits(after_lease, a, &new_a, Right::Read));
    let active = sign_in(&mut trust, after_lease, a, &mut phone_a);
    let queued = trust.queue(after_lease, a, &active, Right::Read).unwrap();
    let (challenge, reply) = auth_answer(&mut trust, after_lease, a, &mut phone_a);
    trust.stop_local();
    assert!(!trust.permits(after_lease, a, &active, Right::Read));
    assert_eq!(trust.commit(after_lease, queued, || 7), None);
    trust.arm_local(after_lease).unwrap();
    assert!(
        trust
            .authenticate(|| after_lease, a, challenge, &reply)
            .is_err()
    );

    let active = sign_in(&mut trust, after_lease, a, &mut phone_a);
    let pending = trust.queue(after_lease, a, &active, Right::Read).unwrap();
    let locked = Host {
        desktop: None,
        ..after_lease
    };
    assert_eq!(trust.commit(locked, pending, || 7), None);
    assert!(
        trust
            .auth_options(
                Host {
                    desktop: Some(2),
                    ..after_lease
                },
                a
            )
            .is_err()
    );
    trust.clean_stop().unwrap();
    drop(trust);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    assert!(trust.auth_options(after_lease, a).is_err());
    trust.arm_local(after_lease).unwrap();
    assert!(trust.auth_options(after_lease, b).is_err());
    assert!(!trust.permits(after_lease, a, &active, Right::Read));
    let active = sign_in(&mut trust, after_lease, a, &mut phone_a);
    assert!(trust.permits(after_lease, a, &active, Right::Read));
    assert!(
        trust
            .auth_options(
                Host {
                    unix: now.unix + GRANT_SECS,
                    ..now
                },
                a
            )
            .is_err()
    );
}

#[cfg(feature = "mobile-trust-rgb-owner")]
#[test]
fn a_short_read_lease_follows_the_desktop_on_the_lighting_listener() {
    let dir = FixtureDir::new();
    let now = host(1);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust
        .arm_for_desktop(now, Arc::new(MobileAccess::lighting()))
        .unwrap();
    let (id, mut phone) = enroll(&mut trust, now, "Lecture", Scope::default());
    let token = sign_in(&mut trust, now, id, &mut phone);
    let ticket = trust.queue(now, id, &token, Right::Read).unwrap();
    let (pending, answer) = auth_answer(&mut trust, now, id, &mut phone);
    let locked = Host {
        desktop: None,
        ..now
    };
    assert!(trust.commit(locked, ticket, || ()).is_none());
    assert!(!trust.permits(now, id, &token, Right::Read));
    assert!(trust.authenticate(|| now, id, pending, &answer).is_err());
    assert!(!trust.permits(host(2), id, &token, Right::Read));
    assert!(trust.auth_options(locked, id).is_err());
    let (pending, answer) = auth_answer(&mut trust, now, id, &mut phone);
    let sample = std::cell::Cell::new(0);
    let clock = || {
        let n = sample.get();
        sample.set(n + 1);
        if n == 1 { locked } else { now }
    };
    assert!(trust.authenticate(clock, id, pending, &answer).is_err());
}

#[test]
fn pairing_again_drops_the_old_key_only_after_the_new_one_signed_in() {
    let dir = FixtureDir::new();
    let now = host(1);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(now).unwrap();
    let (old, mut phone) = enroll(&mut trust, now, "Phone", Scope::default());
    let (other, _) = enroll(&mut trust, now, "Other", Scope::default());
    for (replaces, excluded) in [(None, vec![old, other]), (Some(old), vec![other])] {
        let (_, options) = trust
            .enroll_local(now, "Phone", Scope::default(), replaces)
            .unwrap();
        let mut asked = options.public_key.exclude_credentials.unwrap();
        let mut keys: Vec<_> = excluded
            .iter()
            .map(|id| trust.registry.grants[id].credential.cred_id().clone())
            .collect();
        asked.sort_by(|a, b| a.id.cmp(&b.id));
        keys.sort();
        assert!(asked.iter().map(|key| &key.id).eq(&keys));
        trust.enrollment = None;
    }
    // Approuvée mais jamais utilisée : l’ancienne clé sert encore, et un nouvel essai la remplace.
    let again = |trust: &mut Trust| enroll_again(trust, now, "Phone", Scope::default(), Some(old));
    let (unused, _) = again(&mut trust);
    sign_in(&mut trust, now, old, &mut phone);
    let (new, mut renewed) = again(&mut trust);
    let listed =
        |trust: &Trust, ids: [Uuid; 4]| ids.map(|id| trust.registry.grants.contains_key(&id));
    let ids = [old, other, unused, new];
    assert_eq!(listed(&trust, ids), [true, true, false, true]);
    let bearer = sign_in(&mut trust, now, new, &mut renewed);
    assert!(trust.permits(now, new, &bearer, Right::Read));
    assert_eq!(listed(&trust, ids), [false, true, false, true]);
    trust.clean_stop().unwrap();
    drop(trust);
    let trust = Trust::open(&dir.0, ORIGIN).unwrap();
    assert_eq!(listed(&trust, ids), [false, true, false, true]);
}

#[test]
fn exact_origin_and_damaged_store_fail_closed_without_lifting_approval() {
    let dir = FixtureDir::new();
    let now = host(1);
    const OTHER_PORT: &str = "https://mobile.fixture.ts.net:10444";
    assert!(Trust::open(&dir.0, OTHER_PORT).is_err());
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(now).unwrap();
    let (a, mut phone) = enroll(&mut trust, now, "Local", Scope::default());
    let (key, options) = trust.auth_options(now, a).unwrap();
    let answer = phone
        .do_authentication(OTHER_PORT.parse().unwrap(), options)
        .unwrap();
    assert!(trust.authenticate(|| now, a, key, &answer).is_err());
    let (key, options) = trust.auth_options(now, a).unwrap();
    let answer = phone
        .do_authentication(ORIGIN.parse().unwrap(), options)
        .unwrap();
    assert!(
        trust
            .authenticate(
                || Host {
                    now: now.now + CHALLENGE,
                    ..now
                },
                a,
                key,
                &answer
            )
            .is_err()
    );
    trust.clean_stop().unwrap();
    drop(trust);
    let wrong_origin = "https://other.fixture.ts.net:10443";
    assert!(Trust::open(&dir.0, wrong_origin).is_err());
    fs::write(dir.0.join(VAULT), b"not a vault").unwrap();
    assert!(Trust::open(&dir.0, ORIGIN).is_err());
}

#[test]
fn failed_revocation_denies_queued_actions_and_blocks_reopen() {
    let dir = FixtureDir::new();
    let now = host(1);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(now).unwrap();
    let (a, mut phone) = enroll(&mut trust, now, "Alpha", Scope::default());
    let (b, mut other) = enroll(&mut trust, now, "Beta", Scope::default());
    let old = sign_in(&mut trust, now, a, &mut phone);
    let still_eligible = sign_in(&mut trust, now, b, &mut other);
    let queued = trust.queue(now, b, &still_eligible, Right::Read).unwrap();
    let vault = dir.0.join(VAULT);
    let before = fs::read(&vault).unwrap();
    // This handle denies replacement of the synthetic vault, not creation of its marker.
    let held = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&vault)
        .unwrap();
    assert_eq!(trust.revoke_local(a), Err(Denied::Storage));
    assert!(!trust.permits(now, a, &old, Right::Read));
    assert!(!trust.permits(now, b, &still_eligible, Right::Read));
    assert_eq!(trust.commit(now, queued, || 7), None);
    assert_eq!(trust.arm_local(now), Err(Denied::Storage));
    drop(held);
    drop(trust);
    assert_eq!(fs::read(&vault).unwrap(), before);
    assert_eq!(
        fs::read(dir.0.join(REVOKE_HOLD)).unwrap(),
        a.to_string().as_bytes()
    );
    let blocked = Trust::open(&dir.0, ORIGIN);
    assert!(
        matches!(blocked, Err(Denied::Storage)),
        "a failed revocation must block reopening"
    );
}

#[test]
fn local_recovery_completes_only_named_revocation_and_reopens_disarmed() {
    use super::recovery::{Decision, recover};
    let dir = FixtureDir::new();
    let now = host(1);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(now).unwrap();
    let (a, _) = enroll(&mut trust, now, "Alpha", Scope::default());
    let (b, mut phone_b) = enroll(&mut trust, now, "Beta", Scope::default());
    let old_b = sign_in(&mut trust, now, b, &mut phone_b);
    let held = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(dir.0.join(VAULT))
        .unwrap();
    assert_eq!(trust.revoke_local(a), Err(Denied::Storage));
    assert_eq!(
        recover(&dir.0, ORIGIN, Decision::FinishPending(a)),
        Err(Denied::Storage)
    );
    drop(trust);
    assert_eq!(
        recover(&dir.0, ORIGIN, Decision::FinishPending(a)),
        Err(Denied::Storage)
    );
    drop(held);
    assert_eq!(
        recover(&dir.0, ORIGIN, Decision::FinishPending(b)),
        Err(Denied::Invalid)
    );
    assert!(Trust::open(&dir.0, ORIGIN).is_err());

    #[cfg(feature = "mobile-trust-experimental")]
    {
        use super::owner::{OwnerAction, OwnerPhase, OwnerStore};
        const WRONG: &str = "https://other.fixture.ts.net:10443";
        assert_eq!(
            recover(&dir.0, WRONG, Decision::ResetKnown),
            Err(Denied::Storage)
        );
        let mut wrong = OwnerStore::open(&dir.0, WRONG);
        assert_eq!(wrong.snapshot().phase, OwnerPhase::Unavailable);
        assert!(wrong.dispatch(OwnerAction::ResetAll).is_err());
        drop(wrong);
        let mut owner = OwnerStore::open(&dir.0, ORIGIN);
        assert_eq!(
            owner.snapshot().phase,
            OwnerPhase::Recovery {
                pending: Some(a),
                reset: true
            }
        );
        assert!(owner.dispatch(OwnerAction::Recover(b)).is_err());
        owner.dispatch(OwnerAction::Recover(a)).unwrap();
        let view = owner.snapshot();
        #[cfg(not(feature = "mobile-trust-router"))]
        assert_eq!(view.phase, OwnerPhase::Managed);
        #[cfg(feature = "mobile-trust-router")]
        assert_eq!(view.phase, OwnerPhase::Off);
        assert!(matches!(view.devices.as_slice(), [device] if device.id == b));
        #[cfg(not(feature = "mobile-trust-router"))]
        assert!(owner.dispatch(OwnerAction::Arm).is_err());
        #[cfg(feature = "mobile-trust-router")]
        assert!(owner.port().is_none());
    }
    #[cfg(not(feature = "mobile-trust-experimental"))]
    recover(&dir.0, ORIGIN, Decision::FinishPending(a)).unwrap();
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    assert!(trust.auth_options(now, b).is_err());
    trust.arm_local(now).unwrap();
    assert!(trust.auth_options(now, a).is_err());
    assert!(!trust.permits(now, b, &old_b, Right::Read));
    let lease = sign_in(&mut trust, now, b, &mut phone_b);
    assert!(trust.permits(now, b, &lease, Right::Read));

    let (offline, _) = enroll(&mut trust, now, "Remove offline", Scope::default());
    trust.clean_stop().unwrap();
    drop(trust);
    #[cfg(feature = "mobile-trust-experimental")]
    {
        use super::owner::{OwnerAction, OwnerStore};
        let mut owner = OwnerStore::open(&dir.0, ORIGIN);
        owner.dispatch(OwnerAction::Revoke(offline)).unwrap();
    }
    #[cfg(not(feature = "mobile-trust-experimental"))]
    {
        let mut off = Trust::open(&dir.0, ORIGIN).unwrap();
        off.revoke_local(offline).unwrap();
    }
    let off = Trust::open(&dir.0, ORIGIN).unwrap();
    assert!(off.arm.is_none() && !off.registry.grants.contains_key(&offline));
    assert!(off.registry.grants.contains_key(&b));
}

#[test]
fn inconsistent_recovery_requires_a_separate_local_reset() {
    use super::recovery::{Decision, recover};
    let dir = FixtureDir::new();
    let now = host(1);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(now).unwrap();
    let (a, _) = enroll(&mut trust, now, "Alpha", Scope::default());
    trust.clean_stop().unwrap();
    drop(trust);
    assert_eq!(
        recover(&dir.0, ORIGIN, Decision::ResetAll),
        Err(Denied::Invalid)
    );
    let stale = Uuid::new_v4();
    let hold = dir.0.join(REVOKE_HOLD);
    fs::write(&hold, stale.to_string()).unwrap();
    assert_eq!(
        recover(&dir.0, ORIGIN, Decision::FinishPending(stale)),
        Err(Denied::Storage)
    );
    fs::write(&hold, b"unreadable UUID").unwrap();
    fs::write(dir.0.join(VAULT), b"damaged archive").unwrap();
    assert_eq!(
        recover(&dir.0, ORIGIN, Decision::FinishPending(a)),
        Err(Denied::Storage)
    );
    assert!(Trust::open(&dir.0, ORIGIN).is_err());

    recover(&dir.0, ORIGIN, Decision::ResetAll).unwrap();
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(now).unwrap();
    assert!(trust.auth_options(now, a).is_err());
    assert!(trust.registry.grants.is_empty());
}

#[test]
fn a_briefly_busy_folder_does_not_keep_the_run_marker_after_a_clean_stop() {
    use std::{thread, time::Duration};
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
    let dir = FixtureDir::new();
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(host(1)).unwrap();
    // Un autre programme tient le dossier en écriture, comme pendant un renommage.
    let hold = || {
        OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(&dir.0)
            .unwrap()
    };
    let busy = hold();
    let other = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        drop(busy);
    });
    let stopped = trust.clean_stop();
    other.join().unwrap();
    assert_eq!(stopped, Ok(()));
    assert!(!dir.0.join(RUN_HOLD).exists());
    drop(trust);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    // Tenu trop longtemps, le verrou reste, mais le lancement suivant le reprend.
    trust.arm_local(host(1)).unwrap();
    let busy = hold();
    assert_eq!(trust.clean_stop(), Err(Denied::Storage));
    drop((busy, trust));
    assert!(dir.0.join(RUN_HOLD).exists());
    assert!(Trust::open(&dir.0, ORIGIN).is_ok());
}

#[test]
fn a_crash_or_power_cut_reopens_disarmed_with_the_phones_still_approved() {
    let dir = FixtureDir::new();
    let now = host(1);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(now).unwrap();
    let (kept, mut phone) = enroll(&mut trust, now, "Kept", Scope::default());
    let (gone, _) = enroll(&mut trust, now, "Gone", Scope::default());
    let before = sign_in(&mut trust, now, kept, &mut phone);
    trust.revoke_local(gone).unwrap();
    drop(trust); // Ni arrêt ni nettoyage, comme un processus tué.
    assert!(dir.0.join(RUN_HOLD).exists());

    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    assert!(trust.arm.is_none() && !dir.0.join(RUN_HOLD).exists());
    assert!(trust.registry.grants.keys().eq([&kept]));
    trust.arm_local(now).unwrap();
    assert!(!trust.permits(now, kept, &before, Right::Read));
    let after = sign_in(&mut trust, now, kept, &mut phone);
    assert!(trust.permits(now, kept, &after, Right::Read));
}

#[test]
fn an_interrupted_run_stays_closed_when_the_vault_is_in_doubt() {
    let interrupted = |spoil: &dyn Fn(&Path)| {
        let dir = FixtureDir::new();
        let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
        trust.arm_local(host(1)).unwrap();
        enroll(&mut trust, host(1), "Phone", Scope::default());
        drop(trust);
        spoil(&dir.0);
        let refused = matches!(Trust::open(&dir.0, ORIGIN), Err(Denied::Storage));
        refused && dir.0.join(RUN_HOLD).exists()
    };
    assert!(!interrupted(&|_| ()));
    let id = Uuid::new_v4();
    let pending = id.to_string();
    for (name, bytes) in [
        (LOCK, &b""[..]), // Un enregistrement a échoué.
        (LOCK, b"sound-v2"),
        (RUN_HOLD, b""),
        (RUN_HOLD, vault::RUN_BEFORE),
        (VAULT, b"not a vault"),
        (REVOKE_HOLD, pending.as_bytes()),
    ] {
        let spoil = |dir: &Path| fs::write(dir.join(name), bytes).unwrap();
        assert!(interrupted(&spoil), "{name} {bytes:?}");
    }
    let named = recovery::recoverable_id(Some(vault::RUN_BEFORE), Some(pending.as_bytes()));
    assert_eq!(named, Some(id));

    // Retrait hors ligne coupé juste après son verrou, même après une session normale.
    let dir = FixtureDir::new();
    let (vault, _) = Vault::open(&dir.0, ORIGIN).unwrap();
    for served in [true, false] {
        vault.mark_run(served).unwrap();
        if served {
            vault.clean_run().unwrap();
        }
    }
    drop(vault);
    assert!(Vault::open(&dir.0, ORIGIN).is_err());
}

#[test]
fn no_arm_or_clean_reopen_without_a_committed_run_marker() {
    let dir = FixtureDir::new();
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    let marker = dir.0.join(RUN_HOLD);

    // A disposable wrong-type object introduced while we own the fresh vault
    // deterministically denies the first create_new, without a flaky disk-full test.
    fs::create_dir(&marker).unwrap();
    let arm = trust.arm_local(host(1));
    fs::remove_dir(&marker).unwrap();
    assert_eq!(arm, Err(Denied::Storage));
    assert!(trust.arm.is_none());
    drop(trust);

    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    let h = host(1);
    trust.arm_local(h).unwrap();
    assert_eq!(fs::read(&marker).unwrap(), RUN_CONTENT);
    let (id, mut phone) = enroll(&mut trust, h, "Example phone", Scope::default());
    let prior = sign_in(&mut trust, h, id, &mut phone);

    let intent = dir.0.join(REVOKE_HOLD);
    fs::create_dir(&intent).unwrap();
    let revoke = trust.revoke_local(id);
    fs::remove_dir(&intent).unwrap();
    assert_eq!(revoke, Err(Denied::Storage));
    assert!(!trust.permits(h, id, &prior, Right::Read));
    assert_eq!(trust.clean_stop(), Err(Denied::Storage));
    drop(trust); // No confirmed clean stop; the original vault remains on disk.
    assert!(matches!(Trust::open(&dir.0, ORIGIN), Err(Denied::Storage)));

    use recovery::{Decision, recover};
    assert!(recover(&dir.0, ORIGIN, Decision::FinishPending(id)).is_err());
    assert!(marker.is_file() && !intent.exists());
    recover(&dir.0, ORIGIN, Decision::ResetAll).unwrap();
    let trust = Trust::open(&dir.0, ORIGIN).unwrap();
    assert!(trust.arm.is_none() && trust.registry.grants.is_empty() && !marker.exists());
}
