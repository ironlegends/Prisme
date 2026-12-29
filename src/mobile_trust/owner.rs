//! Owner-only projection, durable management and optional local generation control.
use super::*;
#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(
        test,
        feature = "mobile-trust-router",
        feature = "mobile-trust-panel-lab"
    )
))]
mod rgb_owner;

// The same projection renders the lab's transitions; this build cannot enter them.
#[cfg_attr(not(all(test, feature = "mobile-trust-panel-lab")), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OwnerPhase {
    #[cfg_attr(not(feature = "mobile-trust-experimental"), allow(dead_code))]
    Managed,
    Off,
    #[cfg(feature = "mobile-trust-router")]
    Connecting,
    #[cfg(feature = "mobile-trust-router")]
    Stopping,
    Ready,
    Compare,
    AwaitCandidate,
    InviteExpired,
    Approve {
        id: Uuid,
        lighting: bool,
    },
    Recovery {
        pending: Option<Uuid>,
        reset: bool,
    },
    Unavailable,
    StopUnknown,
}
pub(crate) struct OwnerView {
    pub phase: OwnerPhase,
    pub devices: Vec<OwnerDevice>,
    pub notice: Option<&'static str>,
}
pub(crate) struct OwnerDevice {
    pub id: Uuid,
    pub name: String,
    pub lighting: bool,
}

#[cfg_attr(not(all(test, feature = "mobile-trust-panel-lab")), allow(dead_code))]
pub(crate) enum OwnerAction {
    Arm,
    Invite {
        lighting: bool,
    },
    Compare {
        code: String,
    },
    CancelInvite,
    Approve(Uuid),
    Revoke(Uuid),
    #[cfg(feature = "mobile-trust-thermal-owner")]
    ApproveThermals(Uuid),
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(
            test,
            feature = "mobile-trust-router",
            feature = "mobile-trust-panel-lab"
        )
    ))]
    ApproveRgb {
        phone: Uuid,
        zone: &'static str,
    },
    Stop,
    Recover(Uuid),
    ResetAll,
}
pub(super) const REFUSED: &str = "Action refusée. Vérifie l’appareil ou l’étape en cours.";
#[cfg(all(test, feature = "mobile-trust-panel-lab"))]
pub(super) const SAVE_FAILED: &str = "Access stopped. The change could not be saved.";

pub(super) fn devices(registry: Option<&Registry>) -> Vec<OwnerDevice> {
    registry
        .into_iter()
        .flat_map(|r| &r.grants)
        .map(|(id, grant)| OwnerDevice {
            id: *id,
            name: grant.name.clone(),
            lighting: grant.scope.lighting || grant.scope.devices,
        })
        .collect()
}

pub(super) fn recovery_phase(dir: &Path, origin: &str, strict: bool) -> OwnerPhase {
    let Ok(vault) = Vault::locked(dir) else {
        return OwnerPhase::Unavailable;
    };
    let (Ok(run), Ok(pending)) = (vault.running(), vault.pending()) else {
        return OwnerPhase::Unavailable;
    };
    if run.is_none() && pending.is_none() {
        return OwnerPhase::Unavailable;
    }
    let known = vault.load(origin).ok().flatten();
    if strict && known.is_none() {
        return OwnerPhase::Unavailable;
    }
    OwnerPhase::Recovery {
        pending: recovery::recoverable_id(run.as_deref(), pending.as_deref())
            .filter(|id| known.as_ref().is_some_and(|r| r.grants.contains_key(id))),
        reset: true,
    }
}

#[cfg(feature = "mobile-trust-experimental")]
pub(crate) struct OwnerStore {
    dir: PathBuf,
    origin: String,
    #[cfg(not(feature = "mobile-trust-router"))]
    opened: Option<(Vault, Registry)>,
    #[cfg(feature = "mobile-trust-router")]
    opened: Option<Arc<router::Router>>,
    #[cfg(feature = "mobile-trust-router")]
    studio: Option<crate::runtime::mobile::TrustedStudio>,
    #[cfg(feature = "mobile-trust-router")]
    running: Option<server::Running>,
    #[cfg(feature = "mobile-trust-router")]
    private: bool,
    #[cfg(feature = "mobile-trust-router")]
    invitation: Option<String>,
    #[cfg(feature = "mobile-trust-router")]
    invitation_id: Option<Uuid>,
    view: OwnerView,
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(
            test,
            feature = "mobile-trust-router",
            feature = "mobile-trust-panel-lab"
        )
    ))]
    rgb_local: Option<rgb_owner::Local>,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    rgb_target: Option<router::rgb::TargetedRgb>,
}

#[cfg(feature = "mobile-trust-experimental")]
impl OwnerStore {
    pub(crate) fn open(dir: &Path, origin: &str) -> Self {
        Self::open_target(
            dir,
            origin,
            #[cfg(feature = "mobile-trust-router")]
            None,
        )
    }

    pub(crate) fn open_target(
        dir: &Path,
        origin: &str,
        #[cfg(feature = "mobile-trust-router")] studio: Option<
            crate::runtime::mobile::TrustedStudio,
        >,
    ) -> Self {
        let mut store = Self {
            dir: dir.into(),
            origin: origin.into(),
            opened: None,
            #[cfg(feature = "mobile-trust-router")]
            studio,
            #[cfg(feature = "mobile-trust-router")]
            running: None,
            #[cfg(feature = "mobile-trust-router")]
            private: false,
            #[cfg(feature = "mobile-trust-router")]
            invitation: None,
            #[cfg(feature = "mobile-trust-router")]
            invitation_id: None,
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(
                    test,
                    feature = "mobile-trust-router",
                    feature = "mobile-trust-panel-lab"
                )
            ))]
            rgb_local: None,
            #[cfg(feature = "mobile-trust-rgb-owner")]
            rgb_target: None,
            view: OwnerView {
                phase: OwnerPhase::Unavailable,
                devices: Vec::new(),
                notice: None,
            },
        };
        if private_origin(origin) {
            store.reload();
            store.update_devices();
        }
        store
    }
    fn reload(&mut self) {
        self.release();
        #[cfg(not(feature = "mobile-trust-router"))]
        {
            self.opened = Vault::open(&self.dir, &self.origin).ok();
        }
        #[cfg(feature = "mobile-trust-router")]
        {
            self.opened = router::Router::open(&self.dir, &self.origin, self.studio.clone())
                .ok()
                .map(Arc::new);
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        self.attach_rgb_target();
        self.view.phase = if self.opened.is_some() {
            if cfg!(feature = "mobile-trust-router") {
                OwnerPhase::Off
            } else {
                OwnerPhase::Managed
            }
        } else {
            recovery_phase(&self.dir, &self.origin, true)
        };
    }
    fn update_devices(&mut self) {
        #[cfg(not(feature = "mobile-trust-router"))]
        {
            self.view.devices = devices(self.opened.as_ref().map(|(_, registry)| registry));
        }
        #[cfg(feature = "mobile-trust-router")]
        {
            self.view.devices = match self
                .opened
                .as_ref()
                .map(|route| route.devices())
                .transpose()
            {
                Ok(devices) => devices.unwrap_or_default(),
                Err(_) => {
                    self.release();
                    self.view.phase = OwnerPhase::Unavailable;
                    Vec::new()
                }
            };
        }
    }
    fn release(&mut self) {
        #[cfg(feature = "mobile-trust-router")]
        let _ = self.stop();
        let opened = self.opened.take();
        #[cfg(feature = "mobile-trust-router")]
        if let Some(route) = &opened {
            route.disarm();
        }
        drop(opened);
    }
    #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
    pub(super) fn fixture_router(&self) -> Arc<router::Router> {
        Arc::clone(self.opened.as_ref().unwrap())
    }
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn lights(&self) -> Option<&Arc<router::Router>> {
        self.opened.as_ref().filter(|r| r.lighting())
    }
    pub(crate) fn snapshot(&self) -> &OwnerView {
        &self.view
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn with_private_route(mut self) -> Self {
        self.private = true;
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if self.rgb_enabled()
            && let Some(route) = self.opened.as_mut().and_then(Arc::get_mut)
        {
            route.lights = Some(Default::default());
        }
        self
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn origin(&self) -> &str {
        &self.origin
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn port(&self) -> Option<u16> {
        self.running
            .as_ref()
            .filter(|_| !self.stopping())
            .map(server::Running::port)
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn studio(&self) -> bool {
        self.studio.is_some()
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn invitation(&self) -> Option<&str> {
        self.invitation
            .as_deref()
            .filter(|_| self.view.phase == OwnerPhase::Compare)
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn invitation_id(&self) -> Option<Uuid> {
        self.invitation_id
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn stopping(&self) -> bool {
        self.view.phase == OwnerPhase::Stopping
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn request_stop(&mut self) -> Result<(), &'static str> {
        let Some(run) = &mut self.running else {
            return self.dispatch(OwnerAction::Stop);
        };
        run.begin_stop();
        self.view.phase = OwnerPhase::Stopping;
        self.view.notice = None;
        self.clear_local().map_err(|_| REFUSED)
    }
    #[cfg(feature = "mobile-trust-router")]
    fn clear_local(&mut self) -> Outcome<()> {
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if self.rgb_target.is_some() {
            crate::runtime::mobile::targeted_rgb::set_native_owner_view(false);
        }
        self.invitation = None;
        self.invitation_id = None;
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-panel-lab")
        ))]
        let local = self.rgb_local.take();
        #[cfg(all(test, feature = "mobile-trust-panel-lab"))]
        if let Some((generation, _)) = local.as_ref().and_then(|local| local.fixture) {
            let route = self.opened.as_ref().ok_or(Denied::Storage)?;
            route.halt(generation)?;
            route.joined(generation)?;
            self.view.phase = OwnerPhase::Off;
        }
        #[cfg(all(
            feature = "mobile-trust-rgb-owner",
            not(all(test, feature = "mobile-trust-panel-lab"))
        ))]
        drop(local);
        Ok(())
    }
    #[cfg(feature = "mobile-trust-router")]
    fn stop(&mut self) -> Outcome<()> {
        self.clear_local()?;
        if let Some(mut run) = self.running.take() {
            self.view.notice = run.stop()?;
            self.view.phase = OwnerPhase::Off;
        }
        Ok(())
    }
    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn poll(&mut self) -> bool {
        if self.stopping() {
            if !self.running.as_mut().is_some_and(server::Running::drained) {
                return false;
            }
            let _ = self.dispatch(OwnerAction::Stop);
            return true;
        }
        #[cfg(all(test, feature = "mobile-trust-panel-lab"))]
        if self.running.is_none()
            && let Some(changed) = self.poll_rgb_owner()
        {
            return changed;
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        let listed = self.opened.as_ref().is_some_and(|route| {
            route
                .phones_changed
                .swap(false, std::sync::atomic::Ordering::AcqRel)
        });
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if listed {
            self.update_devices();
        }
        let (Some(run), Some(route)) = (&self.running, &self.opened) else {
            return false;
        };
        let before = (self.view.phase, self.invitation_id);
        let status = if run.finished() {
            Err(Denied::Storage)
        } else if run.link_ended() {
            Err(Denied::Inactive)
        } else {
            route.owner_phase(run.id(), || run.host())
        };
        match status {
            Ok((OwnerPhase::Ready, _)) if !run.ready() => {
                self.view.phase = OwnerPhase::Connecting;
            }
            Ok((phase, ticket)) => {
                if self.view.phase == OwnerPhase::Connecting {
                    self.view.notice = Some("Liaison privée établie.");
                }
                self.view.phase = phase;
                self.invitation_id = ticket;
                if phase != OwnerPhase::Compare {
                    self.invitation = None;
                }
            }
            Err(Denied::Inactive) if self.stop().is_ok() => {
                self.view
                    .notice
                    .get_or_insert("Accès fermé : bureau indisponible.");
            }
            Err(_) => {
                self.release();
                self.view.phase = recovery_phase(&self.dir, &self.origin, true);
                self.view.notice =
                    Some(self.storage_notice("Accès fermé : vérification locale requise."));
                self.update_devices();
            }
        }
        let changed = before != (self.view.phase, self.invitation_id);
        #[cfg(feature = "mobile-trust-rgb-owner")]
        return self.poll_rgb_owner().unwrap_or(false) || changed || listed;
        #[cfg(not(feature = "mobile-trust-rgb-owner"))]
        changed
    }
    #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
    pub(super) fn fixture_arm(
        &mut self,
        desktop: Arc<MobileAccess>,
        clock: impl Fn() -> Host + Send + Sync + 'static,
    ) -> Outcome<()> {
        if self.running.is_some() || self.view.phase != OwnerPhase::Off {
            return Err(Denied::Inactive);
        }
        let route = self.opened.as_ref().ok_or(Denied::Storage)?.clone();
        self.running = Some(server::Running::start_with(route, desktop, clock, false)?);
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if self.rgb_enabled() {
            self.rgb_local = Some(rgb_owner::Local::default());
        }
        self.poll();
        Ok(())
    }
    #[cfg(feature = "mobile-trust-thermal-owner")]
    pub(crate) fn approve_thermals(
        &mut self,
        phone: Uuid,
        feed: ThermalFeed,
    ) -> Result<(), &'static str> {
        let run = self
            .running
            .as_ref()
            .filter(|_| self.view.phase == OwnerPhase::Ready)
            .ok_or(REFUSED)?;
        self.opened
            .as_ref()
            .ok_or(REFUSED)?
            .approve_thermals(run.id(), || run.host(), phone, feed)
            .map_err(|_| REFUSED)?;
        self.view.notice =
            Some("Lecture des capteurs autorisée pour cette session · actualise sur le téléphone.");
        Ok(())
    }

    fn storage_notice(&self, fallback: &'static str) -> &'static str {
        #[cfg(feature = "mobile-trust-router")]
        if self.private && server::unconfirmed() {
            return private_route::CLEANUP;
        }
        fallback
    }

    pub(crate) fn dispatch(&mut self, action: OwnerAction) -> Result<(), &'static str> {
        #[cfg(feature = "mobile-trust-router")]
        if self.stopping() && !matches!(action, OwnerAction::Stop) {
            return Err(REFUSED);
        }
        let result = match self.apply(action) {
            Ok(note) => Ok(note),
            Err(Denied::Storage) => {
                self.release();
                self.view.phase = recovery_phase(&self.dir, &self.origin, true);
                Err(self.storage_notice("Modification non confirmée. L’accès reste fermé."))
            }
            Err(_) => Err(REFUSED),
        };
        self.update_devices();
        self.view.notice = Some(match result {
            Ok(note) | Err(note) => note,
        });
        result.map(|_| ())
    }
    fn apply(&mut self, action: OwnerAction) -> Outcome<&'static str> {
        use OwnerPhase::*;
        use recovery::Decision;
        let decision = match (self.view.phase, action) {
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(
                    test,
                    feature = "mobile-trust-router",
                    feature = "mobile-trust-panel-lab"
                )
            ))]
            (Ready, action @ OwnerAction::ApproveRgb { .. }) => {
                return self.approve_rgb_owner(action);
            }
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(
                    test,
                    feature = "mobile-trust-router",
                    feature = "mobile-trust-panel-lab"
                )
            ))]
            (_, OwnerAction::Stop) if self.rgb_local.is_some() => {
                self.stop()?;
                return Ok("Accès RGB arrêté.");
            }
            (Managed | Off | Ready, OwnerAction::Revoke(id)) => {
                #[cfg(not(feature = "mobile-trust-router"))]
                {
                    let (vault, registry) = self.opened.as_mut().ok_or(Denied::Storage)?;
                    vault.revoke_disarmed(registry, id)?;
                }
                #[cfg(feature = "mobile-trust-router")]
                self.opened.as_ref().ok_or(Denied::Storage)?.revoke(id)?;
                return Ok("Appareil révoqué.");
            }
            #[cfg(feature = "mobile-trust-router")]
            (Off, OwnerAction::Arm) if self.running.is_none() => {
                if let Some(studio) = &self.studio {
                    studio
                        .status(Host::native().desktop)
                        .map_err(preview::engine_denied)?;
                }
                let route = self.opened.as_ref().ok_or(Denied::Storage)?.clone();
                #[cfg(any(
                    feature = "mobile-trust-rgb-owner",
                    all(test, feature = "mobile-trust-panel-lab")
                ))]
                if route.rgb.as_ref().is_some_and(|rgb| !rgb.native) {
                    return Err(Denied::Inactive);
                }
                #[cfg(feature = "mobile-trust-rgb-owner")]
                if self.rgb_target.is_some() && route.rgb.as_ref().is_none_or(|rgb| !rgb.native) {
                    return Err(Denied::Inactive);
                }
                self.running = Some(server::Running::start(route, self.private)?);
                #[cfg(feature = "mobile-trust-rgb-owner")]
                if self.rgb_enabled() {
                    self.rgb_local = Some(rgb_owner::Local::default());
                    crate::runtime::mobile::targeted_rgb::set_native_owner_view(true);
                }
                self.poll();
                if self.port().is_none() {
                    return Err(Denied::Inactive);
                }
                if self.private {
                    return Ok("Connexion à l’iPhone par Tailscale.");
                }
                #[cfg(feature = "mobile-trust-rgb-owner")]
                if self.rgb_enabled() {
                    return Ok("Périmètre RGB local armé · sélectionne le téléphone et la zone.");
                }
                return Ok(if self.studio() {
                    "Studio sans sorties armé sur la boucle locale."
                } else {
                    "Aperçu privé armé sur la boucle locale."
                });
            }
            #[cfg(feature = "mobile-trust-router")]
            (_, OwnerAction::Stop) if self.running.is_some() => {
                self.stop()?;
                return Ok("Accès arrêté.");
            }
            #[cfg(feature = "mobile-trust-router")]
            (
                _,
                action @ (OwnerAction::Invite { .. }
                | OwnerAction::Compare { .. }
                | OwnerAction::CancelInvite
                | OwnerAction::Approve(_)),
            ) => {
                let run = self.running.as_ref().ok_or(Denied::Inactive)?;
                let route = self.opened.as_ref().ok_or(Denied::Storage)?;
                let result =
                    route.owner_enrollment(run.id(), || run.host(), self.invitation_id, action)?;
                if result.is_some() {
                    self.invitation = result;
                }
                self.poll();
                return Ok("Action locale acceptée.");
            }
            (
                Recovery {
                    pending: Some(id), ..
                },
                OwnerAction::Recover(expected),
            ) if id == expected => Decision::FinishPending(id),
            (Recovery { reset: true, .. }, OwnerAction::ResetAll) => Decision::ResetKnown,
            _ => return Err(Denied::Unauthorized),
        };
        recovery::recover(&self.dir, &self.origin, decision)?;
        self.reload();
        Ok("Récupération enregistrée. L’accès reste fermé.")
    }
}
#[cfg(feature = "mobile-trust-router")]
impl Drop for OwnerStore {
    fn drop(&mut self) {
        self.release();
    }
}
