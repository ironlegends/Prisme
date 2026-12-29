//! Positions de l’aperçu calculées une seule fois, dans les deux sens de lecture.
use super::{Cursor, catalog::Zone};
use crate::{
    engine::{HEIGHT, WIDTH},
    lan::Mapping,
};
use std::sync::Arc;

pub(super) type Layout = Arc<[[usize; 2]]>;

pub(super) fn positions(kind: u32, zones: &[Zone], leds: usize) -> Option<Layout> {
    let path = match kind {
        5 | 18 if zones.iter().any(|z| z.kind == 2) => Mapping::Center,
        3 | 4
            if zones.iter().filter(|z| z.leds > 0).count() > 1
                && zones.iter().all(|z| z.kind == 1 && z.matrix.is_empty()) =>
        {
            if kind == 3 {
                Mapping::Perimeter
            } else {
                Mapping::Center
            }
        }
        _ => return None,
    };
    let mut points = Vec::with_capacity(leds);
    for z in zones {
        if !(z.min..=z.max).contains(&z.leds)
            || z.leds > leds - points.len()
            || z.kind > 2
            || (z.kind != 2 && !z.matrix.is_empty())
        {
            return None;
        }
        let start = points.len();
        points.extend(
            (0..z.leds).map(|i| [path.index(i, z.leds), path.index(z.leds - i - 1, z.leds)]),
        );
        if z.kind == 2 {
            grid(&mut points[start..], z.matrix)?;
        }
    }
    (points.len() == leds).then(|| points.into())
}

fn grid(points: &mut [[usize; 2]], matrix: &[u8]) -> Option<()> {
    let mut c = Cursor(matrix);
    let h = c.u32().ok()? as usize;
    let w = c.u32().ok()? as usize;
    if !(1..=WIDTH).contains(&w) || !(1..=HEIGHT).contains(&h) || c.0.len() != w * h * 4 {
        return None;
    }
    // Une grande touche peut occuper plusieurs cases. Les emplacements sans
    // position (logo, touches absentes de cette disposition) gardent la ligne centrale.
    let mut centers = vec![[0usize; 3]; points.len()];
    for i in 0..w * h {
        let slot = c.u32().ok()?;
        if slot != u32::MAX {
            let [x, y, n] = centers.get_mut(slot as usize)?;
            *x += 2 * (i % w) + 1;
            *y += 2 * (i / w) + 1;
            *n += 1;
        }
    }
    let mut placed = false;
    for (point, [x, y, n]) in points.iter_mut().zip(centers) {
        if n > 0 {
            let row = (y * HEIGHT / (2 * n * h)) * WIDTH;
            let col = x * WIDTH / (2 * n * w);
            *point = [row + col, row + WIDTH - 1 - col];
            placed = true;
        }
    }
    placed.then_some(())
}

#[test]
fn grid_centers_wide_keys_and_rejects_invalid_cells() {
    let mut point = [[0; 2]];
    let bytes = |cells: [u32; 4]| cells.map(u32::to_le_bytes).concat();
    for cells in [
        [1, 2, 0, 2],
        [u32::MAX, 1, 0, 0],
        [1, 2, u32::MAX, u32::MAX],
        [2, 2, 0, 0],
    ] {
        assert!(grid(&mut point, &bytes(cells)).is_none());
    }
    grid(&mut point, &bytes([1, 2, 0, 0])).unwrap();
    assert_eq!(point[0], [50 * WIDTH + 80, 50 * WIDTH + 79]);
}
