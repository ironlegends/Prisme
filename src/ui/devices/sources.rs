//! Per-zone screen assignment. Only a local picker can grant a secondary capture.
use super::*;
use crate::studio::sampling::{Quality, Route};

const QUALITIES: [(Quality, &str); 3] = [
    (Quality::Standard, "160 × 100"),
    (Quality::Fine, "320 × 200"),
    (Quality::Adaptive, "Automatique"),
];
const DELAY_MAX: i32 = 500;
const VIBRANCE: i32 = 100;

fn route(d: &Desk) -> Route {
    d.look
        .sampling
        .routes
        .get(d.key())
        .copied()
        .unwrap_or_default()
}
fn edit_route(d: &mut Desk, edit: impl FnOnce(&mut Route)) -> Result<(), String> {
    let mut value = route(d);
    edit(&mut value);
    let mut plan = d.look.sampling.clone();
    if value == Route::default() {
        plan.routes.remove(d.key());
    } else {
        plan.routes.insert(d.key().into(), value);
    }
    reject_if(!plan.valid(), "Trois écrans fixes maximum")?;
    d.look.sampling = plan;
    Ok(())
}
fn permissions(d: &Desk, epoch: u64) -> u16 {
    d.studio
        .capture_permission
        .filter(|(e, _)| *e == epoch)
        .map_or(0, |(_, mask)| mask)
}
fn pin(d: &mut Desk, display: u32, epoch: u64) -> Result<(), String> {
    if epoch != crate::desktop::output_epoch() || display >= 16 {
        return Err("La disposition des écrans a changé. Choisis à nouveau l’écran.".into());
    }
    edit_route(d, |r| r.display = Some(display))?;
    let prev = permissions(d, epoch);
    d.studio.capture_permission = Some((epoch, prev | (1 << display)));
    Ok(())
}
fn primary(d: &Desk, v: &View) -> u32 {
    d.look
        .display
        .or_else(|| v.original.as_ref().map(|p| p.display))
        .unwrap_or(v.display)
}
fn capture_format(v: &View, selected: u32) -> Option<String> {
    let bit = 1u16.checked_shl(selected)?;
    if v.waiting_screens & bit != 0
        || (v.extra_screens & bit == 0 && (selected != v.display || v.screen[0] == 0))
    {
        return None;
    }
    let size = QUALITIES[usize::from(v.fine)].1;
    let signal = state_label(v.float_screens & bit != 0, "HDR · FP16", "SDR");
    Some(format!("{size}   ·   {signal}"))
}
pub(super) fn panel(s: &mut Sheet, d: &Desk, v: &View, [x, y, w, h]: Area) {
    let r = route(d);
    let plan = &d.look.sampling;
    let main = primary(d, v);
    let selected = r.display.unwrap_or(main);
    let bit = 1u16.checked_shl(selected).unwrap_or(0);
    let permissions = permissions(d, crate::desktop::output_epoch());
    let confirm = r.display.is_some() && selected != main && permissions & bit == 0;
    let status = if confirm {
        "Confirmer l’écran"
    } else if v.paused {
        "En pause"
    } else if d.look.scene != Scene::Screen || v.scene != Scene::Screen {
        "Désactivé"
    } else if v.waiting_screens & bit != 0 {
        "En attente de l’image"
    } else if v.extra_screens & bit != 0 || selected == v.display && v.screen[0] > 0 {
        "En direct"
    } else {
        "En attente"
    };
    s.title([x, y, w - 100, 32], "Sources");
    s.link(5221, [x + w - 98, y, 98, 32], "Retour", "\u{E72B}");
    let gap = ((h - 469) / 8).clamp(0, 16);
    let row = |at| [x, at, w, 34];
    let at = y + 41 + gap;
    s.combo(440, row(at), "Appareil et zone", d.selection());
    let at = at + 42 + gap;
    s.hint([x, at, w - 145, 24], "Écran par zone");
    let ink = if confirm { INK } else { SOFT };
    s.right([x + w - 142, at, 142, 24], status, 13, ink);
    let screen = format!("Écran {}", selected + 1);
    s.combo(5222, [x, at + 27, w, 35], "Choisir l’écran source", screen)
        .explain("Écran par zone");
    s.toggle(5223, row(at + 66), "Suivre la source", r.display.is_none());
    let at = at + 104 + gap;
    let delay = Value::new(r.delay_ms.into(), 0, DELAY_MAX, " ms");
    s.slider(5224, row(at), "Délai", delay);
    let at = at + 48 + gap;
    s.title([x, at, w, 29], "Éclairage");
    let quality = QUALITIES
        .iter()
        .find(|q| q.0 == plan.quality)
        .unwrap_or(&QUALITIES[0]);
    s.hint([x, at + 35, w - 154, 34], "Fidélité");
    s.combo(5225, [x + w - 150, at + 35, 150, 34], "Fidélité", quality.1);
    let at = at + 75 + gap;
    s.toggle(5226, row(at), "HDR", plan.hdr);
    let at = at + 40 + gap;
    let boost = Value::new(d.look.grade.boost.into(), -VIBRANCE, VIBRANCE, " %");
    s.slider(5227, row(at), "Vibrance", boost);
    if d.look.scene == Scene::Screen {
        let text = capture_format(v, selected)
            .filter(|_| status == "En direct")
            .unwrap_or_else(|| Scene::Screen.name().to_owned());
        s.meta([x, at + 40, w, 24], text);
    } else {
        s.link(5229, row(at + 41), "Activer l’ambiance écran", "\u{E7F4}");
    }
    s.btn(5228, [x, y + h - 35, w, 35], "Oublier les autorisations")
        .when(permissions != 0, "Réglages d’origine");
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    match id {
        5220 => {
            actions::navigate(d, 2);
            d.studio.plans = None;
            d.studio.deselected = false;
            d.studio.sources = true;
            if std::mem::take(&mut d.studio.tones) {
                command(Command::Reference(None));
            }
            return Ok(());
        }
        5221 => {
            d.studio.sources = false;
            return Ok(());
        }
        5223 if route(d).display.is_some() => edit_route(d, |r| r.display = None)?,
        5222 | 5223 => {
            let epoch = crate::desktop::output_epoch();
            let current = route(d).display.unwrap_or_else(|| primary(d, v));
            let Some(i) = fields::choose_screen(hwnd, id, Some(current as usize))? else {
                return Ok(());
            };
            pin(d, i as u32, epoch)?;
        }
        5225 => {
            let current = d.look.sampling.quality;
            let Some(q) = native::choose_pair(hwnd, id, &QUALITIES, current) else {
                return Ok(());
            };
            d.look.sampling.quality = q;
        }
        5226 => d.look.sampling.hdr = !d.look.sampling.hdr,
        5228 => d.studio.capture_permission = None,
        5229 if d.look.scene != Scene::Screen => {
            let mut look = d.look.clone();
            look.scene = Scene::Screen;
            actions::choose(hwnd, d, v, look, true)?;
            return Ok(());
        }
        _ => return Err("Réglages invalides".into()),
    }
    actions::apply(d);
    Ok(())
}
pub(super) fn change(d: &mut Desk, id: u32, n: i32) -> Result<(), String> {
    match id {
        5224 if (0..=DELAY_MAX).contains(&n) => edit_route(d, |r| r.delay_ms = n as u16)?,
        5227 if (-VIBRANCE..=VIBRANCE).contains(&n) => d.look.grade.boost = n as i16,
        _ => return Err("Réglages invalides".into()),
    }
    actions::apply(d);
    Ok(())
}
#[test]
fn source_panel_reports_the_selected_screen_and_never_borrows_primary_hdr_status() {
    let mut v = View::default();
    v.display = 0;
    v.screen = [1920, 1080];
    v.fine = true;
    v.float_screens = 1;
    v.extra_screens = 2;
    assert_eq!(
        capture_format(&v, 0).as_deref(),
        Some("320 × 200   ·   HDR · FP16")
    );
    assert_eq!(
        capture_format(&v, 1).as_deref(),
        Some("320 × 200   ·   SDR")
    );
    assert_eq!(capture_format(&v, 2), None);
    v.float_screens = 2;
    assert_eq!(
        capture_format(&v, 1).as_deref(),
        Some("320 × 200   ·   HDR · FP16")
    );
    assert_eq!(
        capture_format(&v, 0).as_deref(),
        Some("320 × 200   ·   SDR")
    );
}
#[test]
fn pinning_is_scoped_to_the_current_topology_and_does_not_leak_into_saved_looks() {
    let mut d = Desk::new();
    d.look = Look::default();
    let epoch = crate::desktop::output_epoch();
    assert!(pin(&mut d, 2, epoch.wrapping_add(1)).is_err());
    assert_eq!(d.studio.capture_permission, None);
    for zone in 0..3 {
        d.zone = zone;
        pin(&mut d, zone as u32 + 1, epoch).unwrap();
    }
    d.zone = 3;
    assert!(pin(&mut d, 4, epoch).is_err());
    assert_eq!(d.studio.capture_permission, Some((epoch, 14)));
    assert!(d.look.sampling.permission.is_none());
    let saved = serde_json::to_string(&d.look).unwrap();
    assert!(!saved.contains("permission"));
    assert!(serde_json::from_str::<Look>(&saved).unwrap().valid());
    click(std::ptr::null_mut(), &mut d, &View::default(), 5228).unwrap();
    assert!(d.studio.capture_permission.is_none());
}
