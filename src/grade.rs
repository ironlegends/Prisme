//! Transformations locales du canevas. L’image brute reste disponible pour la détection de jeu.
use crate::engine::{Color, HEIGHT, PIXELS, WIDTH};
use crate::studio::Tint;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Grade {
    pub crop: [u8; 4],
    pub bars: bool,
    pub mirror: bool,
    pub flip: bool,
    pub contrast: u8,
    pub gamma: u16,
    pub black: u8,
    pub exposure: u8,
    #[serde(skip_serializing_if = "no_boost")]
    pub boost: i16,
    pub tint: Tint,
}
fn no_boost(value: &i16) -> bool {
    *value == 0
}
impl Default for Grade {
    fn default() -> Self {
        Self {
            crop: [0, 0, 100, 100],
            bars: false,
            mirror: false,
            flip: false,
            contrast: 100,
            gamma: 100,
            black: 0,
            exposure: 100,
            boost: 0,
            tint: Tint::default(),
        }
    }
}
fn dark(c: Color) -> bool {
    c.into_iter().all(|k| k <= 9)
}
fn margins(size: usize, black: impl Fn(usize) -> bool) -> usize {
    let n = (0..=size / 4)
        .take_while(|&i| black(i) && black(size - 1 - i))
        .count();
    if (2..=size / 4).contains(&n) { n } else { 0 }
}
impl Grade {
    pub fn valid(self) -> bool {
        crate::engine::fits_grid(self.crop, [100, 100])
            && self.contrast <= 200
            && (30..=300).contains(&self.gamma)
            && self.black <= 80
            && self.exposure <= 200
            && (-100..=100).contains(&self.boost)
            && self.tint.valid()
    }
    pub fn neutral(self) -> bool {
        self == Self::default()
    }
    pub fn process(self, src: &[Color], dest: &mut [Color]) {
        assert_eq!(src.len(), dest.len());
        match src.len() {
            PIXELS => self.process_canvas::<WIDTH, HEIGHT>(src, dest),
            64_000 => self.process_canvas::<320, 200>(src, dest),
            _ => panic!("Dimensions de canevas non prises en charge."),
        }
    }
    fn process_canvas<const W: usize, const H: usize>(self, src: &[Color], dest: &mut [Color]) {
        if self.neutral() {
            dest.copy_from_slice(src);
            return;
        }
        let [x, y, w, h] = self.crop.map(usize::from);
        let left = x * W / 100;
        let top = y * H / 100;
        let width = (x + w) * W / 100 - left;
        let height = (y + h) * H / 100 - top;
        let (dx, dy) = if self.bars && src.iter().step_by(11).any(|&p| !dark(p)) {
            let at = |i, j| src[(top + j) * W + left + i];
            let dx = margins(width, |i| {
                (0..height).filter(|&j| !dark(at(i, j))).count() <= height / 50
            });
            let dy = margins(height, |j| {
                (0..width).filter(|&i| !dark(at(i, j))).count() <= width / 50
            });
            (dx, dy)
        } else {
            (0, 0)
        };
        let rows: [usize; H] = std::array::from_fn(|i| {
            let j = if self.flip { H - 1 - i } else { i };
            (top + dy + j * (height - 1 - 2 * dy) / (H - 1)) * W
        });
        let columns: [usize; W] = std::array::from_fn(|i| {
            let j = if self.mirror { W - 1 - i } else { i };
            left + dx + j * (width - 1 - 2 * dx) / (W - 1)
        });
        // Une table par image évite une puissance flottante par canal et par pixel.
        let table: [u8; 256] = std::array::from_fn(|i| {
            let norm =
                ((i as f32 / 255. - 0.5) * f32::from(self.contrast) / 100. + 0.5).clamp(0., 1.);
            let adjusted = if self.gamma != 100 {
                norm.powf(100. / f32::from(self.gamma))
            } else {
                norm
            };
            (adjusted * 255. * f32::from(self.exposure) / 100.).round() as u8
        });
        let tint = self.tint != Tint::default();
        let boost = f32::from(self.boost) / 100.;
        for (row, offset) in dest.as_chunks_mut::<W>().0.iter_mut().zip(rows) {
            for (to, &index) in row.iter_mut().zip(&columns) {
                let c = src[offset + index];
                let color = if c.into_iter().all(|k| k <= self.black) {
                    [0; 3]
                } else {
                    c.map(|k| table[k as usize])
                };
                let color = if tint {
                    self.tint.correct(color)
                } else {
                    color
                };
                *to = if self.boost == 0 {
                    color
                } else {
                    vibrance(color, boost)
                };
            }
        }
    }
}
// Amplification locale. Le rapport min/max diminue avec la saturation HSV.
// Garder la valeur maximale protège la luminosité et les gris restent neutres.
fn vibrance(color: Color, boost: f32) -> Color {
    let [r, g, b] = color;
    let high = r.max(g).max(b);
    let low = r.min(g).min(b);
    if low == high || low == 0 {
        return color;
    }
    let gain = boost * f32::from(low) / f32::from(high);
    color.map(|c| (f32::from(c) - f32::from(high - c) * gain).round() as u8)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pattern() -> Vec<Color> {
        (0..PIXELS)
            .map(|i| [(i % WIDTH) as u8, (i / WIDTH) as u8, 255])
            .collect()
    }
    #[test]
    fn identity_and_repeated_edit_keep_original_pixels() {
        let original = pattern();
        let mut out = vec![[0; 3]; PIXELS];
        let mut g = Grade::default();
        assert!(g.valid() && g.neutral());
        g.process(&original, &mut out);
        assert_eq!(out, original);
        g.mirror = true;
        g.flip = true;
        g.process(&original, &mut out);
        assert_eq!(out[0], original[PIXELS - 1]);
        assert_eq!(out[PIXELS - 1], original[0]);
        g.process(&original, &mut out);
        assert_eq!(original, pattern());
        assert_eq!(out[0], original[PIXELS - 1]);
    }
    #[test]
    fn bars_require_two_dark_sides_and_preserve_dark_frames() {
        let mut source = pattern();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                if !(9..91).contains(&y) || !(12..148).contains(&x) {
                    source[y * WIDTH + x] = [2; 3];
                }
            }
        }
        let g = Grade {
            bars: true,
            ..Grade::default()
        };
        let mut out = source.clone();
        g.process(&source, &mut out);
        assert_eq!(out[0], [12, 9, 255]);
        assert_eq!(out[PIXELS - 1], [147, 90, 255]);
        for x in 0..WIDTH {
            source[(HEIGHT - 1) * WIDTH + x] = [255; 3];
        }
        g.process(&source, &mut out);
        assert_eq!(out[WIDTH / 2], [2; 3]);
        source.fill([3; 3]);
        source[0] = [1; 3];
        g.process(&source, &mut out);
        assert_eq!(out, source);
    }
    #[test]
    fn crop_tone_and_invalid_import() {
        let src = pattern();
        let mut out = src.clone();
        let mut g = Grade {
            crop: [50, 50, 50, 50],
            ..Grade::default()
        };
        g.process(&src, &mut out);
        assert_eq!(out[0], [80, 50, 255]);
        assert_eq!(out[PIXELS - 1], [159, 99, 255]);
        g.tint.saturation = 0;
        g.process(&src, &mut out);
        assert_eq!(out[0], [255; 3]);
        g.tint = Tint::default();
        g.gamma = 200;
        g.process(&src, &mut out);
        assert!(out[0][0] > 80 && out[0][2] == 255);
        g.black = 12;
        g.process(&vec![[4, 12, 10]; PIXELS], &mut out);
        assert_eq!(out[0], [0; 3]);
        assert!(g.valid());
        g.crop = [99, 5, 2, 1];
        assert!(!g.valid());
        g.crop = [0, 0, 100, 100];
        g.gamma = 0;
        assert!(!g.valid());
        assert!(serde_json::from_str::<Grade>(r#"{"command":"start"}"#).is_err());
    }
    #[test]
    fn signal_import_grade_preserves_the_full_resolution_of_both_canvases() {
        for (w, h) in [(160, 100), (320, 200)] {
            let src = (0..w * h)
                .map(|p| [(p % w % 256) as u8, (p / w) as u8, 255])
                .collect::<Vec<Color>>();
            let mut out = vec![[0; 3]; w * h];
            Grade::default().process(&src, &mut out);
            assert_eq!(out, src);
            let grade = Grade {
                crop: [50, 0, 50, 100],
                mirror: true,
                flip: true,
                ..Grade::default()
            };
            grade.process(&src, &mut out);
            assert_eq!(out[0], src[w * h - 1]);
            assert_eq!(out[w * h - 1], src[w / 2]);
            let mut framed = src.clone();
            for y in 0..h {
                if !(h / 10..h - h / 10).contains(&y) {
                    framed[y * w..(y + 1) * w].fill([0; 3]);
                }
            }
            Grade {
                bars: true,
                ..Grade::default()
            }
            .process(&framed, &mut out);
            assert_eq!(out[0], src[w * (h / 10)]);
            assert_eq!(out[w * h - 1], src[w * (h - h / 10) - 1]);
        }
    }
    #[test]
    fn signal_import_vibrance_protects_neutrals_and_saturated_colors() {
        let old: Grade = serde_json::from_str("{}").unwrap();
        assert!(old.neutral());
        assert!(serde_json::to_value(old).unwrap().get("boost").is_none());
        let mut pixels = vec![[0; 3]; PIXELS];
        pixels[..5].copy_from_slice(&[[105, 96, 91], [90; 3], [255, 0, 0], [0; 3], [255; 3]]);
        for amount in [100, -100, 101, -101] {
            let grade: Grade = serde_json::from_value(serde_json::json!({"boost":amount})).unwrap();
            assert_eq!(grade.valid(), (-100..=100).contains(&amount));
            if !grade.valid() {
                continue;
            }
            let mut output = pixels.clone();
            grade.process(&pixels, &mut output);
            assert_eq!(output[1..5], pixels[1..5]);
            let spread = output[0][0] - output[0][2];
            assert!(if amount > 0 { spread > 14 } else { spread < 14 });
        }
    }
}
