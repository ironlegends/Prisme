//! Rectangles des zones sur le canevas : position, taille, angle et sélection.
use super::*;

#[derive(Clone, Copy, Debug)]
pub struct Move {
    pub(super) origin: Pt,
    pub(super) shape: Shape,
    pub(super) kind: MoveKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MoveKind {
    Translate,
    Resize,
    Rotate,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Shape {
    pub(super) zone: usize,
    pub(super) center: XY,
    pub(super) size: XY,
    pub(super) angle: f32,
}

impl Shape {
    pub(super) fn grab(self, origin: Pt, kind: MoveKind) -> Move {
        Move {
            origin,
            shape: self,
            kind,
        }
    }

    pub(super) fn extent(self, axis: usize) -> f32 {
        let (s, c) = self.angle.to_radians().sin_cos();
        (self.size[axis] * c.abs() + self.size[1 - axis] * s.abs()) * 0.5
    }

    pub(super) fn local(&self, pt: XY) -> XY {
        let [a, b] = [pt[0] - self.center[0], pt[1] - self.center[1]];
        let (s, c) = self.angle.to_radians().sin_cos();
        [a * c + b * s, b * c - a * s]
    }

    pub(super) fn has(&self, pt: XY) -> bool {
        let [u, v] = self.local(pt);
        u.abs() <= self.size[0] / 2. + 1.5 && v.abs() <= self.size[1] / 2. + 1.5
    }

    pub(super) fn map(&self, uv: XY, [x, y, w, h]: Area) -> Pt {
        let a = (uv[0] - 0.5) * self.size[0];
        let b = (uv[1] - 0.5) * self.size[1];
        let (s, c) = self.angle.to_radians().sin_cos();
        [
            x + ((self.center[0] + a * c - b * s) * w as f32 / 320.).round() as i32,
            y + ((self.center[1] + b * c + a * s) * h as f32 / 200.).round() as i32,
        ]
    }

    pub(super) fn corners(&self, a: Area) -> [Pt; 4] {
        [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|p| self.map(p, a))
    }

    fn handle(&self, p: Pt, a: Area) -> bool {
        self.corners(a)
            .iter()
            .any(|&[x, y]| x.abs_diff(p[0]) <= 7 && y.abs_diff(p[1]) <= 7)
    }
}

pub(super) fn uv([px, py]: Pt, [x, y, w, h]: Area) -> XY {
    [
        (px - x) as f32 * 320. / w as f32,
        (py - y) as f32 * 200. / h as f32,
    ]
}

pub(super) const CELL: XY = [320. / 12., 200. / 9.];

pub(super) fn project([x, y]: XY) -> XY {
    [x * 320. / 12., y * 200. / 9.]
}

pub(super) fn cells([x, y]: XY) -> Pt {
    [
        (x * 12. / 320.).round() as i32,
        (y * 9. / 200.).round() as i32,
    ]
}

pub(super) fn zone_size(key: &str, z: &crate::profile::Zone) -> XY {
    let [w, h] = studio::size(key).map(f32::from);
    [w * z.sx, h * z.sy]
}

pub(super) fn shapes(d: &Desk, v: &View) -> impl Iterator<Item = Shape> {
    let rope = d.key() == "govee";
    let areas = v
        .original_areas
        .as_ref()
        .filter(|_| rope)
        .map(|a| d.look.rope(a));
    let count = if rope {
        areas.as_ref().map_or(0, |a| a.len())
    } else {
        ZONES.len()
    };
    (0..count).filter_map(move |zone| {
        if let Some(segments) = &areas {
            let [x, y, w, h] = segments[zone].map(|n| n as f32);
            return Some(Shape {
                zone,
                center: project([x + w / 2., y + h / 2.]),
                size: project([w, h]),
                angle: 0.,
            });
        }
        let key = ZONES[zone].0;
        let p = v.original.as_deref()?;
        let z = d.look.zone(p, key).filter(|z| z.enabled)?;
        Some(Shape {
            zone,
            center: studio::center(&z, key),
            size: zone_size(key, &z),
            angle: z.degrees,
        })
    })
}

pub(super) fn selected(d: &Desk) -> usize {
    if d.key() == "govee" {
        d.segment
    } else {
        d.zone
    }
}

pub(super) fn current_zone(d: &Desk) -> usize {
    if d.studio.deselected {
        usize::MAX
    } else {
        selected(d)
    }
}

pub(super) fn hit(points: &[Shape], key: usize, p: Pt, r: Area, solo: bool) -> Option<Move> {
    let q = uv(p, r);
    let active = points.iter().find(|m| m.zone == key);
    if let Some(&shape) = active.filter(|m| m.handle(p, r)) {
        return Some(shape.grab(p, MoveKind::Resize));
    }
    let &shape = active.filter(|m| m.has(q)).or_else(|| {
        if solo {
            return None;
        }
        points
            .iter()
            .filter(|m| m.has(q))
            .min_by(|a, b| (a.size[0] * a.size[1]).total_cmp(&(b.size[0] * b.size[1])))
    })?;
    Some(shape.grab(p, MoveKind::Translate))
}

// Un segment au-delà du 32e reste sélectionnable sans allocation à chaque dessin.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Group([u64; crate::govee::MAX_SEGMENTS.div_ceil(64)]);

impl Group {
    pub(super) fn pc(self) -> u32 {
        self.0[0] as u32
    }
    pub(super) fn contains(self, i: usize) -> bool {
        self.0[i / 64] & (1 << (i % 64)) != 0
    }
    pub(super) fn insert(&mut self, i: usize) {
        self.0[i / 64] |= 1 << (i % 64);
    }
    pub(super) fn count_ones(self) -> u32 {
        self.0.into_iter().map(u64::count_ones).sum()
    }
    pub(super) fn first(self) -> Option<usize> {
        self.0
            .into_iter()
            .enumerate()
            .find(|(_, word)| *word != 0)
            .map(|(i, word)| i * 64 + word.trailing_zeros() as usize)
    }
}

pub(super) fn selected_set(d: &Desk) -> Group {
    if d.studio.deselected {
        Group::default()
    } else {
        let mut set = d.studio.group;
        set.insert(selected(d));
        set
    }
}

pub(super) fn primary(d: &mut Desk, zone: usize) {
    d.studio.deselected = false;
    if d.key() == "govee" {
        d.segment = zone
    } else {
        d.zone = zone
    }
    d.studio.point = 0;
}

pub(super) fn extend(d: &mut Desk, zone: usize) {
    let mut set = selected_set(d);
    set.0[zone / 64] ^= 1 << (zone % 64);
    d.studio.group = set;
    if set.contains(zone) {
        primary(d, zone)
    } else if let Some(first) = set.first() {
        primary(d, first)
    }
}

pub(super) fn selected_shapes(d: &Desk, v: &View) -> Vec<Shape> {
    let set = selected_set(d);
    shapes(d, v).filter(|s| set.contains(s.zone)).collect()
}
