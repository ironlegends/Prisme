//! PC owner controls; never dispatched by HTTP.
use super::*;
use crate::mobile_studio::{self, Pilot};
use qrcode::{Color, QrCode};
use std::time::{Duration, Instant};

pub(super) const COMPARE_CODE: u32 = 4947;

enum Step {
    Ready,
    Invite(String, Instant, Option<QrCode>),
    Compare,
    Approved,
    Revoked,
}
struct Panel {
    origin: String,
    remote: bool,
    qr: Option<QrCode>,
    shown: bool,
    pilot: Option<Pilot>,
    step: Step,
}
impl Panel {
    fn revoke(&mut self) {
        if let Some(pilot) = &self.pilot {
            pilot.revoke();
        }
        self.step = Step::Revoked;
    }
    fn stop(&mut self) {
        self.pilot.take();
        self.step = Step::Ready;
    }
    fn leave(&mut self) {
        self.shown = false;
        if matches!(self.step, Step::Invite(..)) {
            self.step = Step::Compare;
        }
    }
}
thread_local! { static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) }; }
fn with(f: impl FnOnce(&mut Panel)) {
    PANEL.with_borrow_mut(|panel| panel.as_mut().map(f));
}

pub fn configure(args: &[String]) -> bool {
    let [flag, origin] = args else { return false };
    let remote = cfg!(feature = "mobile-studio-remote") && flag == "--mobile-remote";
    let preview = cfg!(feature = "mobile-studio-pilot") && flag == "--mobile-preview";
    if !(remote || preview) || !mobile_studio::private_origin(origin) {
        return false;
    }
    PANEL.set(Some(Panel {
        origin: origin.clone(),
        remote,
        qr: navigation_qr(origin),
        shown: false,
        pilot: None,
        step: Step::Ready,
    }));
    true
}
pub fn entry() -> bool {
    PANEL.with_borrow(Option::is_some)
}
#[cfg(feature = "mobile-studio-remote")]
pub fn remote_requested() -> bool {
    PANEL.with_borrow(|panel| panel.as_ref().is_some_and(|p| p.remote))
}
pub fn stop() {
    with(Panel::stop);
}
pub fn close_expired() {
    with(|p| {
        if let Some(pilot) = &p.pilot
            && pilot.owner_should_close(p.remote)
        {
            p.stop();
        } else if matches!(p.step, Step::Invite(_, deadline, _) if Instant::now() >= deadline) {
            p.revoke();
        }
    });
}
pub fn leave() {
    with(Panel::leave);
}
pub(super) fn navigation_qr(origin: &str) -> Option<QrCode> {
    mobile_studio::private_origin(origin)
        .then(|| QrCode::new(origin.as_bytes()).ok())
        .flatten()
}

#[test]
fn navigation_qr_contains_only_the_private_origin() {
    let origin = "https://mobile.fixture.ts.net:10443";
    let invite = "A".repeat(64);
    let plain = navigation_qr(origin).unwrap();
    assert_eq!(
        plain.to_colors(),
        QrCode::new(origin.as_bytes()).unwrap().to_colors()
    );
    assert_ne!(
        plain.to_colors(),
        invitation_qr(origin, &invite).unwrap().to_colors()
    );
    assert!(navigation_qr(&format!("{origin}/#invite={invite}")).is_none());
}

pub(super) fn invitation_qr(origin: &str, token: &str) -> Option<QrCode> {
    QrCode::new(format!(
        "PRISME1 {} {}",
        origin.to_ascii_uppercase(),
        token.to_ascii_uppercase()
    ))
    .ok()
}

pub(super) fn paint_qr(s: &mut Sheet, qr: &QrCode, x: i32, y: i32, side: i32) {
    let width = qr.width();
    let cell = (side / (width as i32 + 8)).max(3);
    let size = (width as i32 + 8) * cell;
    s.fill([x, y, size, size], 0xffffff);
    for row in 0..width {
        let mut start = None;
        for col in 0..=width {
            if col < width && qr[(col, row)] == Color::Dark {
                start.get_or_insert(col);
            } else if let Some(first) = start.take() {
                let (left, top) = (x + (first as i32 + 4) * cell, y + (row as i32 + 4) * cell);
                s.fill([left, top, (col - first) as i32 * cell, cell], 0);
            }
        }
    }
}
pub fn compose(s: &mut Sheet) -> bool {
    PANEL.with_borrow(|panel| {
        let Some(p) = panel.as_ref().filter(|p| p.shown) else {
            return false;
        };
        let [x, y, w, h] = s.work;
        s.title([x, y, w - 162, 42], if p.remote { "Prisme sur téléphone" } else { "Aperçu mobile" });
        s.btn(4946, [x + w - 156, y, 156, 40], "Retour");
        s.hint(
            [x, y + 51, w, 36],
            state_label(p.remote, "Réseau privé · lecture seule, ou éclairage et mesures du PC.", "Lecture seule · éclairage de l’aperçu et liste des effets publics · aucune commande matérielle."),
        );
        let Some(pilot) = p.pilot.as_ref() else {
            s.btn(4941, [x, y + 109, 230, 42], "Démarrer le pilote privé");
            s.hint(
                [x, y + 169, w, 48],
                "Arrêt après quatre minutes, à la fermeture ou au verrouillage.",
            );
            return true;
        };
        let (port, n) = (pilot.port(), pilot.sessions());
        let status = format!("Port local temporaire : {port} · Autorisations actives : {n} / 1");
        s.text([x, y + 98, w, 34], status, 16, 600, INK);
        s.btn(4945, [x + w - 156, y + h - 56, 156, 42], "Fermer le pilote");
        match &p.step {
            Step::Ready => {
                s.verbatim([x, y + 145, w, 34], &p.origin, 16, 400, INK);
                s.hint(
                    [x, y + 178, w, 40],
                    "Ouvre la page sur le réseau privé avant de créer l’invitation.",
                );
                s.btn(4942, [x, y + 234, 240, 42], "Créer l’invitation");
                if let Some(qr) = &p.qr {
                    paint_qr(s, qr, x, y + 289, 212);
                }
            }
            Step::Invite(key, _, qr) => {
                s.hint(
                    [x, y + 148, w, 33],
                    "Saisis ces huit groupes sur le téléphone. Ne partage pas le code.",
                );
                s.quiet(4948, [x, y + 190, w, 38], key).when(false, "Invitation privée");
                let left = if let Some(qr) = qr {
                    paint_qr(s, qr, x, y + 238, 280);
                    s.text([x + 296, y + 238, w - 296, 34], "Safari · Scan invitation QR", 16, 600, INK);
                    x + 296
                } else {
                    x
                };
                s.btn(4942, [left, y + 276, 240, 42], "Masquer l’invitation");
            }
            Step::Compare => {
                s.hint(
                    [x, y + 150, w, 33],
                    "Entre ici les six chiffres affichés sur le téléphone.",
                );
                s.field(COMPARE_CODE, [x, y + 199, 198, 42], "Code de comparaison");
                s.btn(4943, [x + 218, y + 199, 200, 42], "Approuver la lecture");
                if p.remote {
                    s.btn(4949, [x + 218, y + 259, 302, 42], "Autoriser l’éclairage et les mesures");
                }
                s.btn(4944, [x, y + 259, 198, 42], "Annuler");
            }
            Step::Approved => {
                s.hint(
                    [x, y + 150, w, 58],
                    "Sur le téléphone, vérifie l’approbation. La lecture expire après 90 secondes.",
                );
                s.btn(4944, [x, y + 226, 198, 42], "Révoquer l’accès");
            }
            Step::Revoked => s.hint(
                [x, y + 150, w, 60],
                "Accès annulé. Vérifie le refus sur le téléphone. Fermeture dans 20 secondes maximum.",
            ),
        }
        true
    })
}
pub fn click(
    hwnd: HWND,
    id: u32,
    #[cfg(feature = "mobile-studio-remote")] d: &Desk,
) -> Result<(), String> {
    PANEL.with_borrow_mut(|panel| {
        let p = panel.as_mut().ok_or("Pilote mobile non configuré.")?;
        match id {
            4940 => p.shown = true,
            4945 => p.stop(),
            4946 => p.leave(),
            4941 if p.shown && p.pilot.is_none() => {
                reject_if(
                    !SESSION_NOTICES.get(),
                    "Bureau ou suivi du verrouillage indisponible.",
                )?;
                let view = CONTROL
                    .with_borrow(|c| c.as_ref().map(UiControl::mobile_view))
                    .ok_or("Aperçu indisponible.")?;
                let start = |view| Pilot::start(&p.origin, view);
                #[cfg(feature = "mobile-studio-remote")]
                let start = |view| {
                    if p.remote {
                        let control = CONTROL
                            .with_borrow(|c| c.as_ref().map(UiControl::mobile_lighting))
                            .ok_or(std::io::ErrorKind::NotConnected)?;
                        Pilot::start_remote(&p.origin, view, control, d.sensors.mobile_feed())
                    } else {
                        start(view)
                    }
                };
                p.pilot = Some(start(view).map_err(|error| {
                    if error.kind() == std::io::ErrorKind::PermissionDenied {
                        "Bureau indisponible. Prisme doit rester ouvert et Windows déverrouillé."
                    } else {
                        "Ouverture du port local impossible."
                    }
                })?);
                p.step = Step::Ready;
            }
            4942 if matches!(p.step, Step::Ready) => {
                let ticket = p
                    .pilot
                    .as_ref()
                    .and_then(Pilot::issue)
                    .ok_or("Invitation indisponible.")?;
                let key = ticket.as_bytes().chunks(8).map(String::from_utf8_lossy);
                let key = key.collect::<Vec<_>>().join(" ");
                // QR alphanumeric mode saves modules without changing the original token.
                let qr = invitation_qr(&p.origin, &ticket);
                p.step = Step::Invite(key, Instant::now() + Duration::from_secs(120), qr);
            }
            4942 if matches!(p.step, Step::Invite(..)) => p.step = Step::Compare,
            4943 | 4949
                if p.shown && matches!(p.step, Step::Compare) && (id == 4943 || p.remote) =>
            {
                let code = actions::edit(hwnd, COMPARE_CODE as i32);
                // SAFETY: owner input from this studio window; clear it after either result.
                unsafe {
                    SetDlgItemTextW(hwnd, COMPARE_CODE as i32, w!(""));
                }
                if code.len() != 6
                    || !code.bytes().all(|b| b.is_ascii_digit())
                    || !p
                        .pilot
                        .as_ref()
                        .is_some_and(|pilot| pilot.approve(&code, id == 4949))
                {
                    return Err(
                        "Code non reconnu. Vérifie les six chiffres sur le téléphone.".into(),
                    );
                }
                p.step = Step::Approved;
            }
            4944 => p.revoke(),
            _ => return Err("Commande mobile indisponible.".into()),
        }
        Ok(())
    })
}
