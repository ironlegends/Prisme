//! Déplacer les zones : glisser, suivre la grille, redimensionner, pivoter, aligner et répartir.
use super::*;

pub(super) fn slide(m: Move, a: Area, p: Pt, snap: bool, grid: Option<u16>) -> XY {
    let start = uv(m.origin, a);
    let end = uv(p, a);
    std::array::from_fn(|i| {
        let val = m.shape.center[i] + end[i] - start[i];
        let pitch = grid.filter(|&n| n > 0).map_or(CELL[i], f32::from);
        if snap {
            (val / pitch).round() * pitch
        } else {
            val
        }
    })
}

pub(super) enum Resize {
    Width(i32),
    Height(i32),
    Handle(XY, XY),
}

pub(super) fn resize(d: &mut Desk, v: &View, edit: Resize) -> Result<(), &'static str> {
    let key = d.key();
    if key == "govee" {
        let orig = v
            .original_areas
            .as_ref()
            .ok_or("Aucun segment Govee importé.")?;
        let [_, _, w, h] = d
            .look
            .rope(orig)
            .get(d.segment)
            .ok_or("Aucun segment Govee importé.")?
            .map(|n| n as i32);
        let (target, delta) = match edit {
            Resize::Width(n) => (None, [n - w, 0]),
            Resize::Height(n) => (None, [0, n - h]),
            Resize::Handle(center, size) => {
                let [x, y] = cells(size);
                (Some(center), [x - w, y - h])
            }
        };
        d.look.rope_edit(orig, d.segment, target, delta);
    } else {
        let profile = v.original.as_deref().ok_or("Aucune disposition chargée.")?;
        let z = d.look.zone(profile, key).ok_or("Zone absente du profil.")?;
        let [w, h] = zone_size(key, &z);
        let factor = match edit {
            Resize::Width(n) => [n as f32 / w, 1.],
            Resize::Height(n) => [1., n as f32 / h],
            Resize::Handle(_, [x, y]) => [x.max(1.) / w, y.max(1.) / h],
        };
        d.look.resize(profile, key, factor, 0.);
    }
    Ok(())
}

pub(super) fn rotate(
    d: &mut Desk,
    v: &View,
    angle: impl FnOnce() -> f32,
) -> Result<(), &'static str> {
    let key = d.key();
    let profile = v.original.as_deref().ok_or("Aucune disposition chargée.")?;
    let z = d.look.zone(profile, key).ok_or("Zone absente du profil.")?;
    d.look.transform(profile, key, 1., angle() - z.degrees);
    Ok(())
}

pub fn group(d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    match id {
        427 => {
            let key = d.key();
            reject_if(key == "govee", "Utilise les segments du ruban.")?;
            if !d.look.mirrored.remove(key) {
                d.look.mirrored.insert(key.into());
            }
            actions::apply(d);
        }
        428 => balance::edit_selection(d, |d| {
            d.studio.deselected = false;
            d.studio.solo = false;
            d.studio.hidden = 0;
            let mut set = Group::default();
            for shape in shapes(d, v) {
                set.insert(shape.zone);
            }
            d.studio.group = set;
            if !set.contains(selected(d))
                && let Some(key) = set.first()
            {
                primary(d, key)
            }
        }),
        429 => balance::edit_selection(d, |d| d.studio.group = Default::default()),
        76..=79 if placement::visible(d) == 0 || d.studio.deselected => {
            return Err("Affiche un appareil avant de le déplacer.".into());
        }
        76..=79 => {
            let step = [[-1., 0.], [0., -1.], [0., 1.], [1., 0.]][id as usize - 76];
            let delta = if d.key() == "govee" {
                project(step)
            } else {
                step
            };
            apply_delta(d, v, delta)?;
            actions::apply(d);
        }
        _ => (),
    }
    Ok(())
}

pub(super) const ALIGN: &[&str] = &[
    "Bords gauches",
    "Centres en colonne",
    "Bords droits",
    "Bords supérieurs",
    "Centres en ligne",
    "Bords inférieurs",
];

pub(super) const SPREAD: &[&str] = &[
    "Entre les extrêmes en X",
    "Entre les extrêmes en Y",
    "Sur toute la largeur",
    "Sur toute la hauteur",
];

pub(super) fn aligned_center(anchor: Shape, current: Shape, kind: usize) -> XY {
    let axis = kind / 3;
    let direction = (kind % 3) as f32 - 1.;
    let mut target = current.center;
    target[axis] = anchor.center[axis] + direction * (anchor.extent(axis) - current.extent(axis));
    target
}

pub(super) fn arrange(d: &mut Desk, v: &View, kind: usize) -> Result<(), String> {
    let mut points = selected_shapes(d, v);
    if points.len() < 2 || kind >= ALIGN.len() + SPREAD.len() {
        return Err("Sélectionne au moins deux zones présentes sur le plan.".into());
    }
    let anchor = *points
        .iter()
        .find(|p| p.zone == selected(d))
        .ok_or("Zone absente du profil.")?;
    let axis = kind % 2;
    points.sort_by(|a, b| {
        a.center[axis]
            .total_cmp(&b.center[axis])
            .then(a.zone.cmp(&b.zone))
    });
    let max = [320., 200.][axis];
    let ends = if kind >= 8 {
        let radius = points.iter().map(|s| s.extent(axis)).fold(0., f32::max);
        reject_if(radius * 2. >= max, "Une zone est trop grande pour cet axe.")?;
        [radius, max - radius]
    } else {
        [
            points[0].center[axis],
            points[points.len() - 1].center[axis],
        ]
    };
    if kind >= ALIGN.len() && ends[1] - ends[0] < 0.01 {
        return Err("Centres déjà alignés. Utilise la largeur ou la hauteur entière.".into());
    }
    let mut look = d.look.clone();
    for (i, &point) in points.iter().enumerate() {
        let target = if kind < ALIGN.len() {
            aligned_center(anchor, point, kind)
        } else {
            let mut c = point.center;
            c[axis] = ends[0] + (ends[1] - ends[0]) * i as f32 / (points.len() - 1) as f32;
            c
        };
        if target == point.center {
            continue;
        }
        if d.key() == "govee" {
            look.rope_edit(
                v.original_areas.as_deref().ok_or("Profil indisponible.")?,
                point.zone,
                Some(target),
                [0, 0],
            )
        } else {
            look.move_center(
                v.original.as_deref().ok_or("Profil indisponible.")?,
                ZONES[point.zone].0,
                target,
            );
        }
    }
    reject_if(!look.valid(), "Profil indisponible.")?;
    d.look = look;
    Ok(())
}

pub(super) fn apply_delta(d: &mut Desk, v: &View, mut delta: XY) -> Result<(), String> {
    if d.key() == "govee" {
        let set = selected_set(d);
        let orig = v
            .original_areas
            .as_deref()
            .ok_or("Aucun segment Govee importé.")?;
        let all = d.look.rope(orig);
        let [mut dx, mut dy] = cells(delta);
        let segments = all.iter().enumerate().filter(|(i, _)| set.contains(*i));
        for (i, a) in segments.clone() {
            let [x, y, w, h] = a.map(|n| n as i32);
            if !(1..=12).contains(&w) || !(1..=9).contains(&h) {
                return Err(format!("Dimensions du segment {} invalides.", i + 1));
            }
            dx = dx.clamp(-x, 12 - x - w);
            dy = dy.clamp(-y, 9 - y - h);
        }
        if dx == 0 && dy == 0 {
            return Ok(());
        }
        for (i, a) in segments {
            let [x, y, w, h] = a.map(|n| n as f32);
            let target = project([x + w / 2. + dx as f32, y + h / 2. + dy as f32]);
            d.look.rope_edit(orig, i, Some(target), [0, 0])
        }
    } else {
        let profile = v.original.as_deref().ok_or("Profil indisponible.")?;
        let points = selected_shapes(d, v);
        reject_if(points.is_empty(), "Zone absente du profil.")?;
        for s in &points {
            for (j, max) in [320., 200.].into_iter().enumerate() {
                let c = s.center[j].clamp(0., max);
                delta[j] = delta[j].clamp(-c, max - c);
            }
        }
        if delta == [0., 0.] {
            return Ok(());
        }
        for s in points {
            let [x, y] = s.center;
            d.look
                .move_center(profile, ZONES[s.zone].0, [x + delta[0], y + delta[1]]);
        }
    }
    Ok(())
}

pub(super) fn begin_placement(d: &mut Desk, v: &View, a: Area, p: Pt) {
    if !inside(a, p) {
        return;
    }
    let all = placement::shown(d, v);
    let solo = d.studio.solo && d.zone != 16 && !d.studio.deselected;
    let current = current_zone(d);
    let tagged = board::pick(&all, current, d.zone == 16, a, p);
    if unsafe { GetKeyState(VK_CONTROL as i32) } < 0 && !solo {
        let next = tagged.or_else(|| {
            let z = selected_set(d);
            let q = uv(p, a);
            all.iter()
                .filter(|m| m.has(q))
                .min_by_key(|s| (z.contains(s.zone), (s.size[0] * s.size[1]) as u32))
                .copied()
        });
        if let Some(shape) = next {
            balance::edit_selection(d, |d| extend(d, shape.zone));
        }
        return;
    }
    let knob = all.iter().find(|m| {
        m.zone == current
            && d.zone != 16
            && board::spin(**m, a)
                .is_some_and(|[x, y]| x.abs_diff(p[0]) <= 12 && y.abs_diff(p[1]) <= 12)
    });
    // La poignée de rotation prime sur les coins, puis l’étiquette sur le corps de la zone.
    let grab = match (knob, hit(&all, current, p, a, solo), tagged) {
        (Some(&shape), _, _) => Some(shape.grab(p, MoveKind::Rotate)),
        (_, Some(m), _) if m.kind == MoveKind::Resize => Some(m),
        (_, _, Some(shape)) => Some(shape.grab(p, MoveKind::Translate)),
        (_, under, _) => under,
    };
    balance::edit_selection(d, |d| {
        if let Some(m) = grab {
            if m.kind != MoveKind::Translate || !selected_set(d).contains(m.shape.zone) {
                d.studio.group = Default::default()
            }
            primary(d, m.shape.zone);
            d.drag = Some(Drag::Place(m));
        } else {
            placement::deselect(d)
        }
    });
}

pub(super) fn drag_placement(d: &mut Desk, v: &View, a: Area, p: Pt, m: Move) {
    if p[0].abs_diff(m.origin[0]) < 2
        && p[1].abs_diff(m.origin[1]) < 2
        && d.studio.undo.gesture.as_ref().is_none_or(|l| l == &d.look)
    {
        return;
    }
    let key = d.key();
    if m.kind == MoveKind::Rotate {
        let angle = || board::angle(m.shape, a, m.origin, p);
        if rotate(d, v, angle).is_ok() {
            actions::apply(d);
        }
        return;
    }
    let snap = d.studio.snap && key != "govee";
    let to = slide(m, a, p, snap, d.preferences.grid());
    if m.kind == MoveKind::Resize {
        let size = m.shape.local(uv(p, a)).map(|n| 2. * n.abs());
        let _ = resize(d, v, Resize::Handle(m.shape.center, size));
    } else if selected_set(d).count_ones() > 1 {
        let Some(at) = shapes(d, v).find(|s| s.zone == m.shape.zone) else {
            return;
        };
        if let Err(error) = apply_delta(d, v, [to[0] - at.center[0], to[1] - at.center[1]]) {
            d.note = error;
            return;
        }
    } else if key == "govee" {
        if let Some(orig) = &v.original_areas {
            d.look.rope_edit(orig, d.segment, Some(to), [0, 0]);
        }
    } else if let Some(profile) = v.original.as_deref() {
        d.look.move_center(profile, key, to);
    }
    actions::apply(d)
}
