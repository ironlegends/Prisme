//! Composition en direct, avec masque exprimé dans les coordonnées de l’aperçu.
mod animation;
use super::*;
use crate::{
    i18n::tr,
    studio::layers::{Layer, MAX_LAYERS},
    studio::modulation::Target,
};
pub use animation::curve;
fn motif(layer: &Layer) -> &'static str {
    layer.art.map_or("Aplat", |a| a.name())
}

fn properties(l: &Layer) -> [Binding<Layer>; 3] {
    [
        bind!(484, "Opacité", l.opacity, 0, 100, " %"),
        bind!(485, "Vitesse", l.speed, 0, 100, " %"),
        bind!(486, "Angle", l.angle, 0, 359, "°"),
    ]
}

pub fn page(s: &mut Sheet, d: &Desk) {
    let ([x, y, w, h], right) = s.stage();
    let all = &d.look.layers;
    let i = d.studio.layer;
    let height = (h * 58 / 100).min(h - 217);
    s.art([x, y, w, height], Surface::Layers);
    let top = y + height + 11;
    s.title(
        [x, top, w - 343, 36],
        format!("Calques   ·   {} sur {MAX_LAYERS}", all.len()),
    );
    let command_area = |i| parts([x + w - 335, top, 335, 36], 3, i, 6);
    s.btn(5600, command_area(0), "Importer")
        .explain("Prisme FX  ·  .prisme-fx.json");
    s.btn(5601, command_area(1), "Exporter")
        .when(!all.is_empty(), "Ajoute d’abord un calque.");
    s.primary(480, command_area(2), "Ajouter")
        .when(all.len() < MAX_LAYERS, "Huit calques sont déjà présents.");
    let n = (h - height - 57) / 4;
    for (j, (key, layer)) in all.iter().enumerate().rev().enumerate() {
        let row = [x, top + 45 + j as i32 / 2 * n, w, n - 5];
        let a = parts(row, 2, j as i32 % 2, 8);
        let name = motif(layer);
        let status = if layer.enabled {
            format!("{} %", layer.opacity)
        } else {
            "Masqué".into()
        };
        s.tab(
            500 + key as u32,
            a,
            format!("{}  ·  {name}   ·   {status}", key + 1),
            i == key,
        );
    }
    if all.is_empty() {
        s.hint(
            [x, top + 52, w, 28],
            "Ajoute une couleur ou un motif au-dessus de la scène.",
        );
        s.meta(
            [x, top + 86, w, 26],
            "Les profils conservent les calques, leur ordre et leur masque.",
        );
    }
    let [x, y, w, h] = s.inspector(right, 18);
    let Some(layer) = all.get(i) else {
        s.title([x, y, w, 30], "Source");
        s.hint([x, y + 42, w, 32], d.look.scene.name());
        s.btn(425, [x, y + 92, w, 37], "Choisir une scène");
        s.btn(421, [x, y + 142, w, 37], "Régler le rendu");
        s.title([x, y + 223, w, 27], "Masquage");
        for (n, t) in [
            "Un rectangle limite l’effet à une zone.",
            "Trace-le directement dans l’aperçu.",
            "Modifie son opacité pour laisser",
            "apparaître l’image en dessous.",
        ]
        .iter()
        .enumerate()
        {
            s.hint([x, y + 263 + 25 * n as i32, w, 24], *t)
        }
        return;
    };
    if d.studio.envelope.is_some() {
        return animation::panel(s, d, layer, [x, y, w, h]);
    }
    let row = |k| [x, y + k, w, 36];
    let visibility = format!("Calque {} visible", i + 1);
    s.toggle(481, row(0), visibility, layer.enabled);
    s.combo(482, row(44), "Motif", motif(layer));
    editors::blend(s, 483, row(87), layer.blend_mode);
    let [opacity, speed, angle] = properties(layer);
    opacity.slider(s, row(130));
    speed
        .slider(s, row(169))
        .when(layer.art.is_some(), "Un aplat ne bouge pas.");
    angle
        .slider(s, row(208))
        .when(layer.art.is_some(), "Sans rotation pour une couleur unie.");
    editors::colors(s, 487, row(251), 8, [layer.first, layer.second])[1].when(
        layer.art.is_some() || layer.links.iter().any(|l| l.target == Target::ColorMix),
        "Un aplat utilise la couleur A.",
    );
    let [a, b, u, t] = layer.mask;
    s.meta(
        [x, y + 296, w, 23],
        format!("Masque  ·  X {a}   Y {b}   ·   {u} × {t} %"),
    );
    s.quiet(489, row(321), "Effacer le masque");
    let label = if layer.links.is_empty() {
        tr("Animation").into_owned()
    } else {
        format!("{}  ·  {}", tr("Animation"), layer.links.len())
    };
    s.link(5602, row(364), label, "\u{E945}");
    s.btn(490, parts(row(h - 88), 2, 0, 8), "Monter")
        .when(i + 1 < all.len(), "Premier plan atteint.");
    s.btn(491, parts(row(h - 88), 2, 1, 8), "Descendre")
        .when(i > 0, "Arrière-plan atteint.");
    s.btn(492, parts(row(h - 43), 2, 0, 8), "Dupliquer")
        .when(all.len() < MAX_LAYERS, "Nombre maximal atteint.");
    s.danger(493, parts(row(h - 43), 2, 1, 8), "Retirer");
}
pub fn mask(dc: HDC, a: Area, d: &Desk, v: &View) {
    live(dc, a, v);
    if let Some(layer) = d.look.layers.get(d.studio.layer) {
        let ink = if layer.enabled { ACCENT } else { MUTED };
        fields::crop(dc, a, layer.mask, [100, 100], ink);
        let [x, y, w, h] = a;
        rounded(dc, [x + 9, y + h - 36, (w - 18).min(320), 26], 7, BG);
        label(
            dc,
            &tr("Glisse pour tracer le masque du calque"),
            [x + 17, y + h - 36, w - 32, 26],
            13,
            450,
            INK,
        )
    }
}
pub fn click(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    if id >= 5600 {
        return animation::click(hwnd, d, id);
    }
    let list = &mut d.look.layers;
    let ui = &mut d.studio;
    let i = ui.layer;
    if (500..=507).contains(&id) {
        let next = (id - 500) as usize;
        if next < list.len() {
            ui.layer = next;
            ui.knot = None;
            ui.envelope = ui.envelope.map(|_| 0);
        }
        return Ok(());
    }
    let count = list.len();
    match (id, list.get_mut(i)) {
        (480 | 492, current) => {
            ui.envelope = None;
            ui.knot = None;
            reject_if(count >= MAX_LAYERS, "Nombre maximal de calques atteint.")?;
            let (next, layer) = if id == 480 {
                (count, Layer::default())
            } else {
                let selected = current.ok_or("Calque absent.")?;
                (i + 1, selected.clone())
            };
            list.insert(next, layer);
            ui.layer = next;
        }
        (490 | 491, _) => {
            let next = i.saturating_add_signed(if id == 490 { 1 } else { -1 });
            if next < count && i < count {
                list.swap(i, next);
                ui.layer = next
            }
        }
        (493, Some(_)) => {
            list.remove(i);
            ui.layer = i.min(list.len().saturating_sub(1));
            d.note = "Calque retiré. Ctrl+Z pour le restaurer.".into()
        }
        (493, None) => {}
        (_, None) => return Err("Ajoute d’abord un calque.".into()),
        (481, Some(l)) => l.enabled = !l.enabled,
        (482, Some(l)) => {
            if let Some(art) = fields::choose_style(hwnd, id, "Aplat", l.art) {
                l.art = art;
                if let Some(a) = art {
                    [l.first, l.second] = a.palette()
                }
            }
        }
        (483, Some(l)) => {
            let mode = &mut l.blend_mode;
            *mode = native::choose_index(hwnd, id, &fields::BLEND, *mode).unwrap_or(*mode);
        }
        (487 | 488, Some(l)) => {
            let col = if id == 487 {
                &mut l.first
            } else {
                &mut l.second
            };
            *col = actions::pick(hwnd, *col).unwrap_or(*col);
        }
        (489, Some(l)) => l.mask = [0, 0, 100, 100],
        _ => return Ok(()),
    }
    actions::apply(d);
    Ok(())
}
pub fn change(d: &mut Desk, id: u32, n: i32) -> Result<(), String> {
    if id >= 5600 {
        return animation::change(d, id, n);
    }
    let layers = &mut d.look.layers;
    let layer = layers.get_mut(d.studio.layer).ok_or("Calque absent.")?;
    if let Some(binding) = properties(layer).into_iter().find(|p| p.id == id) {
        (binding.write)(layer, n);
        actions::apply(d);
    }
    Ok(())
}
pub fn pointer(d: &mut Desk, s: &Sheet, pt: Pt, first: bool) {
    if let Some(a) = s.find(Surface::Transfer)
        && d.studio.knot.is_some()
        && (first && inside(a, pt) || matches!(d.drag, Some(Drag::Knot(..))))
    {
        animation::drag(d, a, pt, first);
        return;
    }
    let selected = d.look.layers.get_mut(d.studio.layer);
    let (Some(a), Some(layer)) = (s.find(Surface::Layers), selected) else {
        return;
    };
    if first && inside(a, pt) {
        d.drag = Some(Drag::Mask(pt))
    } else if let (false, Some(Drag::Mask(start))) = (first, &d.drag) {
        let mask = fields::percent(*start, pt, a);
        if mask != layer.mask {
            layer.mask = mask;
            actions::apply(d)
        }
    }
}
