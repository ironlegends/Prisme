//! Shared owner projection for management, local transport and offline tests.
use super::*;
use crate::mobile_trust::owner::{OwnerAction, OwnerPhase, OwnerView};
use uuid::Uuid;

const ARM: u32 = 4960;
const INVITE_READ: u32 = 4961;
const INVITE_LIGHT: u32 = 4962;
pub(super) const CODE: u32 = 4963;
const COMPARE: u32 = 4964;
const APPROVE: u32 = 4965;
const STOP: u32 = 4966;
const REVOKE: u32 = 4967;
const CONFIRM_REVOKE: u32 = 4968;
const RECOVER: u32 = 4969;
const RESET: u32 = 4970;
const CONFIRM_RESET: u32 = 4971;
const CANCEL: u32 = 4972;
const CANCEL_INVITE: u32 = 4973;
#[cfg(feature = "mobile-trust-thermal-owner")]
const APPROVE_THERMALS: u32 = 4986;
const PHONE_FIRST: u32 = 4976;
const PHONE_ROWS: u32 = 8;
#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(
        test,
        feature = "mobile-trust-router",
        feature = "mobile-trust-panel-lab"
    )
))]
const APPROVE_RGB: u32 = 4974;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirmation {
    Device(Uuid),
    Reset,
}
#[derive(Default)]
pub(super) struct Selection {
    phone: Option<Uuid>,
    confirm: Option<Confirmation>,
}
pub(super) struct Frame {
    controls: Vec<u32>,
    phase: OwnerPhase,
    #[cfg(feature = "mobile-trust-router")]
    invitation: Option<Uuid>,
    rows: Vec<Uuid>,
    selected: Option<Uuid>,
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(
            test,
            feature = "mobile-trust-router",
            feature = "mobile-trust-panel-lab"
        )
    ))]
    rgb: Vec<&'static str>,
}

impl Frame {
    fn devices(
        &mut self,
        s: &mut Sheet,
        view: &OwnerView,
        selection: &Selection,
        studio: bool,
        reconnect: bool,
    ) {
        let [x, y, w, _] = s.work;
        s.title([x, y + 142, w - 298, 38], "Téléphones approuvés");
        if view.devices.is_empty() {
            s.hint([x, y + 184, w, 38], "Aucun téléphone approuvé");
        }
        let row_width = if reconnect { w - 204 } else { w };
        for (i, device) in view.devices.iter().take(PHONE_ROWS as usize).enumerate() {
            self.rows.push(device.id);
            let selected = selection.phone == Some(device.id);
            s.tab(
                PHONE_FIRST + i as u32,
                [x, y + 187 + i as i32 * 33, row_width, 31],
                format!(
                    "{} · …{:06X} · {}",
                    device.name,
                    suffix(device.id),
                    scope(device.lighting, studio)
                ),
                selected,
            );
            if selected {
                self.selected = Some(device.id);
            }
        }
        let Some(id) = self.selected else { return };
        let at = |dx, width| [x + dx, y + 143, width, 38];
        if selection.confirm == Some(Confirmation::Device(id)) {
            s.danger(
                CONFIRM_REVOKE,
                at(w - 350, 250),
                format!("Confirmer la révocation · …{:06X}", suffix(id)),
            );
            s.btn(CANCEL, at(w - 90, 90), "Annuler");
        } else {
            s.btn(REVOKE, at(w - 180, 180), "Révoquer ce téléphone");
            #[cfg(feature = "mobile-trust-thermal-owner")]
            if studio && self.phase == OwnerPhase::Ready {
                s.btn(
                    APPROVE_THERMALS,
                    at(220, 224),
                    "Autoriser la lecture des capteurs",
                );
            }
        }
    }

    #[cfg(feature = "mobile-trust-router")]
    pub(super) fn current(&self, view: &OwnerView, invitation: Option<Uuid>) -> bool {
        self.phase == view.phase && self.invitation == invitation
    }

    pub(super) fn contains(&self, id: u32) -> bool {
        self.controls.contains(&id)
    }
}

#[cfg(feature = "mobile-trust-router")]
pub(super) fn stop_from(id: u32, frame: &Frame) -> bool {
    id == STOP && frame.contains(id)
}
#[cfg(feature = "mobile-trust-experimental")]
pub(super) fn management_control(id: u32) -> bool {
    #[cfg(feature = "mobile-trust-thermal-owner")]
    if id == APPROVE_THERMALS {
        return true;
    }
    #[cfg(feature = "mobile-trust-rgb-owner")]
    if (APPROVE_RGB..PHONE_FIRST).contains(&id) {
        return true;
    }
    (cfg!(feature = "mobile-trust-router")
        && matches!(
            id,
            ARM | STOP | INVITE_READ | INVITE_LIGHT | COMPARE | CANCEL_INVITE | APPROVE
        ))
        || matches!(
            id,
            REVOKE | CONFIRM_REVOKE | RECOVER | RESET | CONFIRM_RESET | CANCEL
        )
        || (PHONE_FIRST..PHONE_FIRST + PHONE_ROWS).contains(&id)
}

fn managing(phase: &OwnerPhase) -> bool {
    matches!(
        phase,
        OwnerPhase::Off | OwnerPhase::Ready | OwnerPhase::Managed
    )
}
fn has_invitation(phase: &OwnerPhase) -> bool {
    matches!(
        phase,
        OwnerPhase::Compare
            | OwnerPhase::AwaitCandidate
            | OwnerPhase::Approve { .. }
            | OwnerPhase::InviteExpired
    )
}
fn can_stop(phase: &OwnerPhase) -> bool {
    #[cfg(feature = "mobile-trust-router")]
    if matches!(phase, OwnerPhase::Connecting) {
        return true;
    }
    has_invitation(phase) || matches!(phase, OwnerPhase::Ready | OwnerPhase::StopUnknown)
}
fn scope(lighting: bool, studio: bool) -> &'static str {
    match (lighting, studio) {
        (true, true) => "Studio · lecture et éclairage sans sorties",
        (false, true) => "Studio · lecture seule",
        (true, false) => "Lecture et éclairage",
        (false, false) => "Lecture seule",
    }
}
fn suffix(id: Uuid) -> u32 {
    id.as_u128() as u32 & 0xffffff
}

#[cfg(any(
    not(feature = "mobile-trust-router"),
    all(test, feature = "mobile-trust-panel-lab")
))]
pub(super) fn compose_into(
    s: &mut Sheet,
    view: &OwnerView,
    selection: &Selection,
    back: Option<u32>,
) -> Frame {
    compose(s, view, selection, back, None)
}

#[derive(Clone, Copy)]
pub(super) struct Link<'a> {
    pub port: u16,
    pub private_origin: Option<&'a str>,
}

impl Link<'_> {
    pub(super) fn reconnect(&self, view: &OwnerView) -> bool {
        self.private_origin.is_some() && view.phase == OwnerPhase::Ready && !view.devices.is_empty()
    }
}

#[cfg(feature = "mobile-trust-router")]
pub(super) fn compose_live(
    s: &mut Sheet,
    view: &OwnerView,
    selection: &Selection,
    back: u32,
    link: Option<Link<'_>>,
    invitation: Option<Uuid>,
    studio: bool,
) -> Frame {
    compose(
        s,
        view,
        selection,
        Some(back),
        Some(Live {
            link,
            invitation,
            studio,
        }),
    )
}

struct Live<'a> {
    link: Option<Link<'a>>,
    #[cfg(feature = "mobile-trust-router")]
    invitation: Option<Uuid>,
    studio: bool,
}

fn compose(
    s: &mut Sheet,
    view: &OwnerView,
    selection: &Selection,
    back: Option<u32>,
    live: Option<Live<'_>>,
) -> Frame {
    let first = s.controls.len();
    let studio = live.as_ref().is_some_and(|panel| panel.studio);
    let link = live.as_ref().and_then(|panel| panel.link);
    let phase = if back.is_some()
        && live.is_none()
        && !matches!(
            view.phase,
            OwnerPhase::Managed | OwnerPhase::Recovery { .. } | OwnerPhase::Unavailable
        ) {
        OwnerPhase::Unavailable
    } else {
        view.phase
    };
    let mut frame = Frame {
        controls: Vec::new(),
        phase,
        #[cfg(feature = "mobile-trust-router")]
        invitation: live.as_ref().and_then(|panel| panel.invitation),
        rows: Vec::new(),
        selected: None,
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(
                test,
                feature = "mobile-trust-router",
                feature = "mobile-trust-panel-lab"
            )
        ))]
        rgb: Vec::new(),
    };
    let [x, y, w, h] = s.work;
    let at = |dx, dy, width| [x + dx, y + dy, width, 38];
    let area = |dy, width| at(0, dy, width);
    let right = |dy, width| at(w - width, dy, width);
    let title = if studio {
        "Studio mobile · Sans sorties"
    } else if back.is_some() {
        "Téléphones approuvés"
    } else {
        "Trusted phones · Offline lab"
    };
    s.title(area(0, w - 130), title);
    if let Some(back) = back {
        s.btn(back, right(0, 117), "Retour");
    }
    if can_stop(&phase) {
        let unknown = matches!(phase, OwnerPhase::StopUnknown);
        // « Réessayer l’arrêt » ne tient pas en 117 px dans la plupart des langues.
        let stop = if unknown { 200 } else { 117 };
        let width = stop + if back.is_some() { 128 } else { 0 };
        s.btn(
            STOP,
            at(w - width, 0, stop),
            if unknown {
                "Réessayer l’arrêt"
            } else {
                "Arrêter"
            },
        );
    }
    if has_invitation(&phase) {
        s.btn(CANCEL_INVITE, right(92, 190), "Annuler l’invitation");
    }
    let state = match &phase {
        OwnerPhase::Managed => "Gestion locale · accès réseau désarmé",
        #[cfg(feature = "mobile-trust-router")]
        OwnerPhase::Connecting => "Vérification de la liaison privée…",
        #[cfg(feature = "mobile-trust-router")]
        OwnerPhase::Stopping => "Arrêt en cours…",
        OwnerPhase::Off => {
            s.btn(
                ARM,
                area(92, 190),
                if studio {
                    "Armer le Studio"
                } else if live.is_some() {
                    "Activer localement"
                } else {
                    "Arm locally"
                },
            );
            if live.is_some() {
                "Accès réseau désarmé"
            } else {
                "Disarmed"
            }
        }
        OwnerPhase::Ready => {
            if live.is_some() {
                if let Some(link) = link {
                    s.btn(INVITE_READ, area(92, 215), "Inviter · lecture seule");
                    s.btn(
                        INVITE_LIGHT,
                        at(225, 92, 215),
                        if studio {
                            "Inviter · Studio RGB"
                        } else if cfg!(feature = "mobile-trust-rgb-owner")
                            && link.private_origin.is_some()
                        {
                            "Inviter · éclairage"
                        } else {
                            "Inviter · aperçu RGB"
                        },
                    );
                    let address = at(452, 92, w - 452);
                    if let Some(origin) = link.private_origin {
                        s.verbatim(address, origin, 13, 400, SOFT);
                    } else {
                        s.hint(address, format!("127.0.0.1:{}", link.port));
                    }
                }
                "Accès armé localement"
            } else {
                s.btn(INVITE_READ, area(92, 185), "Invite for reading");
                s.btn(INVITE_LIGHT, at(195, 92, 185), "Invite for lighting");
                "Locally armed"
            }
        }
        OwnerPhase::Compare => {
            s.hint(
                area(88, w - 205),
                "Saisis les six chiffres affichés sur le téléphone.",
            );
            s.field(CODE, area(134, 160), "Code de comparaison");
            s.btn(COMPARE, at(170, 134, 180), "Comparer");
            "Invitation active"
        }
        OwnerPhase::AwaitCandidate => "En attente de la fin de l’enregistrement sur le téléphone",
        OwnerPhase::InviteExpired => {
            "Invitation expirée ou en échec ; annule-la et crée une nouvelle invitation."
        }
        OwnerPhase::Approve { lighting, .. } => {
            s.hint(area(93, w - 205), scope(*lighting, studio));
            s.primary(APPROVE, area(138, 235), "Approuver ce téléphone");
            "Comparaison terminée · Approbation requise"
        }
        OwnerPhase::Recovery { pending, reset } => {
            if pending.is_some() {
                s.btn(RECOVER, area(92, 270), "Terminer la révocation enregistrée");
            }
            if *reset {
                if selection.confirm == Some(Confirmation::Reset) {
                    s.danger(
                        CONFIRM_RESET,
                        area(146, 300),
                        "Confirmer le retrait de tous les téléphones",
                    );
                    s.btn(CANCEL, at(312, 146, 100), "Annuler");
                } else {
                    s.btn(RESET, area(146, 230), "Retirer tous les téléphones");
                }
            }
            "Récupération locale requise · Non armé"
        }
        OwnerPhase::Unavailable => "Stockage de confiance local indisponible · Non armé",
        OwnerPhase::StopUnknown => "Arrêt non confirmé · Armement bloqué",
    };
    s.hint(area(43, w), state);
    if managing(&phase) {
        frame.devices(
            s,
            view,
            selection,
            studio,
            link.is_some_and(|link| link.reconnect(view)),
        );
    }
    if let Some(notice) = view.notice {
        s.hint([x, y + h - 44, w, 40], notice);
    }
    frame.controls.extend(
        s.controls[first..]
            .iter()
            .filter(|w| w.enabled)
            .map(|w| w.id),
    );
    frame
}

#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(
        test,
        feature = "mobile-trust-router",
        feature = "mobile-trust-panel-lab"
    )
))]
pub(super) fn add_targeted_rgb(
    s: &mut Sheet,
    frame: &mut Frame,
    view: &OwnerView,
    zones: &[&'static str],
) {
    if frame.selected.is_some()
        && !frame.contains(CONFIRM_REVOKE)
        && matches!(view.phase, OwnerPhase::Ready)
    {
        let [x, y, w, _] = s.work;
        s.hint([x + w - 258, y + 43, 258, 38], "RGB ciblé · Accord local");
        for (i, zone) in zones
            .iter()
            .take((PHONE_FIRST - APPROVE_RGB) as usize)
            .enumerate()
        {
            let id = APPROVE_RGB + i as u32;
            s.btn(
                id,
                [x + 220 + i as i32 * 178, y + 143, 170, 38],
                format!("Autoriser · {zone}"),
            );
            frame.controls.push(id);
            frame.rgb.push(zone);
        }
    }
}

pub(super) fn checked_action(
    id: u32,
    rendered: &Frame,
    view: &OwnerView,
    selection: &mut Selection,
    code: &str,
) -> Option<OwnerAction> {
    // A delayed click must still address the same candidate and scope.
    if id != STOP && rendered.phase != view.phase || !rendered.contains(id) {
        return None;
    }
    let eligible = |phone| managing(&view.phase) && view.devices.iter().any(|d| d.id == phone);
    let selected = rendered
        .selected
        .filter(|&phone| selection.phone == Some(phone) && eligible(phone));
    let action = match id {
        ARM => OwnerAction::Arm,
        INVITE_READ | INVITE_LIGHT => OwnerAction::Invite {
            lighting: id == INVITE_LIGHT,
        },
        COMPARE if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) => {
            OwnerAction::Compare { code: code.into() }
        }
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(
                test,
                feature = "mobile-trust-router",
                feature = "mobile-trust-panel-lab"
            )
        ))]
        id if (APPROVE_RGB..PHONE_FIRST).contains(&id)
            && matches!(view.phase, OwnerPhase::Ready) =>
        {
            OwnerAction::ApproveRgb {
                phone: selected?,
                zone: rendered.rgb.get((id - APPROVE_RGB) as usize)?,
            }
        }
        #[cfg(feature = "mobile-trust-thermal-owner")]
        APPROVE_THERMALS if view.phase == OwnerPhase::Ready => {
            OwnerAction::ApproveThermals(selected?)
        }
        APPROVE => match rendered.phase {
            OwnerPhase::Approve { id, .. } => OwnerAction::Approve(id),
            _ => return None,
        },
        RECOVER => match rendered.phase {
            OwnerPhase::Recovery {
                pending: Some(id), ..
            } => OwnerAction::Recover(id),
            _ => return None,
        },
        STOP if can_stop(&view.phase) => OwnerAction::Stop,
        CANCEL_INVITE => OwnerAction::CancelInvite,
        RESET => {
            selection.confirm = Some(Confirmation::Reset);
            return None;
        }
        CONFIRM_RESET if selection.confirm == Some(Confirmation::Reset) => OwnerAction::ResetAll,
        REVOKE => {
            selection.confirm = Some(Confirmation::Device(selected?));
            return None;
        }
        CONFIRM_REVOKE => {
            let phone = selected?;
            if selection.confirm != Some(Confirmation::Device(phone)) {
                return None;
            }
            OwnerAction::Revoke(phone)
        }
        CANCEL => {
            selection.confirm = None;
            return None;
        }
        _ => {
            let phone = *rendered.rows.get(id.checked_sub(PHONE_FIRST)? as usize)?;
            if eligible(phone) {
                *selection = Selection {
                    phone: Some(phone),
                    confirm: None,
                };
            }
            return None;
        }
    };
    selection.confirm = None;
    Some(action)
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-panel-lab")
))]
pub(super) fn checked_native_action(
    hwnd: HWND,
    id: u32,
    rendered: &Frame,
    view: &OwnerView,
    selection: &mut Selection,
) -> Option<OwnerAction> {
    let comparing = matches!(view.phase, OwnerPhase::Compare);
    let code = if comparing && id == COMPARE {
        actions::edit(hwnd, CODE as i32)
    } else {
        String::new()
    };
    if !comparing || matches!(id, COMPARE | CANCEL_INVITE | STOP) {
        clear_code(hwnd);
    }
    checked_action(id, rendered, view, selection, &code)
}

#[cfg(any(
    feature = "mobile-trust-router",
    all(test, feature = "mobile-trust-panel-lab")
))]
pub(super) fn clear_code(hwnd: HWND) {
    // SAFETY: the masked comparison EDIT belongs to this owner window.
    unsafe {
        SetDlgItemTextW(hwnd, CODE as i32, w!(""));
    }
}

#[cfg(all(test, feature = "mobile-trust-panel-lab"))]
pub(crate) fn owner_power(view: &OwnerView, expected: OwnerAction) -> Option<OwnerAction> {
    let id = match expected {
        OwnerAction::Arm => ARM,
        OwnerAction::Stop => STOP,
        _ => return None,
    };
    let mut selection = Selection::default();
    let frame = compose_into(&mut Sheet::new([MIN_W, MIN_H], 16), view, &selection, None);
    checked_action(id, &frame, view, &mut selection, "")
}

#[cfg(all(test, feature = "mobile-trust-panel-lab"))]
mod tests;
#[cfg(all(
    test,
    feature = "mobile-trust-router",
    feature = "mobile-trust-panel-lab"
))]
pub(crate) use tests::owner_rgb_click;
#[cfg(all(
    test,
    feature = "mobile-trust-rgb-owner",
    feature = "mobile-trust-panel-lab"
))]
pub(crate) use tests::owner_rgb_panel_click;

#[cfg(all(test, feature = "mobile-trust-router"))]
#[test]
fn connecting_private_access_cannot_invite_or_approve_until_verified() {
    let mut s = Sheet::new([MIN_W, MIN_H], 16);
    let view = OwnerView {
        phase: OwnerPhase::Connecting,
        devices: vec![],
        notice: None,
    };
    let frame = compose(
        &mut s,
        &view,
        &Selection::default(),
        Some(4985),
        Some(Live {
            link: Some(Link {
                port: 55123,
                private_origin: None,
            }),
            invitation: None,
            studio: false,
        }),
    );
    assert!(frame.contains(STOP) && frame.contains(4985));
    assert_eq!(frame.controls.len(), 2);
    assert!(!frame.contains(INVITE_READ) && !frame.contains(INVITE_LIGHT));
}
