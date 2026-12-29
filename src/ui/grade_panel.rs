//! Le recadrage manipule les coordonnées de la source, jamais celles du résultat.
use super::*;
use crate::art::STYLES;

pub fn click(hwnd: HWND, d: &mut Desk, _: &View, id: u32) -> Result<(), String> {
    let l = &mut d.look;
    let g = &mut l.grade;
    match id {
        300 => {
            d.original = !d.original;
            return Ok(());
        }
        301 => g.bars = !g.bars,
        302 => g.mirror = !g.mirror,
        303 => g.flip = !g.flip,
        304..=315 | 318 | 319 | 322 | 323 => {
            let p = fields::correction(l, id & !1).ok_or("Commande indisponible.")?;
            let step = if p.id == 314 { 2 } else { 5 };
            let delta = if id.is_multiple_of(2) { -step } else { step };
            (p.write)(l, (p.raw + delta).clamp(p.value.lo, p.value.hi));
        }
        316 => {
            let Some(overlay) = fields::choose_style(hwnd, id, "Aucun motif", l.overlay) else {
                return Ok(());
            };
            l.overlay = overlay;
        }
        317 => {
            l.overlay = step(fields::style_index(l.overlay), true, STYLES.len() + 1)
                .checked_sub(1)
                .map(|i| STYLES[i]);
        }
        320 => {
            let Some(mode) = native::choose_index(hwnd, id, &fields::BLEND, l.blend_mode) else {
                return Ok(());
            };
            l.blend_mode = mode;
        }
        321 => l.blend_mode = step(l.blend_mode.into(), true, fields::BLEND.len()) as u8,
        324 => g.crop = [0, 0, 100, 100],
        325 => {
            *g = Default::default();
            l.overlay = None;
            l.opacity = 35;
            l.blend_mode = 0;
            d.original = false;
        }
        328 | 329 => {
            actions::pick_pair(hwnd, id == 328, &mut l.first, &mut l.second);
        }
        _ => return Ok(()),
    }
    actions::apply(d);
    Ok(())
}
