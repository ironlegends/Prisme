//! Layer envelopes are part of a look. Only the current inspector selection lives in Studio.
use super::*;
use crate::{
    effects,
    i18n::tr,
    studio::modulation::{Curve, Link, MAX_KEYS, MAX_LINKS, Signal, Target},
};

const INPUTS: [(Signal, &str); 11] = [
    (Signal::Pulse, "Pulsation"),
    (Signal::Ramp, "Rampe"),
    (Signal::Triangle, "Triangle"),
    (Signal::Bass, "Basses"),
    (Signal::Mid, "Médiums"),
    (Signal::Treble, "Aigus"),
    (Signal::Peak, "Crête"),
    (Signal::Brightness, "Luminosité"),
    (Signal::Red, "Rouge"),
    (Signal::Green, "Vert"),
    (Signal::Blue, "Bleu"),
];
const TARGETS: [(Target, &str); 8] = [
    (Target::Opacity, "Opacité"),
    (Target::Hue, "Teinte"),
    (Target::ColorMix, "Combinaison"),
    (Target::Angle, "Angle"),
    (Target::RevealX, "Largeur"),
    (Target::RevealY, "Hauteur"),
    (Target::PositionX, "Position X"),
    (Target::PositionY, "Position Y"),
];
const CURVES: [(Curve, &str); 3] = [
    (Curve::Linear, "Linéaire"),
    (Curve::Smooth, "Douce"),
    (Curve::Hold, "Palier"),
];
const PRESETS: [(&str, Option<(Signal, Target)>); 3] = [
    ("Pulsation", None),
    ("Luminosité", Some((Signal::Brightness, Target::ColorMix))),
    ("Basses", Some((Signal::Bass, Target::Opacity))),
];
const BAD: &str = "Commande indisponible.";
const FULL: &str = "Limite atteinte.";

fn label_of<T: Eq>(list: &'static [(T, &'static str)], item: T) -> &'static str {
    list.iter().find(|v| v.0 == item).map_or("—", |v| v.1)
}
fn link_index(envelope: Option<usize>, links: &[Link]) -> Option<usize> {
    let start = envelope.unwrap_or(0).min(links.len().saturating_sub(1));
    (start..links.len())
        .chain((0..start).rev())
        .find(|&i| !links[i].source.retired())
}
fn choose<T: Copy + PartialEq>(hwnd: HWND, id: u32, items: &[(T, &str)], value: &mut T) {
    *value = native::choose_pair(hwnd, id, items, *value).unwrap_or(*value);
}
fn point_bounds(keys: &[[u8; 2]], i: usize) -> Option<(u8, u8)> {
    (i > 0 && i + 1 < keys.len()).then(|| (keys[i - 1][0] + 1, keys[i + 1][0] - 1))
}

fn dot_at([x, y, w, h]: Area, [u, v]: [u8; 2]) -> Pt {
    [
        x + (w * i32::from(u) + 50) / 100,
        y + h - (h * i32::from(v) + 50) / 100,
    ]
}

pub(super) fn drag(d: &mut Desk, area: Area, [mx, my]: Pt, first: bool) {
    let ui = &mut d.studio;
    let Some(link) = d.look.layers.get_mut(ui.layer).and_then(|l| {
        let index = link_index(Some(ui.envelope?), &l.links)?;
        ui.envelope = Some(index);
        l.links.get_mut(index)
    }) else {
        return;
    };
    let plot = inset(area, 8);
    let [x, y, w, h] = plot;
    if w <= 0 || h <= 0 {
        return;
    }
    if first {
        let nearest = link
            .keys
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let [cx, cy] = dot_at(plot, *p);
                ((cx - mx).pow(2) + (cy - my).pow(2), i, [mx - cx, my - cy])
            })
            .min_by_key(|&(distance, _, _)| distance);
        if let Some((0..=169, index, offset)) = nearest {
            ui.knot = Some(index);
            d.drag = Some(Drag::Knot(index, offset));
        }
        return;
    }
    let Some(Drag::Knot(index, [dx, dy])) = d.drag else {
        return;
    };
    if Some(index) != ui.knot || index >= link.keys.len() {
        return;
    }
    let percent =
        |value: i32, total: i32| ((value.clamp(0, total) * 100 + total / 2) / total) as u8;
    let at = point_bounds(&link.keys, index).map_or(link.keys[index][0], |(lo, hi)| {
        percent(mx - dx - x, w).clamp(lo, hi)
    });
    let point = [at, percent(y + h - (my - dy), h)];
    if link.keys[index] != point {
        link.keys[index] = point;
        actions::apply(d);
    }
}

/// One GDI polyline per graph. Draw step transitions vertically at the selected knots.
pub fn curve(dc: HDC, area: Area, d: &Desk) {
    let Some(layer) = d.look.layers.get(d.studio.layer) else {
        return;
    };
    let Some(link) = link_index(d.studio.envelope, &layer.links).and_then(|i| layer.links.get(i))
    else {
        return;
    };
    let selected = d.studio.knot.filter(|&i| i < link.keys.len());
    let [x, y, w, h] = inset(area, 8);
    if w <= 0 || h <= 0 {
        return;
    }
    block(dc, area, BG);
    for i in 0..=4 {
        block(dc, [x + i * w / 4, y, 1, h], LINE);
        block(dc, [x, y + i * h / 4, w + 1, 1], LINE);
    }
    let pos = |i: i32| {
        let mut value = link.curve_percent(i as f32);
        if selected.is_none() {
            let [lo, hi] = link.range.map(f32::from);
            value = (lo + (hi - lo) * value) / 100.;
        }
        [
            x + (w * i + 50) / 100,
            y + h - (value * h as f32).round() as i32,
        ]
    };
    let mut points = [POINT { x: 0, y: 0 }; 201];
    let mut n = 0;
    for i in 0..=100 {
        let [x, y] = pos(i).map(scale);
        if link.curve == Curve::Hold && n > 0 && points[n - 1].y != y {
            points[n] = POINT {
                x,
                y: points[n - 1].y,
            };
            n += 1;
        }
        points[n] = POINT { x, y };
        n += 1;
    }
    // SAFETY: the fixed array holds 101 samples and up to 100 vertical steps.
    // The previous pen is restored before the temporary pen is released.
    unsafe {
        let pen = CreatePen(PS_SOLID, scale(2).max(1), color(SKY));
        if !pen.is_null() {
            let old = SelectObject(dc, pen);
            Polyline(dc, points.as_ptr(), n as i32);
            SelectObject(dc, old);
            DeleteObject(pen);
        }
    }
    for (i, [at, _]) in link.keys.iter().enumerate() {
        let [cx, cy] = pos(i32::from(*at));
        let on = selected == Some(i);
        let r = if on { 6 } else { 4 };
        frame(
            dc,
            [cx - r, cy - r, 2 * r + 1, 2 * r + 1],
            r,
            if on { ACCENT } else { INK },
            BG,
        );
    }
}

pub(super) fn panel(s: &mut Sheet, d: &Desk, layer: &Layer, [x, y, w, h]: Area) {
    let row = |dy| [x, y + dy, w, 34];
    let top = |s: &mut Sheet, name: &str| {
        s.title([x, y, w - 110, 34], name);
        s.link(5603, [x + w - 105, y, 105, 34], "Retour", "\u{E72B}");
    };
    let links = &layer.links;
    let idx = link_index(d.studio.envelope, links);
    let Some((idx, link)) = idx.map(|i| (i, &links[i])) else {
        top(s, "Animation");
        s.hint(row(63), "Choisis une source pour le calque.");
        for (n, (label, ..)) in PRESETS.into_iter().enumerate() {
            s.btn(5640 + n as u32, row(106 + n as i32 * 46), label)
                .when(links.len() < MAX_LINKS, FULL);
        }
        s.meta(row(310), "La source active reste inchangée.");
        return;
    };
    if let Some(key) = d.studio.knot.filter(|&i| i < link.keys.len()) {
        top(s, "Courbe");
        s.art([x, y + 47, w, h - 303], Surface::Transfer);
        let step = h - 243;
        s.ico(5620, [x, y + step, 34, 34], "Précédent", "\u{E76B}")
            .when(key > 0, "Première étape");
        s.right(
            [x + 39, y + step, w / 2 + 2, 34],
            format!("{}  {} / {}", tr("Point"), key + 1, link.keys.len()),
            14,
            INK,
        );
        s.ico(5621, [x + w - 34, y + step, 34, 34], "Suivant", "\u{E76C}")
            .when(key + 1 < link.keys.len(), "Dernière étape");
        let [at, value] = link.keys[key];
        let bounds = point_bounds(&link.keys, key);
        let (lo, hi) = bounds.unwrap_or((0, 100));
        let position = Value::new(at.into(), lo.into(), hi.into(), " %");
        let movable = bounds.is_some();
        s.slider(5622, row(h - 194), "Position X", position)
            .when(movable && lo < hi, "Paramètre inactif dans ce mode.");
        s.slider(5623, row(h - 150), "Position Y", pct(value));
        s.btn(5624, parts(row(h - 94), 2, 0, 8), "Ajouter")
            .when(link.keys.len() < MAX_KEYS, FULL);
        s.danger(5625, parts(row(h - 94), 2, 1, 8), "Retirer")
            .when(movable, "Deux étapes minimum.");
        s.btn(5626, row(h - 43), "Réinitialiser");
        return;
    }
    top(s, "Animation");
    for (pos, (j, _)) in links
        .iter()
        .enumerate()
        .filter(|(_, link)| !link.source.retired())
        .enumerate()
    {
        let cell = parts(row(42), 5, pos as i32, 5);
        s.tab(5610 + j as u32, cell, (pos + 1).to_string(), j == idx);
    }
    s.ico(5604, parts(row(42), 5, 4, 5), "Ajouter", "\u{E710}")
        .when(links.len() < MAX_LINKS, FULL);
    let combo = |s: &mut Sheet, id, n, text: &str, val: &str| {
        let align = (w * 30 / 100).clamp(78, 108);
        s.hint([x, y + n, align - 4, 34], text);
        s.combo(id, [x + align, y + n, w - align, 34], text, val);
    };
    combo(s, 5605, 86, "Source", label_of(&INPUTS, link.source));
    combo(s, 5606, 127, "Cible", label_of(&TARGETS, link.target));
    let condition = match link.source {
        Signal::Bass | Signal::Mid | Signal::Treble | Signal::Peak
            if d.look.scene != Scene::Audio =>
        {
            Some("Audio")
        }
        _ if link.target == Target::Angle && layer.art.is_none() => Some("Motif"),
        _ => None,
    };
    if let Some(text) = condition {
        let why = format!("{}  ·  {}", tr("Inactif"), tr(text));
        s.text(row(163), why, 13, 500, GOLD);
    } else {
        s.art([x, y + 171, w, (h - 422).min(127)], Surface::Transfer);
    }
    let start = h - 240;
    s.slider(5607, row(start), "Début", pct(link.range[0]));
    s.slider(5608, row(start + 39), "Fin", pct(link.range[1]));
    if link.source.timed() {
        let at = row(start + 81);
        s.hint(parts(at, 2, 0, 6), "Durée");
        let period = Value::new(link.period_ms as i32, 100, 3_600_000, " s").precision(3);
        s.number(5609, parts(at, 2, 1, 6), "Durée", period);
        s.slider(5614, row(start + 120), "Phase", pct(link.phase));
    }
    combo(s, 5615, h - 80, "Transition", label_of(&CURVES, link.curve));
    s.btn(5616, parts(row(h - 38), 2, 0, 7), "Courbe");
    s.danger(5617, parts(row(h - 38), 2, 1, 7), "Retirer");
}

fn exchange(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    let save = id == 5601;
    let Some(path) = file_dialog::choose(hwnd, save, "Calques", effects::PACK)? else {
        return Ok(());
    };
    if save {
        effects::export(&path, &d.look.layers)?;
        d.note = "Fichier exporté.".into();
        return Ok(());
    }
    let new = effects::import(&path)?;
    if !actions::ask(hwnd, "Prisme · FX", "Remplacer les calques actuels ?") {
        return Ok(());
    }
    d.look.layers = new;
    d.studio.layer = d.look.layers.len() - 1;
    d.studio.envelope = None;
    d.studio.knot = None;
    actions::apply(d);
    d.note = "Import terminé. Ctrl+Z pour annuler.".into();
    Ok(())
}

fn add_point(link: &mut Link, selected: usize) -> Result<usize, String> {
    reject_if(!(2..MAX_KEYS).contains(&link.keys.len()), FULL)?;
    // Prefer the interval to the right, falling back to the widest editable interval.
    let index = (0..link.keys.len() - 1)
        .filter(|&i| link.keys[i + 1][0] > link.keys[i][0] + 1)
        .max_by_key(|&i| (i == selected, link.keys[i + 1][0] - link.keys[i][0]))
        .ok_or(FULL)?;
    let [[a, b], [c, d]] = [link.keys[index], link.keys[index + 1]];
    let x = a + (c - a) / 2;
    let y = if link.curve == Curve::Hold {
        b
    } else {
        (b + d) / 2
    };
    link.keys.insert(index + 1, [x, y]);
    Ok(index + 1)
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    if matches!(id, 5600 | 5601) {
        return exchange(hwnd, d, id);
    }
    let ui = &mut d.studio;
    let links = &mut d.look.layers.get_mut(ui.layer).ok_or(BAD)?.links;
    let idx = link_index(ui.envelope, links);
    match (id, idx.and_then(|i| links.get_mut(i))) {
        (5602 | 5610..=5613, _) => {
            let value = id.saturating_sub(5610) as usize;
            if id != 5602 && !links.get(value).is_some_and(|link| !link.source.retired()) {
                return Ok(());
            }
            ui.envelope = link_index(Some(value), links).or(Some(0));
            ui.knot = None;
            return Ok(());
        }
        (5603, _) => {
            if ui.knot.take().is_none() {
                ui.envelope = None;
            }
            return Ok(());
        }
        (5604 | 5640..=5642, _) => {
            reject_if(links.len() >= MAX_LINKS, FULL)?;
            let mut link = Link::default();
            if let Some((source, target)) = PRESETS[id.saturating_sub(5640) as usize].1 {
                link.source = source;
                link.target = target;
                link.range = [0, 100];
            }
            ui.envelope = Some(links.len());
            ui.knot = None;
            links.push(link);
        }
        (5617, Some(_)) => {
            let idx = idx.ok_or(BAD)?;
            links.remove(idx);
            ui.envelope = link_index(Some(idx), links).or(Some(0));
            ui.knot = None;
        }
        (5605, Some(link)) => choose(hwnd, id, &INPUTS, &mut link.source),
        (5606, Some(link)) => choose(hwnd, id, &TARGETS, &mut link.target),
        (5615, Some(link)) => choose(hwnd, id, &CURVES, &mut link.curve),
        (5616, Some(link)) => {
            if link.keys.is_empty() {
                link.keys = vec![[0, 0], [100, 100]];
            }
            ui.knot = Some(0);
        }
        (5620..=5626, Some(link)) => {
            let key = ui.knot.filter(|&i| i < link.keys.len()).ok_or(BAD)?;
            ui.knot = match id {
                5620 | 5621 => {
                    let next = key.saturating_add_signed(if id == 5620 { -1 } else { 1 });
                    ui.knot = Some(next.min(link.keys.len() - 1));
                    return Ok(());
                }
                5624 => Some(add_point(link, key)?),
                5625 if point_bounds(&link.keys, key).is_some() => {
                    link.keys.remove(key);
                    Some(key - 1)
                }
                5626 => {
                    link.keys.clear();
                    None
                }
                _ => return Err(BAD.into()),
            };
        }
        _ => return Err(BAD.into()),
    }
    actions::apply(d);
    Ok(())
}

pub(super) fn change(d: &mut Desk, id: u32, n: i32) -> Result<(), String> {
    let ui = &d.studio;
    let links = &mut d.look.layers.get_mut(ui.layer).ok_or(BAD)?.links;
    let idx = link_index(ui.envelope, links).ok_or(BAD)?;
    let current = links.get_mut(idx).ok_or(BAD)?;
    let mut link = current.clone();
    let percent = || u8::try_from(n).ok().filter(|&n| n <= 100).ok_or(BAD);
    match id {
        5607 | 5608 => link.range[(id - 5607) as usize] = percent()?,
        5609 if link.source.timed() => link.period_ms = n.try_into().map_err(|_| BAD)?,
        5614 if link.source.timed() => link.phase = percent()?,
        5622 | 5623 => {
            let key = ui.knot.and_then(|key| link.keys.get_mut(key)).ok_or(BAD)?;
            key[(id - 5622) as usize] = percent()?;
        }
        _ => return Err(BAD.into()),
    }
    reject_if(!link.valid(), BAD)?;
    *current = link;
    actions::apply(d);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solid_layer_color_b_follows_the_brightness_mix() {
        let mut d = Desk::new();
        d.page = 14;
        d.look.layers = vec![Layer::default()];
        d.look.layers[0].art = None;
        let sheet = |d: &Desk| pages::compose(d, &View::default(), [950, 696]);
        assert!(!sheet(&d).control(488).unwrap().enabled);
        click(null_mut(), &mut d, 5641).unwrap();
        click(null_mut(), &mut d, 5603).unwrap();
        assert!(sheet(&d).control(488).unwrap().enabled);
    }
    #[test]
    fn retired_animation_is_hidden_and_its_original_slot_is_not_editable() {
        let mut d = Desk::new();
        d.page = 14;
        d.look.layers = vec![Layer {
            links: vec![
                Link {
                    source: Signal::Cue,
                    ..Default::default()
                },
                Link::default(),
            ],
            ..Default::default()
        }];
        let retired = d.look.layers[0].links[0].clone();
        d.studio.envelope = Some(0);
        let sheet = pages::compose(&d, &View::default(), [950, 696]);
        assert!(sheet.control(5610).is_none());
        assert_eq!(sheet.control(5611).unwrap().title, "1");
        click(null_mut(), &mut d, 5610).unwrap();
        change(&mut d, 5607, 25).unwrap();
        assert_eq!(d.look.layers[0].links[0], retired);
        assert_eq!(d.look.layers[0].links[1].range[0], 25);
    }

    #[test]
    fn dragging_a_curve_point_selects_it_and_keeps_its_neighbors_ordered() {
        let mut d = Desk::new();
        d.page = 14;
        d.look.layers = vec![Layer {
            links: vec![Link {
                keys: vec![[0, 2], [50, 50], [80, 60], [100, 95]],
                ..Default::default()
            }],
            ..Default::default()
        }];
        d.studio.layer = 0;
        d.studio.envelope = Some(0);
        d.studio.knot = Some(0);
        let v = View::default();
        let mut s = pages::compose(&d, &v, [950, 696]);
        let [x, y, w, h] = inset(s.find(Surface::Transfer).unwrap(), 8);
        let before = d.look.clone();
        let center = [x + w / 2, y + h / 2];
        fields::pointer(&mut d, &v, &s, center, true);
        assert_eq!(d.studio.knot, Some(1));
        fields::pointer(&mut d, &v, &s, center, false);
        assert_eq!(d.look, before);
        fields::pointer(&mut d, &v, &s, [x + w + 84, y - 30], false);
        assert_eq!(d.look.layers[0].links[0].keys[1], [79, 100]);
        assert_eq!(d.look.layers[0].mask, before.layers[0].mask);
        s = pages::compose(&d, &v, [950, 696]);
        fields::pointer(&mut d, &v, &s, [x, y + h - h * 2 / 100], true);
        fields::pointer(&mut d, &v, &s, [x + w, y - 9], false);
        let link = &d.look.layers[0].links[0];
        assert!(link.valid());
        assert_eq!(link.keys[0], [0, 100]);
        assert_eq!(link.keys[2], [80, 60]);
        assert_eq!(d.look.scene, before.scene);
    }
    #[test]
    fn inserting_knots_does_not_overflow_duplicate_an_x_or_exceed_the_limit() {
        let mut link = Link {
            keys: vec![[0, 100], [1, 100], [100, 100]],
            ..Default::default()
        };
        assert_eq!(add_point(&mut link, 0).unwrap(), 2);
        assert_eq!(link.keys[2], [50, 100]);
        for _ in link.keys.len()..MAX_KEYS {
            add_point(&mut link, 0).unwrap();
            assert!(link.valid());
        }
        assert!(add_point(&mut link, 0).is_err());
        assert_eq!(link.keys.len(), MAX_KEYS);
    }
}
