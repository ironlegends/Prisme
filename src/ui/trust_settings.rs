//! Le téléphone appairé reste accessible lorsque le panneau des réglages se ferme.
#[cfg(feature = "mobile-trust-rgb-owner")]
mod app;
#[cfg(feature = "mobile-trust-rgb-owner")]
mod lights;
#[cfg(feature = "mobile-trust-rgb-owner")]
mod profiles;
#[cfg(feature = "mobile-trust-rgb-owner")]
mod rules;
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(super) fn poll_lights(hwnd: HWND, d: &mut Desk) {
    lights::poll(hwnd, d);
}
// Une demande différée visant l’ancienne lampe ne doit jamais atteindre la suivante.
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(super) fn forget_lamp(d: &mut Desk) {
    d.preferences.trust.memory.forget_lamp();
}
/// Le téléphone affiche la page Système : garder les mesures ouvertes sur ce PC.
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(super) fn reads_system(d: &Desk) -> bool {
    d.preferences.trust.memory.reads_system()
}
use super::{
    trust_owner_lab::{self as projection, Frame, Selection},
    *,
};
use crate::mobile_trust::{
    self,
    owner::{OwnerAction, OwnerStore},
};
use std::cell::OnceCell;

pub(super) const ENTRY: u32 = 4984;
const BACK: u32 = 4985;
const UNAVAILABLE: &str = "Panneau de confiance indisponible.";

#[cfg(feature = "mobile-trust-router")]
#[derive(Default)]
struct PhoneQrs {
    navigation: OnceCell<Option<qrcode::QrCode>>,
    invite: RefCell<Option<(uuid::Uuid, qrcode::QrCode)>>,
}

struct Open {
    store: OwnerStore,
    selection: Selection,
    frame: RefCell<Option<Frame>>,
    #[cfg(feature = "mobile-trust-router")]
    qr: PhoneQrs,
}
#[derive(Default)]
pub(super) struct Panel {
    open: Option<Open>,
    visible: bool,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    memory: lights::Memory,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    retry: Option<std::time::Instant>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Preview,
    Studio,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    TargetedRgb,
}
thread_local! { static ORIGIN: OnceCell<(String, Mode, bool)> = const { OnceCell::new() }; }

#[cfg(feature = "mobile-trust-rgb-owner")]
#[derive(Clone, Copy, PartialEq)]
enum Startup {
    Normal,
    Background,
    Setup,
}
#[cfg(feature = "mobile-trust-rgb-owner")]
thread_local! { static STARTUP: Cell<Option<Startup>> = const { Cell::new(None) }; }

pub(super) fn automatic() -> bool {
    #[cfg(feature = "mobile-trust-rgb-owner")]
    return STARTUP.get().is_some();
    #[cfg(not(feature = "mobile-trust-rgb-owner"))]
    false
}

#[cfg(feature = "mobile-trust-rgb-owner")]
pub(super) fn background() -> bool {
    STARTUP.get() == Some(Startup::Background)
}

#[cfg(feature = "mobile-trust-rgb-owner")]
pub(super) fn installed(args: &[String]) -> bool {
    let startup = match args {
        [] => Startup::Normal,
        [arg] if arg == "--iphone-auto" => Startup::Background,
        [arg] if arg == "--iphone-setup" => Startup::Setup,
        _ => return false,
    };
    let Some(origin) = std::env::current_exe()
        .ok()
        .and_then(|exe| std::fs::read_to_string(exe.with_file_name("iphone-origin.txt")).ok())
        .filter(|origin| mobile_trust::private_origin(origin))
    else {
        return false;
    };
    ORIGIN.with(|slot| {
        slot.get_or_init(|| (origin, Mode::TargetedRgb, true));
    });
    STARTUP.set(Some(startup));
    true
}

pub(crate) fn configure_trust(args: &[String]) -> Result<bool, &'static str> {
    let requested = match args {
        #[cfg(feature = "mobile-trust-router")]
        [option] if option == "--iphone" || option == "--iphone-studio" => {
            let mode = if option == "--iphone-studio" {
                Mode::Studio
            } else {
                #[cfg(feature = "mobile-trust-rgb-owner")]
                let target = Mode::TargetedRgb;
                #[cfg(not(feature = "mobile-trust-rgb-owner"))]
                let target = Mode::Preview;
                target
            };
            (mobile_trust::private_route::origin()?, mode, true)
        }
        [flag, origin] if mobile_trust::private_origin(origin) => {
            let mode = match flag.as_str() {
                "--mobile-trust-settings" => Mode::Preview,
                "--mobile-trust-studio" if cfg!(feature = "mobile-trust-router") => Mode::Studio,
                #[cfg(feature = "mobile-trust-rgb-owner")]
                "--mobile-trust-rgb-owner" => Mode::TargetedRgb,
                _ => return Ok(false),
            };
            (origin.clone(), mode, false)
        }
        _ => return Ok(false),
    };
    Ok(ORIGIN.with(|slot| slot.get_or_init(|| requested.clone()) == &requested))
}

#[cfg(feature = "mobile-trust-router")]
pub(super) fn private_requested() -> bool {
    ORIGIN.with(|slot| slot.get().is_some_and(|(_, _, private)| *private))
}

pub(crate) fn trust_launch_requested() -> bool {
    ORIGIN.with(|slot| slot.get().is_some())
}

pub(super) fn handles(id: u32) -> bool {
    matches!(id, ENTRY | BACK) || projection::management_control(id)
}

impl Panel {
    fn open_store(&mut self) -> Result<(), String> {
        if self.open.is_some() {
            return Ok(());
        }
        let store = ORIGIN.with(|slot| -> Result<OwnerStore, String> {
            let (origin, _mode, private) = slot.get().ok_or(UNAVAILABLE)?;
            if (*private || *_mode != Mode::Preview) && !SESSION_NOTICES.get() {
                return Err(UNAVAILABLE.into());
            }
            #[cfg(feature = "mobile-trust-router")]
            if *_mode == Mode::Studio {
                let target = CONTROL
                    .with_borrow(|ui| {
                        ui.as_ref().map(|ui| crate::runtime::mobile::TrustedStudio {
                            view: ui.mobile_view(),
                            control: ui.mobile_lighting(),
                        })
                    })
                    .ok_or(UNAVAILABLE)?;
                let dir = studio::folder(true)?.join(mobile_trust::STUDIO_VAULT_DIR);
                let _parents = crate::local_file::check(&dir, "").map_err(|_| UNAVAILABLE)?;
                if let Err(error) = std::fs::create_dir(&dir)
                    && error.kind() != std::io::ErrorKind::AlreadyExists
                {
                    return Err(UNAVAILABLE.into());
                }
                return Ok(OwnerStore::open_target(&dir, origin, Some(target)));
            }
            let dir = studio::folder(false)?;
            if !dir.is_dir() {
                return Err("Le dossier local de Prisme n’existe pas.".into());
            }
            #[cfg(feature = "mobile-trust-rgb-owner")]
            if *_mode == Mode::TargetedRgb {
                let (view, control) = CONTROL
                    .with_borrow(|ui| {
                        ui.as_ref()
                            .map(|ui| (ui.mobile_view(), ui.mobile_lighting()))
                    })
                    .ok_or(UNAVAILABLE)?;
                return Ok(OwnerStore::open_rgb(&dir, origin, view, control));
            }
            Ok(OwnerStore::open(&dir, origin))
        })?;
        #[cfg(feature = "mobile-trust-router")]
        let store = if private_requested() {
            store.with_private_route()
        } else {
            store
        };
        self.open = Some(Open {
            store,
            selection: Selection::default(),
            frame: RefCell::default(),
            #[cfg(feature = "mobile-trust-router")]
            qr: PhoneQrs::default(),
        });

        Ok(())
    }

    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(super) fn start(&mut self) -> Result<(), String> {
        self.open_store()?;
        let panel = self.open.as_ref().ok_or(UNAVAILABLE)?;
        if STARTUP.get() == Some(Startup::Setup) {
            panel
                .store
                .lights()
                .ok_or(UNAVAILABLE)?
                .enable_phone_lights()?;
        }
        self.retry = Some(std::time::Instant::now());
        self.poll();
        Ok(())
    }

    pub(super) fn leave(&mut self) {
        if !self.visible {
            return;
        }
        self.visible = false;
        #[cfg(feature = "mobile-trust-router")]
        if let Some(panel) = &mut self.open
            && (automatic() || panel.store.stopping())
        {
            panel.frame.get_mut().take();
            panel.selection = Selection::default();
            return;
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        crate::runtime::mobile::targeted_rgb::set_native_owner_view(false);
        self.open = None;
    }

    #[cfg(feature = "mobile-trust-router")]
    pub(super) fn poll(&mut self) -> bool {
        let changed = self.open.as_mut().is_some_and(|panel| {
            let changed = panel.store.poll();
            #[cfg(feature = "mobile-trust-rgb-owner")]
            if self.retry.is_some_and(|at| std::time::Instant::now() >= at)
                && panel.store.snapshot().phase == mobile_trust::owner::OwnerPhase::Off
                && (panel.store.lights().is_some() || crate::desktop::mobile_epoch().is_some())
            {
                self.retry = Some(std::time::Instant::now() + std::time::Duration::from_secs(12));
                let _ = panel.store.dispatch(OwnerAction::Arm);
                panel.frame.get_mut().take();
                return true;
            }
            if !changed {
                return false;
            }
            *panel.frame.get_mut() = None;
            true
        });
        // Garder l’alerte de fermeture non confirmée pour le retour dans les réglages.
        if changed
            && !self.visible
            && !automatic()
            && let Some(panel) = &self.open
            && panel.store.snapshot().phase == mobile_trust::owner::OwnerPhase::Off
        {
            self.open = None;
        }
        changed
    }

    pub(super) fn compose(&self, s: &mut Sheet) -> bool {
        if !self.visible {
            return false;
        }
        let Some(panel) = &self.open else {
            return false;
        };
        #[cfg(feature = "mobile-trust-router")]
        let link = panel.store.port().map(|port| projection::Link {
            port,
            private_origin: private_requested().then(|| panel.store.origin()),
        });
        #[cfg(feature = "mobile-trust-router")]
        let frame = projection::compose_live(
            s,
            panel.store.snapshot(),
            &panel.selection,
            BACK,
            link,
            panel.store.invitation_id(),
            panel.store.studio(),
        );
        #[cfg(feature = "mobile-trust-router")]
        panel.qr.paint(
            s,
            panel.store.origin(),
            panel.store.invitation().zip(panel.store.invitation_id()),
            link.is_some_and(|l| l.reconnect(panel.store.snapshot())),
        );
        #[cfg(feature = "mobile-trust-rgb-owner")]
        let frame = {
            let mut frame = frame;
            if panel.store.rgb_enabled() && panel.store.lights().is_none() {
                projection::add_targeted_rgb(
                    s,
                    &mut frame,
                    panel.store.snapshot(),
                    panel.store.rgb_choices(),
                );
            }
            frame
        };
        #[cfg(not(feature = "mobile-trust-router"))]
        let frame =
            projection::compose_into(s, panel.store.snapshot(), &panel.selection, Some(BACK));
        *panel.frame.borrow_mut() = Some(frame);
        true
    }

    pub(super) fn click(
        &mut self,
        _hwnd: HWND,
        id: u32,
        _auxiliary_active: bool,
        #[cfg(feature = "mobile-trust-thermal-owner")] sensors: Option<&state::Sensors>,
    ) -> Result<(), String> {
        if current_sheet()
            .control(id)
            .is_none_or(|control| !control.enabled)
        {
            return Err(UNAVAILABLE.into());
        }
        if id == ENTRY {
            self.open_store()?;
            self.visible = true;
            return Ok(());
        }
        let panel = self.open.as_mut().ok_or(UNAVAILABLE)?;
        let Some(frame) = panel
            .frame
            .get_mut()
            .as_ref()
            .filter(|frame| frame.contains(id))
        else {
            #[cfg(feature = "mobile-trust-router")]
            projection::clear_code(_hwnd);
            return Err(UNAVAILABLE.into());
        };
        if id == BACK {
            self.leave();
            return Ok(());
        }
        #[cfg(feature = "mobile-trust-router")]
        if projection::stop_from(id, frame) {
            #[cfg(feature = "mobile-trust-rgb-owner")]
            {
                self.retry = None;
            }
            projection::clear_code(_hwnd);
            *panel.frame.get_mut() = None;
            return panel.store.request_stop().map_err(str::to_owned);
        }
        #[cfg(feature = "mobile-trust-router")]
        if panel.store.poll() || !frame.current(panel.store.snapshot(), panel.store.invitation_id())
        {
            projection::clear_code(_hwnd);
            *panel.frame.get_mut() = None;
            return Err(UNAVAILABLE.into());
        }
        #[cfg(feature = "mobile-trust-router")]
        let action = projection::checked_native_action(
            _hwnd,
            id,
            frame,
            panel.store.snapshot(),
            &mut panel.selection,
        );
        #[cfg(not(feature = "mobile-trust-router"))]
        let action =
            projection::checked_action(id, frame, panel.store.snapshot(), &mut panel.selection, "");
        #[cfg(feature = "mobile-trust-router")]
        if action.is_some() {
            *panel.frame.get_mut() = None;
        }
        #[cfg(feature = "mobile-trust-router")]
        if matches!(action, Some(OwnerAction::Arm)) && _auxiliary_active && panel.store.studio() {
            // These Windows UI outputs can stream View pixels without a runtime output lease.
            // Starting either requires leaving Settings, which tears this generation down.
            return Err("Arrête les sorties LAN et LCD avant d’armer le Studio.".into());
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if automatic() && matches!(action, Some(OwnerAction::Arm)) {
            self.retry = Some(std::time::Instant::now());
        }
        match action {
            #[cfg(feature = "mobile-trust-router")]
            Some(
                action @ (OwnerAction::Arm
                | OwnerAction::Stop
                | OwnerAction::Invite { .. }
                | OwnerAction::Compare { .. }
                | OwnerAction::CancelInvite
                | OwnerAction::Approve(_)),
            ) => panel.store.dispatch(action).map_err(str::to_owned),
            Some(
                action @ (OwnerAction::Revoke(_) | OwnerAction::Recover(_) | OwnerAction::ResetAll),
            ) => panel.store.dispatch(action).map_err(str::to_owned),
            #[cfg(not(feature = "mobile-trust-router"))]
            Some(_) => Err(UNAVAILABLE.into()),
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(
                    test,
                    feature = "mobile-trust-router",
                    feature = "mobile-trust-panel-lab"
                )
            ))]
            Some(action @ OwnerAction::ApproveRgb { .. }) => {
                #[cfg(feature = "mobile-trust-rgb-owner")]
                if panel.store.rgb_enabled() {
                    return panel.store.dispatch(action).map_err(str::to_owned);
                }
                let _ = action;
                Err(UNAVAILABLE.into())
            }
            #[cfg(feature = "mobile-trust-thermal-owner")]
            Some(OwnerAction::ApproveThermals(phone)) => panel
                .store
                .approve_thermals(
                    phone,
                    std::sync::Arc::new(sensors.ok_or(UNAVAILABLE)?.mobile_feed()),
                )
                .map_err(str::to_owned),
            None => Ok(()),
        }
    }
}

#[cfg(all(
    test,
    feature = "mobile-trust-rgb-owner",
    feature = "mobile-trust-panel-lab"
))]
pub(super) fn click_rgb_fixture(
    store: OwnerStore,
    sheet: Sheet,
    frame: Frame,
    selection: Selection,
    hwnd: HWND,
    id: u32,
) -> (OwnerStore, Result<(), String>) {
    let previous = SHEET.replace(sheet.into());
    let mut panel = Panel {
        open: Some(Open {
            store,
            selection,
            frame: RefCell::new(Some(frame)),
            qr: PhoneQrs::default(),
        }),
        visible: true,
        ..Panel::default()
    };
    let clicked = panel.click(
        hwnd,
        id,
        false,
        #[cfg(feature = "mobile-trust-thermal-owner")]
        None,
    );
    SHEET.replace(previous);
    (panel.open.take().unwrap().store, clicked)
}

#[cfg(feature = "mobile-trust-router")]
impl PhoneQrs {
    fn paint(
        &self,
        s: &mut Sheet,
        origin: &str,
        invitation: Option<(&str, uuid::Uuid)>,
        reconnect: bool,
    ) {
        let mut invite = self.invite.borrow_mut();
        let navigation = || {
            self.navigation
                .get_or_init(|| mobile::navigation_qr(origin))
                .as_ref()
        };
        let [x, y, w, h] = s.work;
        let Some((token, id)) = invitation else {
            *invite = None;
            if reconnect && let Some(qr) = navigation() {
                mobile::paint_qr(s, qr, x + w - 188, y + 187, 188);
            }
            return;
        };
        if invite.as_ref().is_none_or(|(old, _)| *old != id) {
            *invite = mobile::invitation_qr(origin, token).map(|qr| (id, qr));
        }
        let invite_size = (h - 337).clamp(188, 280);
        let key = token
            .as_bytes()
            .chunks(8)
            .map(String::from_utf8_lossy)
            .collect::<Vec<_>>()
            .join(" ");
        s.hint([x, y + 183, 206, 27], "1. Appareil photo (Tailscale)");
        s.hint(
            [x + 214, y + 183, w - 214, 27],
            "2. Dans Safari, ajoute ce téléphone et scanne l’invitation.",
        );
        s.verbatim([x, y + 210, w, 26], origin, 14, 400, INK);
        for (offset, qr, side) in [
            (0, navigation(), 188),
            (214, invite.as_ref().map(|(_, qr)| qr), invite_size),
        ] {
            if let Some(qr) = qr {
                mobile::paint_qr(s, qr, x + offset, y + 238, side);
            }
        }
        s.hint(
            [x, y + invite_size + 242, w, 24],
            "Si le deuxième QR ne passe pas, saisis l’invitation dans Prisme.",
        );
        s.verbatim([x, y + invite_size + 266, w, 26], key, 16, 500, INK);
    }
}

#[cfg(all(test, feature = "mobile-trust-router"))]
#[test]
fn returning_phone_gets_only_the_navigation_qr_after_an_invitation() {
    let origin = "https://mobile.fixture.ts.net:10443";
    let token = "D".repeat(64);
    let cache = PhoneQrs::default();
    let screen = || Sheet::new([MIN_W, MIN_H], 16);
    let mut inviting = screen();
    cache.paint(
        &mut inviting,
        origin,
        Some((&token, uuid::Uuid::nil())),
        false,
    );
    assert!(cache.invite.borrow().is_some());
    let mut returning = screen();
    cache.paint(&mut returning, origin, None, true);
    assert!(cache.invite.borrow().is_none());
    let [x, y, width, _] = returning.work;
    let mut expected = screen();
    let plain = qrcode::QrCode::new(origin.as_bytes()).unwrap();
    mobile::paint_qr(&mut expected, &plain, x + width - 188, y + 187, 188);
    let block = |mark: &Mark| match *mark {
        Mark::Block(area, color, radius) => (area, color, radius),
        _ => panic!("unexpected data alongside navigation QR"),
    };
    assert!(
        returning
            .marks
            .iter()
            .map(block)
            .eq(expected.marks.iter().map(block))
    );
    let mut closed = screen();
    cache.paint(&mut closed, origin, None, false);
    assert!(closed.marks.is_empty());
}
