//! Traitement en mémoire au format Screen Ambience HD.
use crate::{govee::Config, hardware, profile::Profile, usb};
use std::collections::BTreeMap;
pub type Color = [u8; 3];
pub type Frame = BTreeMap<String, Vec<Color>>;
pub const WIDTH: usize = 160;
pub const HEIGHT: usize = 100;
pub const PIXELS: usize = WIDTH * HEIGHT;

pub const FINE_PIXELS: usize = PIXELS * 4;

/// Rectangle non vide dans une grille. Les coordonnées importées peuvent atteindre usize::MAX.
pub(crate) fn fits_grid<T: Into<usize>>(rect: [T; 4], [cols, rows]: [usize; 2]) -> bool {
    let [x, y, w, h] = rect.map(Into::into);
    let fits = |start: usize, len, limit| {
        len > 0 && start.checked_add(len).is_some_and(|end| end <= limit)
    };
    fits(x, w, cols) && fits(y, h, rows)
}

/// The editor and LAN use this fixed-size view. LED point lookups stay in the original grid.
pub fn preview(input: &[Color]) -> Vec<Color> {
    if input.len() == PIXELS {
        return input.to_vec();
    }
    assert_eq!(input.len(), FINE_PIXELS);
    let mut out = vec![[0; 3]; PIXELS];
    for (y, dst) in out.as_chunks_mut::<WIDTH>().0.iter_mut().enumerate() {
        for (x, pixel) in dst.iter_mut().enumerate() {
            let base = 4 * WIDTH * y + 2 * x;
            let [a, b] = [base, base + WIDTH * 2];
            *pixel = std::array::from_fn(|k| {
                let sum = u16::from(input[a][k])
                    + u16::from(input[a + 1][k])
                    + u16::from(input[b][k])
                    + u16::from(input[b + 1][k]);
                ((sum + 2) / 4) as u8
            });
        }
    }
    out
}

mod picture;
pub use picture::Picture;

#[derive(Debug, Default)]
pub struct Layout {
    map: BTreeMap<String, Vec<[f32; 2]>>,
    power: u8,
}

pub fn average<'a>(pixels: impl ExactSizeIterator<Item = &'a Color>) -> Option<Color> {
    let n = pixels.len() as u64;
    if n == 0 {
        return None;
    }
    let mut sums = [0_u64; 3];
    for p in pixels {
        for (sum, &value) in sums.iter_mut().zip(p) {
            *sum += u64::from(value);
        }
    }
    Some(sums.map(|v| ((v + n / 2) / n) as u8))
}

pub fn dim(color: Color, brightness: u8) -> Color {
    color.map(|c| ((u16::from(c) * u16::from(brightness) + 50) / 100) as u8)
}

impl Layout {
    pub fn new(p: &Profile) -> Self {
        Self::oriented(p, &Default::default())
    }
    pub fn oriented(p: &Profile, mirrored: &std::collections::BTreeSet<String>) -> Self {
        let mut map = BTreeMap::new();
        let mut add = |name: &str, size: [u16; 2], points: Vec<[u16; 2]>| {
            if let Some(z) = p.zones.get(name).filter(|z| z.enabled) {
                map.insert(
                    name.to_string(),
                    points
                        .into_iter()
                        .map(|[x, y]| {
                            let u = if mirrored.contains(name) {
                                size[0].saturating_sub(x + 1)
                            } else {
                                x
                            };
                            z.sample([u, y], size)
                        })
                        .collect(),
                );
            }
        };
        for (device, _) in hardware::MODELS {
            for (n, &key) in hardware::keys(device).iter().enumerate() {
                // Le module ASRock lit [2,2] du canevas 3×3 pour l'unique sortie 12 V.
                if key == "board12v" {
                    add(key, [3, 3], vec![[2, 2]]);
                } else {
                    add(key, usb::size(device, n), usb::points(device, n));
                }
            }
        }
        for key in ["ram89", "ram91"] {
            add(key, [2, 10], (0..10).map(|i| [0, i]).collect());
        }
        add("gpu", [5, 2], vec![[2, 1], [4, 1], [3, 1], [3, 1]]);
        Self {
            map,
            power: p.brightness,
        }
    }
    pub fn frame(&self, pic: &Picture, rope: Option<&Config>, level: u8) -> Frame {
        self.routed(|_| Some(pic), rope, level)
    }
    pub fn routed<'a>(
        &self,
        source: impl Fn(&str) -> Option<&'a Picture>,
        rope: Option<&Config>,
        level: u8,
    ) -> Frame {
        let l = |v: u8| ((u16::from(v) * u16::from(level) + 50) / 100) as u8;
        let power = l(self.power);
        let mut frame: Frame = self
            .map
            .iter()
            .map(|(id, points)| {
                (
                    id.clone(),
                    match source(id) {
                        Some(pic) => points.iter().map(|&p| dim(pic.pixel(p), power)).collect(),
                        None => vec![[0; 3]; points.len()],
                    },
                )
            })
            .collect();
        if let Some(cfg) = rope {
            frame.insert(
                "govee".to_owned(),
                match source("govee") {
                    Some(pic) => cfg
                        .areas
                        .iter()
                        .map(|a| dim(pic.area(*a), l(cfg.brightness)))
                        .collect(),
                    None => vec![[0; 3]; cfg.areas.len()],
                },
            );
        }
        frame
    }
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
    ))]
    pub fn rgb_row(&self, key: &str, pic: &Picture, level: u8) -> Option<Vec<Color>> {
        let power = dim([self.power; 3], level)[0];
        Some(
            self.map
                .get(key)?
                .iter()
                .map(|&point| dim(pic.pixel(point), power))
                .collect(),
        )
    }

    pub fn points(&self, key: &str) -> &[[f32; 2]] {
        self.map.get(key).map_or(&[], Vec::as_slice)
    }
    pub fn count(&self) -> usize {
        self.map.values().map(Vec::len).sum()
    }
}
