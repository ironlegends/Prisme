//! In-place calibration inspector. The layout and selected device remain visible.
use super::*;
use crate::balance::{Patch, Pattern, WhitePoint};
use std::time::Instant;

const SWATCHES: [(&str, Color); 6] = [
    ("LED 1", [205, 224, 238]),
    ("Rouge", [255, 89, 85]),
    ("Vert", [96, 226, 139]),
    ("Bleu", [72, 147, 255]),
    ("Blanc", [255; 3]),
    ("Dégradé", [139, 146, 158]),
];
const UNAVAILABLE: &str = "Active l’aperçu et sélectionne une zone allumée.";
pub(super) const ZONE: u32 = 5200;
pub(super) const LED: u32 = 5241;

fn components(point: WhitePoint) -> [Value; 4] {
    let [red, green, blue] = point.gain.map(pct);
    let gamma = Value::new(point.gamma.into(), 100, 300, "").precision(2);
    [red, green, blue, gamma]
}

pub(super) fn gains(s: &mut Sheet, [x, y, w, h]: Area, pitch: i32, id: u32, point: WhitePoint) {
    let values = components(point);
    let (dot, gain, gamma) = if id == ZONE { (1, 16, 16) } else { (0, 17, 0) };
    for (i, &(name, color)) in SWATCHES[1..4].iter().enumerate() {
        let line = y + i as i32 * pitch;
        let row = [x + gain, line, w - gain, 34];
        s.dot([x + dot, line + 12, 9, 9], rgb(color));
        s.slider(id + i as u32, row, name, values[i]);
    }
    let row = [x + gamma, y + 3 * pitch, w - gamma, h];
    s.slider(id + 3, row, "Gamma", values[3]);
}

pub(super) fn edit_selection(d: &mut Desk, edit: impl FnOnce(&mut Desk)) {
    if !d.studio.tones || d.studio.deselected {
        return edit(d);
    }
    let focus = |d: &Desk| (d.zone, selected(d), selected_set(d));
    let before = focus(d);
    edit(d);
    // La commande de mire peut encore être en file, avant publication de View::patch.
    if !d.studio.tones || d.studio.deselected || focus(d) != before {
        command(Command::Reference(None));
    }
}

fn available(d: &Desk, v: &View) -> bool {
    !v.paused
        && !v.pending
        && !d.studio.deselected
        && !d.look.paint.off(d.key())
        && v.samples
            .get(d.key())
            .is_some_and(|samples| !samples.is_empty())
}
pub(super) fn panel(s: &mut Sheet, d: &Desk, v: &View, [x, y, w, h]: Area) {
    let k = d.key();
    let p = d.look.balance.get(k).copied().unwrap_or_default();
    s.title([x, y, w - 102, 32], "Étalonnage");
    s.link(5205, [x + w - 100, y, 100, 32], "Retour", "\u{E72B}");
    s.combo(440, [x, y + 38, w, 34], "Appareil et zone", d.selection());
    let gap = ((h - 500) / 7).clamp(0, 14);
    let at = y + 77 + gap;
    let pitch = 37 + gap;
    gains(s, [x, at, w, 34], pitch, ZONE, p);
    let at = at + 3 * pitch + 43 + gap;
    let order = d.look.paint.order(k);
    let reversed = d.look.paint.reversed(k);
    s.hint([x, at, w - 104, 32], ORDER);
    s.combo(460, [x + w - 94, at, 94, 32], ORDER, paint::ORDERS[order]);
    s.toggle(458, [x, at + 38, w, 32], "Inverser le sens", reversed);
    let at = at + 80 + gap;
    s.title([x, at, w - 100, 28], "Référence");
    s.right([x + w - 98, at, 98, 28], "4 s  ·  25 %", 13, SOFT);
    let active = v.patch.filter(|p| p.key == k && p.active(Instant::now()));
    for (i, (label, c)) in SWATCHES.into_iter().enumerate() {
        let row = [x, at + 32 + (i / 2) as i32 * 38, w, 33];
        let r = parts(row, 2, i as i32 % 2, 6);
        let on = active.is_some_and(|p| p.pattern == Pattern::ALL[i]);
        s.add(5210 + i as u32, r, label, Kind::Palette(c, on)).explain("La zone sélectionnée affiche cette couleur pendant 4 s. Les sorties inactives restent coupées.").when(available(d, v), UNAVAILABLE);
    }
    let bottom = [x, y + h - 34, w, 34];
    let adjusted = p != WhitePoint::default() || d.look.calibration.contains_key(k);
    s.btn(5204, parts(bottom, 2, 0, 8), "Réinitialiser")
        .explain("Réinitialiser la couleur et le sens de cette zone.")
        .when(adjusted || order != 0 || reversed, "Réglages d’origine");
    let status = parts(bottom, 2, 1, 8);
    if v.patch.is_some() {
        s.btn(5206, status, "Arrêter");
    } else if v.mode == Mode::default() {
        s.meta(status, "Aperçu seul");
    } else {
        s.meta(status, "Sorties actives");
    }
}

pub(super) fn click(d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    let key = d.key();
    match id {
        5204 => {
            d.look.balance.remove(key);
            d.look.calibration.remove(key);
            d.look.paint.set_order(key, 0);
            d.look.paint.set_reversed(key, false);
            actions::apply(d);
        }
        5205 => d.studio.tones = false,
        5206 => (),
        5210..=5215 if available(d, v) => {
            let patch = Patch::new(key, Pattern::ALL[(id - 5210) as usize], Instant::now());
            command(Command::Reference(Some(patch)));
            return Ok(());
        }
        _ => return Err(UNAVAILABLE.into()),
    }
    command(Command::Reference(None));
    Ok(())
}

pub(super) fn change(d: &mut Desk, id: u32, n: i32) -> Result<(), String> {
    let key = d.key();
    let (base, mut point, invalid) = if id >= LED {
        (
            LED,
            d.look.paint.trim(key, d.studio.point),
            "Réglages invalides",
        )
    } else {
        let p = d.look.balance.get(key).copied().unwrap_or_default();
        (ZONE, p, "Valeur incompatible avec ce profil.")
    };
    let index = id.wrapping_sub(base) as usize;
    let range = components(point).get(index).copied().ok_or(invalid)?;
    if !(range.lo..=range.hi).contains(&n) {
        return Err(invalid.into());
    }
    if index == 3 {
        point.gamma = n as u16;
    } else {
        point.gain[index] = n as u8;
    }
    if base == LED {
        d.look.paint.set_trim(key, d.studio.point, point);
    } else if point == WhitePoint::default() {
        d.look.balance.remove(key);
    } else {
        d.look.balance.insert(key.into(), point);
    }
    actions::apply(d);
    Ok(())
}
