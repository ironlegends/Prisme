//! A bounded Studio preview path, available only to a current scoped permit.
use super::*;
#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
use crate::runtime::mobile::preview_lab::Engine;
#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
use crate::runtime::mobile::{Action, Control, Snapshot};
use crate::runtime::mobile::{Permit, StatusError};
use std::sync::Arc;
#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
use tokio::sync::oneshot;

#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
#[derive(Deserialize)]
#[serde(try_from = "Action")]
pub(super) struct PreviewChange(Action);

#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
impl TryFrom<Action> for PreviewChange {
    type Error = &'static str;

    fn try_from(action: Action) -> Result<Self, Self::Error> {
        matches!(
            action,
            Action::Brightness { .. }
                | Action::Effect { .. }
                | Action::Pause { .. }
                | Action::Navigate { .. }
                | Action::Speed { .. }
                | Action::Color { .. }
                | Action::Orientation { .. }
                | Action::Palette { .. }
        )
        .then_some(Self(action))
        .ok_or("not a public preview control")
    }
}

pub(super) struct Receipt {
    grant: Uuid,
    pub(super) permit: Arc<Permit>,
}
#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
type RenderResult = Result<Snapshot, StatusError>;
#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
pub(super) struct PendingPreview {
    receipt: Receipt,
    reply: oneshot::Receiver<RenderResult>,
}
#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
pub(super) struct Completion {
    receipt: Receipt,
    result: RenderResult,
}
#[cfg(all(test, feature = "mobile-trust-preview-lab"))]
impl PendingPreview {
    #[cfg(feature = "mobile-trust-panel-lab")]
    pub(super) async fn wait_wire(self) -> Outcome<Completion> {
        Ok(Completion {
            receipt: self.receipt,
            result: self.reply.await.map_err(|_| Denied::Inactive)?,
        })
    }

    // Run outside the Trust lock. This is the only way to produce a Completion.
    fn wait(self) -> Outcome<Completion> {
        Ok(Completion {
            receipt: self.receipt,
            result: self.reply.blocking_recv().map_err(|_| Denied::Inactive)?,
        })
    }
}

impl Trust {
    pub(super) fn preview_access(&mut self, h: Host, id: Uuid, proof: &str) -> Outcome<Receipt> {
        if !self.permits(h, id, proof, Right::Lighting) {
            return Err(Denied::Unauthorized);
        }
        let permit = self
            .sessions
            .get(&id)
            .and_then(|l| l.permit.clone())
            .ok_or(Denied::Unauthorized)?;
        Ok(Receipt { grant: id, permit })
    }
    #[cfg(all(test, feature = "mobile-trust-preview-lab"))]
    pub(super) fn preview_change(
        &mut self,
        h: Host,
        id: Uuid,
        proof: &str,
        change: PreviewChange,
        control: &Control,
    ) -> Outcome<PendingPreview> {
        let receipt = self.preview_access(h, id, proof)?;
        let reply = control
            .submit(change.0, receipt.permit.clone())
            .map_err(engine_denied)?;
        Ok(PendingPreview { receipt, reply })
    }
    // Sample the host again after waiting; don't reuse the original request stamp.
    #[cfg(all(test, feature = "mobile-trust-preview-lab"))]
    pub(super) fn preview_receipt(
        &mut self,
        sample_host: impl FnOnce() -> Host,
        completed: Completion,
    ) -> Outcome<Snapshot> {
        let h = sample_host();
        let Completion {
            receipt: ticket,
            result,
        } = completed;
        self.preview_confirm(h, &ticket)?;
        result.map_err(engine_denied)
    }
    pub(super) fn preview_confirm(&mut self, h: Host, ticket: &Receipt) -> Outcome<()> {
        self.ready(h)?;
        if !self.grant(h, ticket.grant)?.scope.lighting
            || !self.sessions.get(&ticket.grant).is_some_and(|l| {
                h.now < l.until
                    && l.permit
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &ticket.permit))
            })
        {
            return Err(Denied::Unauthorized);
        }
        Ok(())
    }
}
pub(super) fn engine_denied(error: StatusError) -> Denied {
    match error {
        StatusError::Invalid => Denied::Invalid,
        StatusError::Denied => Denied::Unauthorized,
        StatusError::Busy => Denied::Conflict,
    }
}

#[cfg(feature = "mobile-trust-preview-lab")]
#[test]
fn trusted_grant_reaches_only_its_current_inert_studio_preview() {
    use super::tests::{FixtureDir, enroll, sign_in};
    let dir = FixtureDir::new();
    let at = || Host {
        desktop: Some(7),
        now: Instant::now(),
        unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    };
    const ORIGIN: &str = "https://mobile.fixture.ts.net:10443";
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(at()).unwrap();
    let (b, mut phone_b) = enroll(
        &mut trust,
        at(),
        "Editor",
        Scope {
            lighting: true,
            ..Scope::default()
        },
    );
    let rb = sign_in(&mut trust, at(), b, &mut phone_b);
    let mut engine = Engine::new();
    assert_eq!(engine.brightness(), 100);
    let pending = trust
        .preview_change(
            at(),
            b,
            &rb,
            PreviewChange(Action::Brightness { value: 43 }),
            &engine.control,
        )
        .unwrap();
    engine.apply(7);
    let completed = pending.wait().unwrap();
    assert!(completed.result.is_ok()); // Stop after commit cannot undo an in-memory change.
    trust.stop_local();
    assert!(trust.preview_receipt(at, completed).is_err()); // Never acknowledge stale authority.
    assert_eq!(engine.brightness(), 43);

    for gate in 0..6 {
        let desktop = Arc::new(crate::desktop::MobileAccess::simulated(7));
        if matches!(gate, 3 | 4) {
            trust.arm_for_desktop(at(), desktop.clone()).unwrap();
        } else {
            trust.arm_local(at()).unwrap();
        }
        let proof = sign_in(&mut trust, at(), b, &mut phone_b);
        let pending = trust
            .preview_change(
                at(),
                b,
                &proof,
                PreviewChange(Action::Brightness { value: 70 }),
                &engine.control,
            )
            .unwrap();
        let mut epoch = 7;
        match gate {
            0 => trust.stop_local(),
            1 => {
                let _ = sign_in(&mut trust, at(), b, &mut phone_b);
            }
            2 => epoch += 1,
            3 => assert!(!desktop.check(None)),
            4 => {
                trust.stop_local();
                assert!(!desktop.check(at().desktop));
            }
            _ => trust.revoke_local(b).unwrap(),
        }
        engine.apply(epoch);
        assert!(matches!(
            pending.wait().unwrap().result,
            Err(StatusError::Denied)
        ));
        assert_eq!(engine.brightness(), 43);
        if matches!(gate, 3 | 4) {
            assert!(!trust.permits(at(), b, &proof, Right::Read));
            assert_eq!(trust.arm_for_desktop(at(), desktop), Err(Denied::Inactive));
        }
    }

    let mono_still_live = Instant::now() + Duration::from_secs(30);
    let expired_on_wall = Arc::new(Permit::new(mono_still_live, 7).with_grant_clock(0..1, false));
    let reply = engine
        .control
        .submit(Action::Brightness { value: 99 }, expired_on_wall)
        .unwrap();
    engine.apply(7);
    assert!(matches!(
        reply.blocking_recv().unwrap(),
        Err(StatusError::Denied)
    ));
    assert_eq!(engine.brightness(), 43);
}
