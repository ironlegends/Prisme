//! Distinct local approval and private POST for one opted-in, initialized RGB destination.
use super::*;
use crate::runtime::{
    View,
    mobile::{Control, targeted_rgb::LocalRgbApproval},
};
use tokio::sync::oneshot::{self, error::TryRecvError};

#[derive(Clone)]
pub(in crate::mobile_trust) struct TargetedRgb {
    pub(in crate::mobile_trust) control: Control,
    pub(in crate::mobile_trust) view: Arc<Mutex<View>>,
    pub(in crate::mobile_trust) native: bool,
}

pub(in crate::mobile_trust) struct Selection {
    phone: Uuid,
    lease: Verifier,
    target: oneshot::Receiver<Option<Arc<LocalRgbApproval>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Brightness {
    id: Uuid,
    value: u8,
}

impl Router {
    pub(super) fn rgb_endpoint(&self) -> Option<&TargetedRgb> {
        self.rgb
            .as_ref()
            .filter(|target| target.native || cfg!(test))
    }

    pub(super) fn targeted_rgb_authorized(
        &self,
        clock: &impl Fn() -> Host,
        id: Uuid,
        proof: &str,
    ) -> Outcome<bool> {
        let Some(rgb) = self.rgb_endpoint() else {
            return Ok(false);
        };
        let now = clock();
        let Ok(target) = self.lock()?.trust.selected_rgb(now, id, proof) else {
            return Ok(false);
        };
        let view = rgb.view.lock().map_err(|_| Denied::Storage)?;
        if !rgb
            .control
            .current_rgb_selection(&target, &view, now.desktop)
        {
            return Ok(false);
        }
        drop(view);
        Ok(self
            .lock()?
            .trust
            .selected_rgb(clock(), id, proof)
            .is_ok_and(|current| Arc::ptr_eq(&target, &current) && target.bound_live()))
    }

    pub(in crate::mobile_trust) fn rgb_zones(&self, now: Host) -> &'static [&'static str] {
        self.rgb
            .as_ref()
            .and_then(|rgb| rgb.view.lock().ok().map(|view| view.local_rgb(now.desktop)))
            .unwrap_or(&[])
    }

    pub(in crate::mobile_trust) fn select_rgb(
        &self,
        now: Host,
        action: OwnerAction,
    ) -> Outcome<Selection> {
        let OwnerAction::ApproveRgb { phone, zone } = action else {
            return Err(Denied::Unauthorized);
        };
        let rgb = self.rgb.as_ref().ok_or(Denied::Inactive)?;
        if !rgb
            .view
            .lock()
            .map_err(|_| Denied::Storage)?
            .local_rgb(now.desktop)
            .contains(&zone)
        {
            return Err(Denied::Unauthorized);
        }
        let mut state = self.lock()?;
        state.trust.ready(now)?;
        let grant = state.trust.grant(now, phone)?;
        let valid = grant.issued..grant.issued.saturating_add(GRANT_SECS);
        let Trust {
            arm: Some(Arm::Desktop(desktop)),
            sessions,
            ..
        } = &state.trust
        else {
            return Err(Denied::Inactive);
        };
        let lease = sessions
            .get(&phone)
            .filter(|lease| now.now < lease.until && lease.targeted_rgb.is_none())
            .ok_or(Denied::Unauthorized)?;
        let target = rgb
            .control
            .select_local_rgb(
                zone,
                desktop.clone(),
                lease
                    .until
                    .min(now.now + Duration::from_secs(valid.end.saturating_sub(now.unix))),
                Some(valid),
            )
            .map_err(preview::engine_denied)?;
        Ok(Selection {
            phone,
            lease: lease.hash,
            target,
        })
    }

    // The existing UI poll can leave a pending click alone until the renderer replies.
    pub(in crate::mobile_trust) fn poll_rgb(
        &self,
        now: Host,
        pending: &mut Option<Selection>,
    ) -> Outcome<bool> {
        let Some(selection) = pending.as_mut() else {
            return Ok(false);
        };
        let result = match selection.target.try_recv() {
            Err(TryRecvError::Empty) => return Ok(false),
            result => result,
        };
        let selection = pending.take().ok_or(Denied::Inactive)?;
        let target = result.ok().flatten().ok_or(Denied::Inactive)?;
        let rgb = self.rgb.as_ref().ok_or(Denied::Inactive)?;
        let view = rgb.view.lock().map_err(|_| Denied::Storage)?;
        if !rgb
            .control
            .current_rgb_selection(&target, &view, now.desktop)
        {
            return Err(Denied::Unauthorized);
        }
        drop(view);
        let mut state = self.lock()?;
        if !state
            .trust
            .sessions
            .get(&selection.phone)
            .is_some_and(|lease| equal_hash(&lease.hash, &selection.lease))
        {
            return Err(Denied::Unauthorized);
        }
        state
            .trust
            .approve_selected_rgb(now, selection.phone, target)?;
        Ok(true)
    }

    pub(super) async fn post_rgb(
        &self,
        clock: impl Fn() -> Host,
        proof: Option<&str>,
        data: &[u8],
    ) -> Outcome<Wire> {
        let rgb = self.rgb_endpoint().ok_or(Denied::Inactive)?;
        let Brightness { id, value } = decode(data)?;
        if value > 100 {
            return Err(Denied::Invalid);
        }
        let proof = proof.ok_or(Denied::Unauthorized)?;
        let pending =
            self.lock()?
                .trust
                .queue_selected_rgb(clock(), id, proof, value, &rgb.control)?;
        let staged = tokio::time::timeout(Duration::from_millis(1200), pending)
            .await
            .map_err(|_| Denied::Conflict)?
            .map_err(|_| Denied::Conflict)?
            .map_err(preview::engine_denied)?;
        if !self.lock()?.trust.permits(clock(), id, proof, Right::Read) {
            return Err(Denied::Unauthorized);
        }
        Ok(Wire::ok(
            json!({ "staged": staged, "output": "targeted-rgb" }),
        ))
    }
}
