//! The screen filter uses a separate channel accumulator for each pixel.
use super::{Color, FINE_PIXELS, HEIGHT, PIXELS, WIDTH};
use crate::hd;

pub struct Picture {
    width: usize,
    height: usize,
    blur: u8,
    smoothed: Vec<[f32; 3]>,
    blurred: Vec<Color>,
    canvas: Vec<Color>,
    scratch: Vec<Color>,
    columns: Vec<[u32; 3]>,
    halo: usize,
    smoothing: u8,
    radii: [usize; 3],
    ready: bool,
}

impl Picture {
    pub fn new(smoothing: u8, blur: u8) -> Self {
        Self::sized(smoothing, blur, 1)
    }
    fn sized(smoothing: u8, blur: u8, scale: usize) -> Self {
        let (w, h) = (WIDTH * scale, HEIGHT * scale);
        // Trois moyennes glissantes dont les variances s'additionnent.
        let sigma = blur as f32 * scale as f32;
        let low = (((4.0 * sigma * sigma + 1.).sqrt().floor() as usize).max(1) - 1) / 2;
        let width = (low * 2 + 1) as f32;
        let n = ((3. * (width * width + 4. * width + 3.) - 12. * sigma * sigma) / (4. * width + 4.))
            .round() as usize;
        // À 4 px, le bord et la transition observés dans l’aperçu HD
        // correspondent mieux aux trois noyaux de largeur 7, 9 et 9.
        let radii = if blur == 4 && scale == 1 {
            [3, 4, 4]
        } else {
            std::array::from_fn(|i| if i < n { low } else { low + 1 })
        };
        let halo = radii.iter().sum::<usize>();
        let count = if halo == 0 {
            0
        } else {
            (w + 2 * halo) * (h + 2 * halo)
        };
        Self {
            width: w,
            height: h,
            blur,
            smoothed: vec![[0.; 3]; if smoothing > 0 { w * h } else { 0 }],
            blurred: vec![[0; 3]; w * h],
            canvas: vec![[0; 3]; count],
            scratch: vec![[0; 3]; count],
            columns: vec![[0; 3]; if halo > 0 { w + 2 * halo } else { 0 }],
            halo,
            smoothing,
            radii,
            ready: false,
        }
    }
    pub fn update(&mut self, input: &[Color]) {
        self.update_with(input, |state, pitch, radius| {
            blur_horizontal(&state.canvas, &mut state.scratch, radius, pitch);
            blur_vertical(
                &state.scratch,
                &mut state.canvas,
                radius,
                &mut state.columns,
            );
        })
    }
    fn update_with(&mut self, input: &[Color], mut pass: impl FnMut(&mut Self, usize, usize)) {
        if input.len() != self.blurred.len() {
            let scale = match input.len() {
                PIXELS => 1,
                FINE_PIXELS => 2,
                _ => panic!("Invalid picture size"),
            };
            *self = Self::sized(self.smoothing, self.blur, scale);
        }
        if self.smoothing == 0 {
            self.blurred.copy_from_slice(input);
        }
        for ((dst, acc), raw) in self.blurred.iter_mut().zip(&mut self.smoothed).zip(input) {
            for c in 0..3 {
                let v = if self.ready {
                    hd::blend(acc[c] as f64, raw[c] as f64, self.smoothing as f64)
                } else {
                    raw[c] as f64
                };
                acc[c] = v as f32;
                dst[c] = v.round_ties_even() as u8;
            }
        }
        self.ready = true;
        let halo = self.halo;
        if halo == 0 {
            return;
        }
        let pitch = self.width + 2 * halo;
        // Le flou porte sur une image étendue de noir transparent. Recadrer
        // après chaque passe assombrirait trop le pourtour.
        self.canvas.fill([0; 3]);
        for (y, row) in self.blurred.chunks_exact(self.width).enumerate() {
            let first = (y + halo) * pitch + halo;
            self.canvas[first..first + self.width].copy_from_slice(row);
        }
        for radius in self.radii {
            if radius > 0 {
                pass(self, pitch, radius);
            }
        }
        for (y, row) in self.blurred.chunks_exact_mut(self.width).enumerate() {
            let first = (y + halo) * pitch + halo;
            row.copy_from_slice(&self.canvas[first..first + self.width]);
        }
    }
    pub fn pixels(&self) -> &[Color] {
        &self.blurred
    }
    pub fn pixel(&self, [u, v]: [f32; 2]) -> Color {
        let x = (u * self.width as f32 - 0.5).clamp(0., (self.width - 1) as f32);
        let y = (v * self.height as f32 - 0.5).clamp(0., (self.height - 1) as f32);
        let (i, j) = (x as usize, y as usize);
        let row = |r: usize, k: usize| {
            let offset = r * self.width;
            let a = self.blurred[offset + i][k] as f32;
            let b = self.blurred[offset + (i + 1).min(self.width - 1)][k] as f32;
            a + (b - a) * x.fract()
        };
        std::array::from_fn(|k| {
            (row(j, k) * (1. - y.fract()) + row((j + 1).min(self.height - 1), k) * y.fract())
                .round() as u8
        })
    }
    pub fn area(&self, [x, y, w, h]: [usize; 4]) -> Color {
        let (l, r) = (x * self.width / 12, (x + w) * self.width / 12);
        let (t, b) = (y * self.height / 9, (y + h) * self.height / 9);
        let count = ((b - t) * (r - l)) as u32;
        let mut sums = [0u32; 3];
        for j in t..b {
            for p in &self.blurred[j * self.width + l..j * self.width + r] {
                for c in 0..3 {
                    sums[c] += p[c] as u32;
                }
            }
        }
        sums.map(|s| ((s + count / 2) / count) as u8)
    }
}

/// For a width W, round (sum + W/2) / W with the upward reciprocal.
/// Even for the largest u8 blur at 2x, W <= 1021. The error stays
/// below 261000 / 2^32, smaller than one possible fractional step (1/W).
/// Boundary values that divide evenly remain on the correct side.
#[derive(Clone, Copy)]
struct Mean {
    half: u32,
    reciprocal: u64,
}
impl Mean {
    fn of_radius(r: usize) -> Self {
        let half = r as u32;
        Self {
            half,
            reciprocal: (1u64 << 32).div_ceil(u64::from(half) * 2 + 1),
        }
    }
    fn byte(self, sum: u32) -> u8 {
        ((u64::from(sum + self.half) * self.reciprocal) >> 32) as u8
    }
}

fn blur_vertical(src: &[Color], dest: &mut [Color], r: usize, sums: &mut [[u32; 3]]) {
    let mean = Mean::of_radius(r);
    let width = sums.len();
    let rows = src.len() / width;
    let line = |i: usize| &src[i * width..(i + 1) * width];
    for (sum, c) in sums.iter_mut().zip(line(0)) {
        *sum = c.map(|v| u32::from(v) * (r as u32 + 1));
    }
    for y in 1..=r {
        for (sum, c) in sums.iter_mut().zip(line(y)) {
            for i in 0..3 {
                sum[i] += u32::from(c[i]);
            }
        }
    }
    // Walk entire contiguous rows even on the vertical pass.
    for (y, row) in dest.chunks_exact_mut(width).enumerate() {
        let leaving = line(y.saturating_sub(r));
        let entering = line((y + r + 1).min(rows - 1));
        for (((dst, sum), a), b) in row.iter_mut().zip(&mut *sums).zip(leaving).zip(entering) {
            *dst = sum.map(|v| mean.byte(v));
            for i in 0..3 {
                sum[i] = sum[i] + u32::from(b[i]) - u32::from(a[i]);
            }
        }
    }
}

fn blur_horizontal(src: &[Color], dest: &mut [Color], r: usize, width: usize) {
    let mean = Mean::of_radius(r);
    for (row, out) in src.chunks_exact(width).zip(dest.chunks_exact_mut(width)) {
        let mut total = row[0].map(|v| u32::from(v) * (r as u32 + 1));
        for c in &row[1..=r] {
            for i in 0..3 {
                total[i] += u32::from(c[i]);
            }
        }
        for (x, dst) in out.iter_mut().enumerate() {
            *dst = total.map(|v| mean.byte(v));
            let a = row[x.saturating_sub(r)];
            let b = row[(x + r + 1).min(width - 1)];
            for i in 0..3 {
                total[i] = total[i] + u32::from(b[i]) - u32::from(a[i]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::preview;
    use super::*;
    #[test]
    fn integer_kernel_is_exact_for_every_sum_and_supported_radius() {
        for r in 0..=40 {
            let mean = Mean::of_radius(r);
            let samples = 2 * r as u32 + 1;
            for sum in 0..=255 * samples {
                assert_eq!(
                    u32::from(mean.byte(sum)),
                    (sum + r as u32) / samples,
                    "r={r} sum={sum}"
                );
            }
        }
    }
    #[test]
    fn clamped_kernel_matches_independent_two_dimensional_reference_at_edges() {
        let (width, height) = (17, 19);
        let raw = (0..width * height)
            .map(|i| [i as u8, (i * 83) as u8, (i * 11) as u8])
            .collect::<Vec<_>>();
        for r in 1..=7 {
            let mut x = vec![[0u8; 3]; raw.len()];
            let mut y = x.clone();
            blur_horizontal(&raw, &mut x, r, width);
            blur_vertical(&x, &mut y, r, &mut vec![[0; 3]; width]);
            let average = |sum: usize| ((sum + r) / (2 * r + 1)) as u8;
            for j in 0..height {
                for i in 0..width {
                    let reference = std::array::from_fn(|k| {
                        average(
                            (0..=2 * r)
                                .map(|v| {
                                    let row = (j + v).saturating_sub(r).min(height - 1);
                                    average(
                                        (0..=2 * r)
                                            .map(|u| {
                                                let col = (i + u).saturating_sub(r).min(width - 1);
                                                usize::from(raw[row * width + col][k])
                                            })
                                            .sum(),
                                    ) as usize
                                })
                                .sum(),
                        )
                    });
                    assert_eq!(y[j * width + i], reference, "{i},{j} radius {r}");
                }
            }
        }
    }
    #[test]
    fn fine_samples_resolve_adjacent_points_and_reset_on_size_change() {
        let mut p = Picture::new(70, 0);
        let data: Vec<Color> = (0..PIXELS * 4)
            .map(|i| {
                if i.is_multiple_of(2) {
                    [255, 0, 0]
                } else {
                    [0, 0, 255]
                }
            })
            .collect();
        p.update(&data);
        assert_eq!(p.pixel([0.5 / 320., 0.5]), [255, 0, 0]);
        assert_eq!(p.pixel([1.5 / 320., 0.5]), [0, 0, 255]);
        assert_eq!(p.area([0, 0, 12, 9]), [128, 0, 128]);
        assert_eq!(preview(p.pixels()), vec![[128, 0, 128]; PIXELS]);
        p.update(&vec![[55; 3]; PIXELS]);
        assert_eq!(p.pixels(), vec![[55; 3]; PIXELS]);
    }

    #[test]
    fn fine_blur_is_symmetric_and_uses_the_same_physical_span() {
        let mut p = Picture::new(0, 4);
        p.update(&vec![[208; 3]; PIXELS * 4]);
        assert_eq!(p.pixel([0., 0.]), p.pixel([1., 1.]));
        assert_eq!(p.pixel([0.5, 0.5]), [208; 3]);
        assert!(p.pixel([0., 0.])[0] < 90);
    }
    #[test]
    fn picture_without_blur_stays_uniform_at_edges_and_smooths() {
        let mut p = Picture::new(50, 0);
        let mut x = vec![[255, 0, 55]; 16000];
        p.update(&x);
        assert_eq!(p.pixel([0., 0.]), [255, 0, 55]);
        x.fill([0, 0, 55]);
        p.update(&x);
        assert_eq!(p.pixel([1., 1.]), [128, 0, 55]);
        p.update(&x);
        assert_eq!(p.pixel([0.5, 0.5]), [64, 0, 55]);
    }
    #[test]
    fn hd_blur_fades_into_the_transparent_border_only_once() {
        let mut p = Picture::new(0, 4);
        p.update(&vec![[191, 174, 159]; PIXELS]);
        // Profil relevé sur un aplat de référence au milieu du bord gauche.
        for (x, red) in [104u8, 120, 136, 151, 161, 171, 178, 184]
            .into_iter()
            .enumerate()
        {
            let r = p.blurred[50 * WIDTH + x][0];
            assert!(r.abs_diff(red) <= 3, "x={x}, canal rouge {r}, cible {red}");
            assert_eq!(r, p.blurred[50 * WIDTH + WIDTH - 1 - x][0]);
        }
        assert_eq!(p.pixel([0.5, 0.5]), [191, 174, 159]);
        assert!(p.pixel([0., 0.])[0].abs_diff(56) <= 3);
    }
    #[test]
    fn repeated_blur_has_no_pixels_from_a_previous_frame() {
        for blur in [1, 4, 5, 20] {
            let mut p = Picture::new(0, blur);
            p.update(&vec![[240; 3]; PIXELS]);
            p.update(&vec![[0; 3]; PIXELS]);
            assert!(p.blurred.iter().all(|v| *v == [0; 3]));
        }
    }
    #[test]
    fn orientation_and_area_means() {
        let mut p = Picture::new(0, 0);
        let mut x = vec![[0; 3]; 16000];
        for (i, v) in x.iter_mut().enumerate() {
            *v = [
                if i % 160 < 80 { 255 } else { 0 },
                if i >= 8000 { 255 } else { 0 },
                0,
            ];
        }
        p.update(&x);
        assert_eq!(p.area([0, 0, 6, 4]), [255, 0, 0]);
        assert_eq!(p.area([10, 8, 2, 1]), [0, 255, 0]);
        assert_eq!(p.area([0, 0, 12, 9]), [128, 128, 0]);
    }
}

#[cfg(test)]
mod benchmark;
