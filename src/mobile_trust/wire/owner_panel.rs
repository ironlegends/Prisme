//! Projection of the synthetic owner's local authority. No socket or product UI.
use super::*;
pub(crate) use crate::mobile_trust::owner::{OwnerAction, OwnerPhase, OwnerView};
use crate::mobile_trust::owner::{REFUSED, SAVE_FAILED, devices, recovery_phase};

const STOP_UNKNOWN: &str = "Accès arrêté. Fermeture non confirmée.";

pub(crate) struct OwnerPanel {
    dir: PathBuf,
    lab: Option<Lab>,
    blocked: Option<OwnerPhase>,
    notice: Option<&'static str>,
    invitation: Option<String>,
    close_ok: bool,
}

impl OwnerPanel {
    pub(crate) fn open(dir: &Path) -> Self {
        let lab = Lab::open(dir).ok();
        let blocked = lab.is_none().then(|| recovery_phase(dir, ORIGIN, false));
        Self {
            dir: dir.into(),
            lab,
            blocked,
            notice: None,
            invitation: None,
            close_ok: true,
        }
    }

    pub(crate) fn simulate_stop_outcome(&mut self, closed: bool) {
        self.close_ok = closed;
    }

    fn phase(&self) -> OwnerPhase {
        if let Some(blocked) = self.blocked {
            return blocked;
        }
        self.lab
            .as_ref()
            .map_or(OwnerPhase::Off, |lab| lab.invites.phase(&lab.trust, host()))
    }

    pub(crate) fn snapshot(&self) -> OwnerView {
        let registry = self
            .lab
            .as_ref()
            .filter(|_| self.blocked.is_none())
            .map(|lab| &lab.trust.registry);
        OwnerView {
            phase: self.phase(),
            devices: devices(registry),
            notice: self.notice,
        }
    }

    pub(crate) fn dispatch(&mut self, action: OwnerAction) -> Result<(), &'static str> {
        self.command(action)
            .map_err(|_| self.notice.unwrap_or(REFUSED))
    }

    fn command(&mut self, action: OwnerAction) -> Outcome<()> {
        let result = self.apply(action);
        self.notice = match result {
            Ok(note) => note,
            Err(Denied::Storage) => Some(self.storage_blocked()),
            Err(_) if self.blocked == Some(OwnerPhase::StopUnknown) => Some(STOP_UNKNOWN),
            Err(_) => Some(REFUSED),
        };
        result.map(drop)
    }

    fn apply(&mut self, action: OwnerAction) -> Outcome<Option<&'static str>> {
        use OwnerPhase::*;
        let (command, note) = match (self.phase(), action) {
            (Off, OwnerAction::Arm) => (Local::Arm, None),
            (Ready, OwnerAction::Invite { lighting }) => {
                let scope = if lighting {
                    LocalScope::Lighting
                } else {
                    LocalScope::Read
                };
                (Local::Invite { scope }, None)
            }
            (Compare, OwnerAction::Compare { code }) => (Local::Compare { code }, None),
            (Approve { id, .. }, OwnerAction::Approve(selected)) if id == selected => {
                (Local::Approve { id }, Some("Appareil approuvé."))
            }
            (_, OwnerAction::Approve(_)) => return Err(Denied::Unauthorized),
            (Off | Ready, OwnerAction::Revoke(id)) => {
                (Local::Revoke { id }, Some("Appareil révoqué."))
            }
            (
                Compare | AwaitCandidate | Approve { .. } | InviteExpired,
                OwnerAction::CancelInvite,
            ) => {
                self.invitation = None;
                self.lab.as_mut().ok_or(Denied::Inactive)?.clear_pair();
                return Ok(Some("Invitation annulée."));
            }
            (_, OwnerAction::Stop) if self.lab.is_some() => {
                self.invitation = None;
                let lab = self.lab.as_mut().ok_or(Denied::Inactive)?;
                lab.local(Local::Stop)?;
                if !self.close_ok || lab.trust.listener.is_some() {
                    self.blocked = Some(StopUnknown);
                    return Err(Denied::Inactive);
                }
                lab.trust.clean_stop()?;
                self.blocked = None;
                return Ok(None);
            }
            (
                Recovery {
                    pending: Some(id), ..
                },
                OwnerAction::Recover(expected),
            ) if id == expected => {
                return self.recover(recovery::Decision::FinishPending(id));
            }
            (Recovery { reset: true, .. }, OwnerAction::ResetAll) => {
                return self.recover(recovery::Decision::ResetAll);
            }
            _ => return Err(Denied::Invalid),
        };
        let result = self.lab.as_mut().ok_or(Denied::Inactive)?.local(command)?;
        self.invitation = result["invite"].as_str().map(str::to_owned);
        Ok(note)
    }

    fn storage_blocked(&mut self) -> &'static str {
        self.invitation = None;
        let bound = self.lab.as_mut().is_some_and(|lab| {
            let _ = lab.trust.storage_result(Err(Denied::Storage));
            lab.clear_pair();
            lab.trust.listener.is_some()
        });
        self.blocked = Some(if bound {
            // Retain this vault lock until the listener confirms the same generation.
            OwnerPhase::StopUnknown
        } else {
            self.lab = None;
            recovery_phase(&self.dir, ORIGIN, false)
        });
        self.notice = Some(SAVE_FAILED);
        SAVE_FAILED
    }

    fn wire_closed(&mut self, id: Uuid) -> Outcome<()> {
        let lab = self.lab.as_mut().ok_or(Denied::Inactive)?;
        lab.trust.listener_joined(id)?;
        if lab.trust.storage_fault {
            self.storage_blocked();
        }
        Ok(())
    }

    fn recover(&mut self, decision: recovery::Decision) -> Outcome<Option<&'static str>> {
        recovery::recover(&self.dir, ORIGIN, decision)?;
        self.lab = Some(Lab::open(&self.dir)?);
        self.blocked = None;
        Ok(Some("Récupération enregistrée. L’accès reste fermé."))
    }
}

#[cfg(test)]
pub(super) mod tests;
