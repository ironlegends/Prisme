//! One-shot boundary for an already initialized, single-report USB RGB output.
//! One mapped, already initialized output, admitted locally for one scoped phone lease.
use super::*;
use crate::{engine::Frame, hardware::ScopedRgbError};
use std::sync::Weak;

#[cfg(feature = "mobile-trust-rgb-owner")]
static OWNER_VIEW: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "mobile-trust-rgb-owner")]
pub(crate) fn set_native_owner_view(enabled: bool) {
    OWNER_VIEW.store(enabled, Ordering::Release);
}

pub(crate) struct LocalRgbApproval {
    zone: &'static str,
    connection: Weak<()>,
    generation: u64,
    epoch: u64,
    ticket: u64,
    permit: Arc<Permit>,
    #[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
    bound: AtomicBool,
}

fn ready(rt: &Runtime, zone: &str) -> bool {
    rt.fetched
        && rt.settle == 0
        && rt.look.scene == Scene::Solid
        && rt.view.scene == Scene::Solid
        && rt.view.permits_mobile(Scene::Solid, false)
        && !rt.mobile_frozen()
        && rt.lamp.is_none()
        && rt.sdk.is_none()
        && rt
            .view
            .mobile_devices()
            .any(|d| d.id == zone && d.active && d.kind == "usb")
        && !rt
            .look
            .sampling
            .routes
            .get(zone)
            .is_some_and(|route| route.delay_ms > 0)
}

#[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
const SINGLE_RGB: [&str; 2] = ["base", "pad"];

#[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
impl View {
    pub(crate) fn local_rgb(&self, epoch: Option<u64>) -> &'static [&'static str] {
        if epoch != Some(self.source_epoch) {
            return &[];
        }
        match self.local_rgb {
            1 => &["base"],
            2 => &["pad"],
            3 => &SINGLE_RGB,
            _ => &[],
        }
    }
}

#[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
pub(in crate::runtime) fn local_zones(rt: &Runtime) -> u8 {
    #[cfg(feature = "mobile-trust-rgb-owner")]
    if !cfg!(test) && !OWNER_VIEW.load(Ordering::Acquire) {
        return 0;
    }
    SINGLE_RGB
        .into_iter()
        .enumerate()
        .fold(0, |mask, (i, zone)| {
            let ready = rt.view.source_epoch == rt.output_epoch
                && ready(rt, zone)
                && rt
                    .outputs
                    .iter()
                    .filter(|out| out.single_report_target(zone).is_some())
                    .count()
                    == 1;
            mask | (u8::from(ready) << i)
        })
}

impl LocalRgbApproval {
    // Called after the local owner confirms this one mapped zone. It accepts a
    // desktop generation, never a caller-provided preview or Studio permit.
    fn confirm_locally(
        rt: &Runtime,
        zone: &'static str,
        desktop: Arc<desktop::MobileAccess>,
        until: Instant,
        grant: Option<std::ops::Range<u64>>,
    ) -> Option<Arc<Self>> {
        let epoch = rt.view.source_epoch;
        if !ready(rt, zone)
            || epoch != rt.output_epoch
            || until <= Instant::now()
            || desktop.epoch() != epoch
            || !desktop.confirmed()
        {
            return None;
        }
        let mut matches = rt
            .outputs
            .iter()
            .filter_map(|out| out.single_report_target(zone));
        let connection = Arc::downgrade(matches.next()?);
        if matches.next().is_some() {
            return None;
        }
        let permit = Permit::for_desktop(until, desktop);
        let permit = if let Some(grant) = grant {
            permit.with_grant_clock(grant, false)
        } else {
            permit
        };
        Some(Arc::new(Self {
            zone,
            connection,
            generation: rt.view.source_generation,
            epoch,
            ticket: rt.view.completed,
            permit: Arc::new(permit),
            #[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
            bound: AtomicBool::new(false),
        }))
    }
}

pub(crate) struct RgbJob(RgbTask);

pub(crate) type RgbPending = oneshot::Receiver<Result<bool, StatusError>>;

enum RgbTask {
    Select {
        zone: &'static str,
        desktop: Arc<desktop::MobileAccess>,
        until: Instant,
        grant: Option<std::ops::Range<u64>>,
        reply: oneshot::Sender<Option<Arc<LocalRgbApproval>>>,
        pending: Flight,
    },
    Stage {
        overlay: RgbOverlay,
        reply: oneshot::Sender<Result<bool, StatusError>>,
        pending: Flight,
    },
}

/// Kept by the existing Studio worker, never serialized into the owner's Look.
pub(in crate::runtime) struct RgbOverlay {
    approval: Arc<LocalRgbApproval>,
    tickets: Arc<AtomicU64>,
    value: u8,
    pending_frame: bool,
    touched: bool,
    retired: bool,
}

impl Control {
    #[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
    pub(crate) fn current_rgb_selection(
        &self,
        a: &LocalRgbApproval,
        view: &View,
        epoch: Option<u64>,
    ) -> bool {
        epoch == Some(a.epoch)
            && a.connection.strong_count() != 0
            && view.local_rgb(epoch).contains(&a.zone)
            && view.completed == a.ticket
            && self.local_tickets.load(Ordering::Acquire) == a.ticket
            && view.source_generation == a.generation
    }

    // Local owner-side request only; the runtime alone identifies its live Output.
    pub(crate) fn select_local_rgb(
        &self,
        zone: &'static str,
        desktop: Arc<desktop::MobileAccess>,
        until: Instant,
        grant: Option<std::ops::Range<u64>>,
    ) -> Result<oneshot::Receiver<Option<Arc<LocalRgbApproval>>>, StatusError> {
        self.enqueue(desktop.epoch(), |reply, pending| {
            Command::TargetedRgb(RgbJob(RgbTask::Select {
                zone,
                desktop,
                until,
                grant,
                reply,
                pending,
            }))
        })
    }

    #[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
    pub(crate) fn stage_bound_rgb(
        &self,
        approval: Arc<LocalRgbApproval>,
        value: u8,
    ) -> Result<RgbPending, StatusError> {
        if !approval.bound.load(Ordering::Acquire) {
            return Err(StatusError::Denied);
        }
        self.submit_rgb(approval, value)
    }

    fn submit_rgb(
        &self,
        approval: Arc<LocalRgbApproval>,
        value: u8,
    ) -> Result<RgbPending, StatusError> {
        let value = bounded(value)?;
        if self.local_tickets.load(Ordering::Acquire) != approval.ticket {
            return Err(StatusError::Denied);
        }
        let permit = approval.permit.clone();
        permit.commit(
            |_| true,
            || {
                self.enqueue(permit.epoch(), |reply, pending| {
                    Command::TargetedRgb(RgbJob(RgbTask::Stage {
                        overlay: RgbOverlay {
                            approval,
                            tickets: self.local_tickets.clone(),
                            value,
                            pending_frame: true,
                            touched: false,
                            retired: false,
                        },
                        reply,
                        pending,
                    }))
                })
            },
        )
    }
}

impl LocalRgbApproval {
    #[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
    pub(crate) fn bind_to_desktop(
        &self,
        desktop: &Arc<desktop::MobileAccess>,
        until: Instant,
        grant: &std::ops::Range<u64>,
    ) -> bool {
        self.permit.is_local_rgb_candidate(desktop, until, grant)
            && self
                .permit
                .commit(
                    |_| true,
                    || {
                        if self.bound.swap(true, Ordering::AcqRel) {
                            Err(StatusError::Denied)
                        } else {
                            Ok(())
                        }
                    },
                )
                .is_ok()
    }

    #[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
    pub(crate) fn revoke(&self) {
        self.permit.revoke();
    }

    #[cfg(any(feature = "mobile-trust-rgb-owner", feature = "mobile-trust-panel-lab"))]
    pub(crate) fn bound_live(&self) -> bool {
        self.bound.load(Ordering::Acquire) && self.permit.commit(|_| true, || Ok(())).is_ok()
    }

    pub(in crate::runtime) fn matches(&self, out: &Output) -> bool {
        out.single_report_target(self.zone)
            .is_some_and(|current| std::ptr::eq(Arc::as_ptr(current), self.connection.as_ptr()))
    }
}

impl RgbJob {
    pub(in crate::runtime) fn run(
        self,
        rt: &mut Runtime,
        sent: &AtomicU64,
        ticket: u64,
        before_accept: impl FnOnce(),
    ) {
        match self.0 {
            RgbTask::Select {
                zone,
                desktop,
                until,
                grant,
                reply,
                pending,
            } => {
                before_accept();
                let current = rt.view.completed == ticket && sent.load(Ordering::Acquire) == ticket;
                let approval = current
                    .then(|| LocalRgbApproval::confirm_locally(rt, zone, desktop, until, grant))
                    .flatten();
                drop(pending);
                let _ = reply.send(approval);
            }
            RgbTask::Stage {
                mut overlay,
                reply,
                pending,
            } => {
                let queued = std::ptr::eq(overlay.tickets.as_ref(), sent)
                    && ticket == overlay.approval.ticket;
                before_accept();
                let decision = if queued && overlay.eligible(rt, None) && !reply.is_closed() {
                    match rt.rgb_overlay.as_ref() {
                        Some(old)
                            if old.retired || !Arc::ptr_eq(&old.approval, &overlay.approval) =>
                        {
                            Err(StatusError::Denied)
                        }
                        Some(old) => {
                            let changed = overlay.value != old.value;
                            overlay.pending_frame = old.pending_frame || changed;
                            overlay.touched = old.touched;
                            Ok(changed)
                        }
                        None => Ok(true),
                    }
                } else {
                    Err(StatusError::Denied)
                };
                let stage = decision.is_ok();
                drop(pending);
                // The receipt acknowledges a staged setting, not any driver/device action.
                // Only an already scheduled renderer tick may put bytes on the sink.
                if reply.send(decision).is_ok() && stage {
                    rt.rgb_overlay = Some(overlay);
                }
            }
        }
    }
}

pub(in crate::runtime) struct OutputAuthority {
    epoch: Option<u64>,
    lost: std::cell::Cell<bool>,
    #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
    observed: Option<Arc<dyn Fn() -> Option<u64> + Send + Sync>>,
}

impl OutputAuthority {
    pub(in crate::runtime) fn for_tick(rt: &Runtime) -> Self {
        let epoch = rt
            .rgb_overlay
            .as_ref()
            .map(|overlay| overlay.approval.epoch);
        Self {
            epoch,
            lost: std::cell::Cell::new(
                epoch.is_some_and(|e| rt.view.source_epoch != e || rt.output_epoch != e),
            ),
            #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
            observed: rt.rgb_fixture_epoch.clone(),
        }
    }

    fn observed(&self) -> Option<u64> {
        #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
        if let Some(sample) = &self.observed {
            return sample();
        }
        desktop::mobile_epoch()
    }

    fn cached_epoch(&self) -> Option<u64> {
        self.epoch.filter(|_| !self.lost.get())
    }

    fn observe(&self, sample: impl FnOnce() -> Option<u64>) -> Option<u64> {
        let expected = self.cached_epoch()?;
        if sample() != Some(expected) {
            // Any loss stays fatal for this whole renderer tick, even if the desktop returns.
            self.lost.set(true);
            return None;
        }
        Some(expected)
    }

    fn check_epoch(&self, sample: impl FnOnce() -> Option<u64>) -> Result<(), String> {
        (self.epoch.is_none() || self.observe(sample).is_some())
            .then_some(())
            .ok_or_else(|| "Bureau indisponible, sorties annulées.".into())
    }

    pub(in crate::runtime) fn check(&self) -> Result<(), String> {
        self.check_epoch(|| self.observed())
    }

    pub(in crate::runtime) fn check_fast(&self) -> Result<(), String> {
        #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
        if self.observed.is_some() {
            return self.check();
        }
        self.check_epoch(|| (desktop::powered() == Some(true)).then(desktop::output_epoch))
    }
}

impl RgbOverlay {
    fn live(
        &self,
        source: u64,
        output: u64,
        completed: u64,
        observed: Option<Option<u64>>,
    ) -> bool {
        self.approval
            .permit
            .commit_using(
                |desktop| match observed {
                    Some(observed) => desktop.check(observed),
                    None => desktop.confirmed(),
                },
                |epoch| {
                    epoch == source
                        && epoch == output
                        && completed == self.approval.ticket
                        && self.tickets.load(Ordering::Acquire) == completed
                },
                || Ok(()),
            )
            .is_ok()
    }

    fn same_output(&self, rt: &Runtime) -> bool {
        let a = &self.approval;
        a.epoch == rt.view.source_epoch
            && a.epoch == rt.output_epoch
            && rt.outputs.iter().any(|out| a.matches(out))
            && rt
                .view
                .mobile_devices()
                .any(|d| d.id == a.zone && d.active && d.kind == "usb")
    }

    fn eligible(&self, rt: &Runtime, authority: Option<&OutputAuthority>) -> bool {
        let a = &self.approval;
        a.generation == rt.view.source_generation
            && ready(rt, a.zone)
            && self.same_output(rt)
            && self.live(
                rt.view.source_epoch,
                rt.output_epoch,
                rt.view.completed,
                authority.map(OutputAuthority::cached_epoch),
            )
    }

    fn handoff(
        &self,
        rt: &mut Runtime,
        authority: &OutputAuthority,
    ) -> Result<bool, ScopedRgbError> {
        let zone = self.approval.zone;
        let (epoch, output, completed) = (rt.view.source_epoch, rt.output_epoch, rt.view.completed);
        let allowed = || {
            let observed = authority.observe(|| authority.observed());
            observed.is_some() && self.live(epoch, output, completed, Some(observed))
        };
        let samples = rt
            .view
            .layout
            .rgb_row(zone, &rt.pic, rt.view.brightness)
            .ok_or(ScopedRgbError::Refused)?;
        let mut frame = Frame::from([(zone.into(), samples)]);
        rt.look
            .paint
            .apply(&mut frame, rt.p.brightness, 0, rt.view.brightness);
        let mut look = Look::default_cover(Scene::Solid);
        let mut tint = rt.look.calibration.get(zone).copied().unwrap_or_default();
        tint.brightness = self.value;
        look.calibration.insert(zone.into(), tint);
        if let Some(balance) = rt.look.balance.get(zone) {
            look.balance.insert(zone.into(), *balance);
        }
        look.tune(&mut frame);
        rt.look.paint.map_outputs(&mut frame);
        rt.outputs
            .iter_mut()
            .find(|out| self.approval.matches(out))
            .ok_or(ScopedRgbError::Refused)?
            .targeted_handoff(
                zone,
                &self
                    .approval
                    .connection
                    .upgrade()
                    .ok_or(ScopedRgbError::Refused)?,
                &frame,
                allowed,
            )
    }

    // Returns true only when waiting on a fresh, locally authorized projection.
    fn restore_on_local_tick(
        &self,
        rt: &mut Runtime,
        changed: bool,
        authority: &OutputAuthority,
    ) -> Result<bool, String> {
        let a = &self.approval;
        let current_desktop = || authority.cached_epoch().is_some();
        if !current_desktop() {
            return Ok(false);
        }
        let completed = rt.view.completed;
        let current = || self.tickets.load(Ordering::Acquire) == completed;
        if !current()
            || !rt.fetched
            || (!changed && rt.settle != 0)
            || rt.view.pending
            || rt.view.in_queue
            || rt.view.paused
            || rt.view.restoration.is_some()
            || rt.view.held != Mode::default()
        {
            return Ok(true);
        }
        if let Some(out) = rt.outputs.iter_mut().find(|out| a.matches(out)) {
            // No stale frame or expired phone permit. Check original local desktop
            // authority at the handoff, and feed driver errors to the renderer's fail-stop.
            let Some(connection) = a.connection.upgrade() else {
                return Ok(false);
            };
            match out.targeted_handoff(a.zone, &connection, &rt.view.samples, || {
                current() && authority.observe(|| authority.observed()).is_some()
            }) {
                Ok(_) => return Ok(false),
                Err(ScopedRgbError::Driver(error)) => return Err(error),
                Err(ScopedRgbError::Refused) => {}
            }
        }
        Ok(current_desktop() && !current())
    }

    pub(in crate::runtime) fn on_tick(
        rt: &mut Runtime,
        changed: bool,
        authority: &OutputAuthority,
    ) -> Result<Option<Arc<LocalRgbApproval>>, String> {
        Self::on_tick_after(rt, changed, authority, || {})
    }

    fn on_tick_after(
        rt: &mut Runtime,
        changed: bool,
        authority: &OutputAuthority,
        after_handoff: impl FnOnce(),
    ) -> Result<Option<Arc<LocalRgbApproval>>, String> {
        let Some(mut overlay) = rt.rgb_overlay.take() else {
            return Ok(None);
        };
        if !overlay.same_output(rt) {
            return Ok(None);
        } // Stopped/replaced/epoch change: never restore.
        let target = overlay.approval.clone();
        if !overlay.retired && overlay.eligible(rt, Some(authority)) {
            if !changed && !overlay.pending_frame {
                rt.rgb_overlay = Some(overlay);
                return Ok(None);
            }
            let written = match overlay.handoff(rt, authority) {
                Ok(changed) => Some(changed),
                Err(ScopedRgbError::Refused) => None,
                Err(ScopedRgbError::Driver(error)) => return Err(error),
            };
            overlay.touched |= written == Some(true);
            after_handoff();
            if written.is_some() && overlay.eligible(rt, Some(authority)) {
                overlay.pending_frame = false;
                rt.rgb_overlay = Some(overlay);
                return Ok(Some(target));
            }
            if overlay.touched {
                overlay.retired = true;
                rt.rgb_overlay = Some(overlay);
                return Ok(Some(target)); // If one report escaped, restore on the next local tick.
            }
        }
        overlay.retired = true; // Never revive if the host/permit subsequently looks valid.
        if !overlay.touched {
            return Ok(None);
        }
        if overlay.restore_on_local_tick(rt, changed, authority)? {
            rt.rgb_overlay = Some(overlay);
        }
        // Active or retiring, keep the selected endpoint out of the ordinary USB loop
        // for this turn. Other controllers keep their independently scheduled output.
        Ok(Some(target))
    }
}

#[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
pub(crate) mod tests;
