//! Local mode reducer, exercised with the injected renderer, no listener.
use super::*;
use router::rgb::{Selection, TargetedRgb};

#[derive(Default)]
pub(super) struct Local {
    #[cfg(test)]
    pub(super) fixture: Option<(Uuid, fn() -> Host)>,
    pending: Option<Selection>,
    zones: &'static [&'static str],
}

impl Local {
    fn context(&self, run: Option<&server::Running>) -> Option<(Uuid, Host)> {
        #[cfg(test)]
        if let Some((id, clock)) = self.fixture {
            return Some((id, clock()));
        }
        run.map(|run| (run.id(), run.host()))
    }
}

impl OwnerStore {
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn open_rgb(
        dir: &Path,
        origin: &str,
        view: Arc<std::sync::Mutex<crate::runtime::View>>,
        control: crate::runtime::mobile::Control,
    ) -> Self {
        let mut store = Self::open(dir, origin);
        store.rgb_target = Some(TargetedRgb {
            control,
            view,
            native: true,
        });
        store.attach_rgb_target();
        store
    }

    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(super) fn attach_rgb_target(&mut self) {
        if let Some(route) = self.opened.as_mut().and_then(Arc::get_mut) {
            route.rgb = self.rgb_target.clone();
        }
    }

    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn rgb_enabled(&self) -> bool {
        self.rgb_target.is_some()
            || (cfg!(test)
                && self
                    .opened
                    .as_ref()
                    .is_some_and(|router| router.rgb.is_some()))
    }
    #[cfg(all(test, feature = "mobile-trust-panel-lab"))]
    pub(in crate::mobile_trust) fn fixture_rgb(
        &mut self,
        target: TargetedRgb,
        desktop: Arc<MobileAccess>,
        clock: fn() -> Host,
    ) -> Outcome<Uuid> {
        if self.view.phase != OwnerPhase::Off || self.rgb_local.is_some() {
            return Err(Denied::Inactive);
        }
        let route = self
            .opened
            .as_mut()
            .and_then(Arc::get_mut)
            .ok_or(Denied::Inactive)?;
        let generation = route.reserve(desktop, clock)?;
        route.rgb = Some(target);
        self.rgb_local = Some(Local {
            fixture: Some((generation, clock)),
            ..Local::default()
        });
        self.view.phase = OwnerPhase::Ready;
        self.update_devices();
        self.poll();
        Ok(generation)
    }

    pub(crate) fn rgb_choices(&self) -> &[&'static str] {
        self.rgb_local.as_ref().map_or(&[], |local| local.zones)
    }

    pub(super) fn approve_rgb_owner(&mut self, action: OwnerAction) -> Outcome<&'static str> {
        let local = self.rgb_local.as_mut().ok_or(Denied::Inactive)?;
        if local.pending.is_some() {
            return Err(Denied::Conflict);
        }
        let route = self.opened.as_ref().ok_or(Denied::Inactive)?;
        let (generation, now) = local
            .context(self.running.as_ref())
            .ok_or(Denied::Inactive)?;
        route.active(generation, || now)?;
        local.pending = Some(route.select_rgb(now, action)?);
        Ok("Autorisation RGB en attente.")
    }

    pub(super) fn poll_rgb_owner(&mut self) -> Option<bool> {
        let local = self.rgb_local.as_mut()?;
        let route = self.opened.as_ref()?;
        let (generation, now) = local.context(self.running.as_ref())?;
        if route.active(generation, || now).is_err() {
            self.view.notice = Some(if self.stop().is_ok() {
                "Accès RGB fermé."
            } else {
                self.view.phase = OwnerPhase::StopUnknown;
                "Arrêt RGB à vérifier localement."
            });
            return Some(true);
        }
        let zones = if self.view.phase == OwnerPhase::Ready {
            route.rgb_zones(now)
        } else {
            local.pending = None;
            &[]
        };
        let changed = zones != local.zones;
        local.zones = zones;
        match route.poll_rgb(now, &mut local.pending) {
            Ok(false) => Some(changed),
            outcome => {
                self.view.notice = Some(if outcome.is_ok() {
                    if route.rgb.as_ref().is_some_and(|rgb| rgb.native) {
                        "Zone RGB autorisée pour ce téléphone."
                    } else {
                        "Zone RGB autorisée."
                    }
                } else {
                    "Autorisation RGB refusée."
                });
                Some(true)
            }
        }
    }
}
