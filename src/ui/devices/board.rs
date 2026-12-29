//! Canevas du plan, avec une seule géométrie détaillée et des étiquettes manipulables.
use super::*;

struct Tag {
    shape: Shape,
    area: Area,
    title: String,
}
fn overlaps([x, y, w, h]: Area, [l, t, u, v]: Area) -> bool {
    x + w + 3 > l && l + u + 3 > x && y + h + 3 > t && t + v + 3 > y
}
fn free_label(
    [x, y, w, h]: Area,
    [start, preferred, width, height]: Area,
    output: &[Tag],
) -> Option<Area> {
    let mut best = None::<(i32, Area)>;
    // Chercher la place libre la plus proche. Plusieurs canaux peuvent partager une pose.
    for n in 0..=h / (height + 4) + 2 {
        for dir in [-1, 1] {
            let py = (preferred + dir * n * (height + 4)).clamp(y + 2, y + h - height - 2);
            for offset in [0, -1, 1, -2, 2] {
                let px = (start + offset * (width + 6)).clamp(x + 2, x + w - width - 2);
                let candidate = [px, py, width, height];
                let cost = (py - preferred).abs() + (px - start).abs();
                if best.is_none_or(|(old, _)| old > cost)
                    && !output.iter().any(|t| overlaps(t.area, candidate))
                {
                    best = Some((cost, candidate));
                }
            }
        }
        if best.is_some_and(|(cost, _)| cost <= (n + 1) * (height + 4)) {
            break;
        }
    }
    best.map(|(_, area)| area)
}

fn tags(all: &[Shape], current: usize, rope: bool, a: Area) -> Vec<Tag> {
    let [x, y, w, _] = a;
    let mut output: Vec<Tag> = Vec::new();
    let mut seen = 0u32;
    // Pour les grands profils, annoter la page active des boutons. Les autres
    // rectangles restent visibles et sélectionnables, même s’ils se superposent.
    let page = if rope && all.len() > 10 {
        let start = if current < all.len() {
            current / 10 * 10
        } else {
            0
        };
        &all[start..(start + 10).min(all.len())]
    } else {
        all
    };
    let mut sorted = page.to_vec();
    sorted.sort_by_key(|m| m.zone != current);
    for m in sorted {
        if !rope && seen & (1 << m.zone) != 0 {
            continue;
        }
        let [cx, cy] = m.map([0.5, 0.5], a);
        let height = 24;
        let (title, width, start, preferred) = if rope {
            ((m.zone + 1).to_string(), 50, cx - 25, cy - height / 2)
        } else {
            let mut title = ZONES[m.zone].1.to_string();
            let channels = placement::channels(m.zone);
            let mut count = 0;
            for other in all {
                if channels.contains(&other.zone)
                    && m.zone != other.zone
                    && (0..2).all(|i| {
                        (m.center[i] - other.center[i]).abs() < 1.5
                            && (m.size[i] - other.size[i]).abs() < 1.
                    })
                    && (m.angle - other.angle).abs() < 0.2
                {
                    seen |= 1 << other.zone;
                    count += 1;
                }
            }
            if count > 0 {
                title.push_str(&format!("  +{count}"));
            }
            let corners = m.corners(a);
            let top = corners.iter().map(|p| p[1]).min().unwrap_or(y);
            let width = (title.chars().count() as i32 * 7 + 35).min(w - 8);
            let start = if m.zone == current && all.len() == 1 {
                corners.iter().map(|p| p[0]).min().unwrap_or(x)
            } else {
                cx - width / 2
            };
            (title, width, start, top - height - 3)
        };
        let preferred = [start, preferred, width, height];
        if let Some(area) = free_label(a, preferred, &output) {
            output.push(Tag {
                area,
                shape: m,
                title,
            });
        }
    }
    output
}

pub(super) fn pick(all: &[Shape], current: usize, rope: bool, a: Area, p: Pt) -> Option<Shape> {
    tags(all, current, rope, a)
        .into_iter()
        .find(|t| inside(t.area, p))
        .map(|t| t.shape)
}

fn light(c: u32, strength: u32, base: u32) -> u32 {
    let channel = |n: u32| {
        ((((c >> n) & 255) * strength + ((base >> n) & 255) * (100 - strength)) / 100) << n
    };
    channel(0) | channel(8) | channel(16)
}
fn keyboard(dc: HDC, m: Shape, a: Area, d: &Desk, v: &View) {
    let mirror = d.look.mirrored.contains("keyboard");
    let reverse = d.look.paint.reversed("keyboard");
    let cells = keys([0, 0, 1150, 300], "keyboard");
    let titles = legends::current();
    for (i, &[x, y, w, h]) in cells.iter().enumerate() {
        let x = if mirror { 1150 - x - w } else { x };
        let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
            .map(|[x, y]| m.map([x as f32 / 1150., y as f32 / 300.], a));
        let c = color(v, "keyboard", sample_index(i, cells.len(), reverse));
        let ink = light(c, 60, 0x63758a);
        let edge = light(c, 46, 0x263541);
        if corners[0][1] == corners[1][1] && corners[0][0] == corners[3][0] {
            let [x, y] = corners[0];
            let [r, b] = corners[2];
            let area = [
                x.min(r),
                y.min(b),
                (r - x).abs().max(1),
                (b - y).abs().max(1),
            ];
            if area[2].min(area[3]) <= 6 {
                block(dc, area, ink);
                continue;
            }
            frame(dc, area, 4, ink, edge);
            if area[3] >= 14
                && let Some(name) = titles.get(i)
            {
                let size = (area[3] - 4).clamp(9, 12);
                key_label(dc, area, name, size, 600, INK);
            }
        } else {
            let p = corners.map(|[x, y]| POINT {
                x: scale(x),
                y: scale(y),
            });
            // SAFETY: pinceau et stylo restaurés avant libération, quatre points locaux.
            unsafe {
                let brush = CreateSolidBrush(design::color(ink));
                let pen = CreatePen(PS_SOLID, 1, design::color(edge));
                let old_brush = SelectObject(dc, brush);
                let old_pen = SelectObject(dc, pen);
                Polygon(dc, p.as_ptr(), 4);
                SelectObject(dc, old_brush);
                SelectObject(dc, old_pen);
                DeleteObject(pen);
                DeleteObject(brush);
            }
        }
    }
}
fn pixels(dc: HDC, a: Area, m: Shape, d: &Desk, v: &View) {
    if m.zone == 0 {
        return keyboard(dc, m, a, d, v);
    }
    let [x, y, w, h] = a;
    let key = ZONES[m.zone].0;
    let points = v.layout.points(key);
    let reversed = d.look.paint.reversed(key);
    let size = studio::size(key);
    let cw = m.size[0] * w as f32 / (320. * size[0] as f32);
    let ch = m.size[1] * h as f32 / (200. * size[1] as f32);
    let dim = (cw.min(ch).round() as i32 - 2).clamp(5, if points.len() > 20 { 24 } else { 32 });
    for (i, &[u, b]) in points.iter().enumerate() {
        let px = x + (u * w as f32).round() as i32;
        let py = y + (b * h as f32).round() as i32;
        let c = color(v, key, sample_index(i, points.len(), reversed));
        frame(
            dc,
            [px - dim / 2, py - dim / 2, dim, dim],
            dim.min(12) / 2,
            c,
            light(c, 52, 0xd1eefe),
        );
    }
}
pub(super) fn spin(m: Shape, a: Area) -> Option<Pt> {
    let [x, y, w, h] = a;
    let [cx, cy] = m.map([0.5, 0.5], a);
    for anchor in [[0.5, 0.], [0.5, 1.], [1., 0.5], [0., 0.5]] {
        let [u, t] = m.map(anchor, a);
        let (dx, dy) = ((u - cx) as f32, (t - cy) as f32);
        let len = dx.hypot(dy).max(1.);
        let pt = [
            u + (dx * 42. / len).round() as i32,
            t + (dy * 42. / len).round() as i32,
        ];
        if inside([x + 13, y + 13, w - 26, h - 26], pt) {
            return Some(pt);
        }
    }
    None
}
pub(super) fn angle(m: Shape, a: Area, start: Pt, at: Pt) -> f32 {
    let bearing = |p| {
        let [x, y] = uv(p, a);
        (y - m.center[1]).atan2(x - m.center[0])
    };
    (m.angle + (bearing(at) - bearing(start)).to_degrees())
        .round()
        .rem_euclid(360.)
}

pub fn hot_channel(d: &Desk, v: &View, a: Area, p: Pt) -> Option<usize> {
    if !inside(a, p) {
        return None;
    }
    let shapes = placement::shown(d, v);
    let current = current_zone(d);
    pick(&shapes, current, d.zone == 16, a, p)
        .map(|shape| shape.zone)
        .or_else(|| hit(&shapes, current, p, a, false).map(|m| m.shape.zone))
}

pub fn board(dc: HDC, a: Area, d: &Desk, v: &View) {
    let [x, y, w, h] = a;
    let rope = d.zone == 16;
    let shapes = placement::shown(d, v);
    let current = current_zone(d);
    let list_id = native::keyboard_hint().or_else(|| {
        let track = TRACK.get();
        // SAFETY: TRACK is set on this thread for a visible child of this window.
        (!track.is_null()).then(|| unsafe { GetDlgCtrlID(track) } as u32)
    });
    let from_list = list_id.and_then(|id| placement::linked_zone(d, id));
    let over = d.studio.layout_hover.or(from_list);
    // Where two strips coincide, put the explicitly hovered channel name first.
    let labels = tags(&shapes, from_list.unwrap_or(current), rope, a);
    let group = selected_set(d);
    let Some(_clip) = round_clip(dc, a, 20) else {
        return;
    };
    live(dc, a, v);
    if d.studio.grid {
        // Même pas que l’aimant. Les repères ne recouvrent jamais un écran hors du canevas.
        let grid = d.preferences.grid().filter(|_| !rope);
        let (cols, rows, stride, ink) = match grid {
            Some(pitch) => (320, 200, usize::from(pitch.max(1)), 0x262f38),
            None => (12, 9, 1, LINE),
        };
        let ticks = |start: i32, length: i32, count: i32| {
            let rounding = if grid.is_some() { count / 2 } else { 0 };
            (stride as i32..count)
                .step_by(stride)
                .map(move |i| start + (length * i + rounding) / count)
        };
        for u in ticks(x, w, cols) {
            line(dc, [u, y], [u, y + h], 1, ink);
        }
        for v in ticks(y, h, rows) {
            line(dc, [x, v], [x + w, v], 1, ink);
        }
    }
    let state = |zone| (over == Some(zone), group.contains(zone));
    let active = shapes.iter().find(|m| m.zone == current).copied();
    for m in shapes.iter().filter(|m| m.zone != current) {
        let (hovered, grouped) = state(m.zone);
        if rope || (grouped && group.count_ones() <= 3) || hovered {
            let (weight, edge) = if grouped {
                (2, SKY)
            } else if hovered {
                (2, INK)
            } else {
                (1, CONTROL_LINE)
            };
            pages::outline(dc, m.corners(a), weight, edge);
        }
    }
    if let Some(m) = active {
        let edges = m.corners(a);
        if !rope {
            pixels(dc, a, m, d, v);
        }
        pages::outline(dc, edges, 3, BG);
        pages::outline(dc, edges, 1, ACCENT);
    }
    for t in &labels {
        let z = t.shape.zone;
        let (hovered, grouped) = state(z);
        let (fill, edge, weight) = match (z == current, hovered, grouped) {
            (true, _, _) => (BOX, ACCENT, 650),
            (_, true, _) => (RAIL, INK, 500),
            (_, _, true) => (RAIL, SKY, 500),
            _ => (RAIL, CONTROL_LINE, 500),
        };
        let (key, i) = if rope {
            (
                "govee",
                sample_index(z, shapes.len(), d.look.paint.reversed("govee")),
            )
        } else {
            (ZONES[z].0, 0)
        };
        let [l, top, width, height] = t.area;
        frame(dc, t.area, 6, fill, edge);
        frame(dc, [l + 7, top + 7, 10, 10], 4, color(v, key, i), SOFT);
        let area = [l + 22, top, width - 24, height];
        label(dc, &t.title, area, 13, weight, INK);
    }
    if let Some(m) = active {
        for [u, t] in m.corners(a) {
            if !(x - 2..=x + w + 2).contains(&u) || !(y - 2..=y + h + 2).contains(&t) {
                continue;
            }
            let left = (u - 5).clamp(x, x + w - 10);
            let top = (t - 5).clamp(y, y + h - 10);
            frame(dc, [left, top, 10, 10], 2, INK, BG);
        }
        if !rope && let Some([u, t]) = spin(m, a) {
            let knob = [u - 12, t - 12, 24, 24];
            frame(dc, knob, 12, BOX, ACCENT);
            icon(dc, "\u{E7AD}", knob, 14, INK);
        }
    } else {
        let msg = match (placement::visible(d), d.studio.deselected) {
            (0, _) => "Choisis un appareil dans la liste pour l’afficher.",
            (_, false) => "Zone absente du profil.",
            _ => return,
        };
        let box_area = [x + w / 2 - 166, y + h / 2 - 19, 332, 38];
        rounded(dc, box_area, 8, RAIL);
        mid(dc, msg, box_area, 14, 550, INK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_strips_and_memory_have_distinct_draggable_labels() {
        let all = (0..16)
            .map(|zone| Shape {
                center: [160., 100.],
                size: [272., 7.],
                angle: 0.,
                zone,
            })
            .collect::<Vec<_>>();
        for a in [[12, 44, 420, 261], [212, 44, 916, 573]] {
            let labels = tags(&all, 6, false, a);
            assert_eq!(labels.len(), 7);
            assert_eq!(labels[0].shape.zone, 6);
            assert!(labels[0].title.contains("+5"));
            for (i, tag) in labels.iter().enumerate() {
                let [x, y, w, h] = tag.area;
                assert!(inside(a, [x, y]) && inside(a, [x + w - 1, y + h - 1]));
                assert!(labels[..i].iter().all(|t| !overlaps(t.area, tag.area)));
                assert_eq!(
                    pick(&all, 6, false, a, [x + 1, y + 2]).unwrap().zone,
                    tag.shape.zone
                );
            }
        }
    }
    #[test]
    fn rotation_is_relative_to_the_grab_point() {
        let a = [20, 20, 640, 400];
        let m = Shape {
            center: [160., 100.],
            size: [100., 20.],
            angle: 0.,
            zone: 0,
        };
        let knob = spin(m, a).unwrap();
        assert_eq!(angle(m, a, knob, knob), 0.);
        assert_eq!(angle(m, a, knob, [430, 220]), 90.);
        assert_eq!(angle(m, a, knob, [210, 220]), 270.);
    }
}
