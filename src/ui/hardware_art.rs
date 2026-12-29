//! Vues des appareils dessinées à résolution fixe. Le rééchantillonnage GDI
//! conserve les proportions et lisse les détails jusque dans les petites listes.
use super::*;

const EDGE: u32 = 0x8393a4;
const STEEL: u32 = 0x536171;
const CASE: u32 = 0x303944;
const DARK: u32 = 0x10151c;
const GAP: u32 = 0x05080d;
const BRASS: u32 = 0xd6a862;

pub(super) fn product(dc: HDC, [x, y, w, h]: Area, kind: usize, colors: [u32; 10]) {
    type Product = (i32, i32, fn(&mut Art));
    const PRODUCTS: [Product; 10] = [
        (480, 156, Art::keyboard),
        (460, 196, Art::pad),
        (204, 284, Art::base),
        (288, 222, Art::controller),
        (244, 304, Art::board),
        (460, 164, Art::strip),
        (450, 308, |art| {
            art.memory(88, 2);
            art.memory(22, 46);
            art.gpu(124)
        }),
        (366, 212, |art| {
            art.memory(34, 0);
            art.memory(0, 110)
        }),
        (450, 184, |art| art.gpu(0)),
        (332, 104, |art| art.memory(0, 0)),
    ];
    let Some(&(width, mut height, draw)) = PRODUCTS.get(kind) else {
        return;
    };
    if w <= 0 || h <= 0 {
        return;
    }
    let mut art = Art {
        width,
        pixels: vec![PANEL; (width * height) as usize],
        colors,
    };
    draw(&mut art);
    let dw = w.min(h * width / height).max(1);
    let dh = h.min(w * height / width).max(1);
    // À forte réduction, GDI seul fait scintiller les ailettes et les touches.
    // Filtre 2 × 2 en place jusqu’à atteindre le dernier palier de réduction.
    let target = scale(dw).max(1);
    while art.width >= 4 * target && height >= 2 {
        height /= 2;
        art.halve(height);
    }
    blit(
        dc,
        [x + (w - dw) / 2, y + (h - dh) / 2, dw, dh],
        &art.pixels,
        art.width,
        height,
    );
}

fn mix(a: u32, b: u32, t: i32) -> u32 {
    let t = t as u32;
    let blend = |m| (((a & m) * (256 - t) + (b & m) * t) >> 8) & m;
    blend(0xff00ff) | blend(0xff00)
}

struct Art {
    width: i32,
    pixels: Vec<u32>,
    colors: [u32; 10],
}

impl Art {
    fn halve(&mut self, height: i32) {
        let stride = self.width as usize;
        self.width /= 2;
        let mut dest = 0;
        for y in 0..height as usize {
            for x in 0..self.width as usize {
                let p = 2 * (y * stride + x);
                let pair = |i: usize| mix(self.pixels[i], self.pixels[i + 1], 128);
                self.pixels[dest] = mix(pair(p), pair(p + stride), 128);
                dest += 1;
            }
        }
        self.pixels.truncate(dest);
    }
    fn led(&self, x: i32, span: i32) -> u32 {
        let u = x.clamp(0, span) * 9 * 256 / span;
        let i = (u / 256) as usize;
        mix(self.colors[i], self.colors[(i + 1).min(9)], u % 256)
    }
    fn row(&mut self, x: i32, y: i32, w: i32) -> &mut [u32] {
        let start = (y * self.width + x) as usize;
        &mut self.pixels[start..start + w as usize]
    }
    fn plate(&mut self, [x, y, w, h]: Area, r: i32, top: u32, bottom: u32) {
        for i in 0..h {
            let d = (r - i - 1).max(r + i - h).max(0);
            let inset = if d == 0 {
                0
            } else {
                r - ((r * r - d * d) as f32).sqrt().round() as i32
            };
            self.row(x + inset, y + i, w - 2 * inset)
                .fill(mix(top, bottom, i * 256 / h));
        }
    }
    fn fill(&mut self, a: Area, c: u32) {
        self.plate(a, 0, c, c)
    }
    fn dot(&mut self, x: i32, y: i32, r: i32, c: u32) {
        self.plate([x - r, y - r, r * 2 + 1, r * 2 + 1], r, c, c);
    }
    fn bolt(&mut self, x: i32, y: i32) {
        self.dot(x, y, 5, GAP);
        self.dot(x, y, 4, EDGE);
        self.dot(x, y, 2, DARK);
    }
    fn bolts(&mut self, columns: &[i32], rows: &[i32]) {
        for &x in columns {
            for &y in rows {
                self.bolt(x, y)
            }
        }
    }
    fn bar(&mut self, [x, y, w, h]: Area) {
        for i in 0..w {
            let c = self.led(i, w - 1);
            self.fill([x + i, y, 1, h], c);
            self.fill([x + i, y, 1, 2], mix(c, INK, 82));
        }
    }
    fn keyboard(&mut self) {
        self.plate([0, 8, 480, 148], 8, EDGE, DARK);
        self.plate([3, 11, 474, 139], 6, CASE, GAP);
        self.plate([229, 0, 22, 10], 3, STEEL, DARK);
        for [x, y, w, h] in devices::keys([10, 17, 460, 120], "keyboard") {
            let y = if y > 37 { y + 5 } else { y };
            let c = self.led(x, 470);
            self.plate([x, y, w, h], 3, mix(STEEL, c, 90), c);
            self.plate([x + 1, y + 1, w - 2, h - 4], 3, CASE, DARK);
            let mark = match w {
                ..=19 => 6,
                20..=80 => 10,
                _ => 42,
            };
            self.fill([x + (w - mark) / 2, y + 5, mark, 4], mix(c, INK, 58));
        }
        self.plate([397, 18, 68, 17], 5, GAP, STEEL);
        for x in (401..462).step_by(4) {
            self.fill([x, 20, 2, 12], 0x74808c)
        }
        for x in [337, 348, 359] {
            self.dot(x, 86, 2, self.led(x, 460))
        }
    }
    fn pad(&mut self) {
        self.plate([1, 17, 458, 178], 26, EDGE, DARK);
        let c = self.colors[0];
        self.plate([3, 19, 454, 174], 24, c, c);
        self.plate([9, 25, 442, 162], 18, DARK, STEEL);
        self.plate([12, 28, 436, 156], 16, 0x373e47, 0x161b22);
        // Trame oblique du textile.
        for y in 33..179 {
            for x in (18 + y % 5..441).step_by(5) {
                let p = &mut self.row(x, y, 1)[0];
                *p = mix(*p, EDGE, 26);
            }
        }
        self.fill([39, 0, 9, 20], EDGE);
        self.fill([41, 0, 7, 20], DARK);
        self.plate([20, 12, 47, 36], 8, EDGE, GAP);
        self.plate([22, 14, 43, 31], 6, CASE, DARK);
        self.fill([30, 28, 27, 3], STEEL);
    }
    fn base(&mut self) {
        // Vue légèrement plongeante pour montrer le support et ses trois ports.
        for i in 0..105 {
            let x = 3 + (104 - i) * 28 / 104;
            let c = mix(STEEL, 0x202730, i * 2);
            self.row(x, 146 + i, 204 - x * 2).fill(c);
            for (side, led) in [(x, i), (197 - x, 410 - i)] {
                let accent = self.led(led, 410);
                self.row(side, 146 + i, 7).fill(accent);
            }
        }
        self.plate([2, 245, 200, 37], 7, STEEL, GAP);
        for i in 0..194 {
            self.fill([5 + i, 272, 1, 7], self.led(108 + i, 410));
        }
        for x in [29, 84, 139] {
            self.fill([x, 250, 36, 17], EDGE);
            self.fill([x + 2, 252, 32, 13], GAP);
            self.fill([x + 5, 254, 26, 4], 0x78a498);
        }
        self.plate([73, 8, 58, 174], 9, EDGE, GAP);
        self.plate([77, 11, 50, 166], 8, STEEL, CASE);
        self.plate([86, 13, 32, 159], 5, CASE, DARK);
        self.plate([26, 2, 152, 39], 10, EDGE, DARK);
        self.plate([29, 5, 146, 24], 7, STEEL, CASE);
        self.plate([39, 7, 126, 13], 5, DARK, GAP);
    }
    fn controller(&mut self) {
        self.plate([14, 10, 260, 208], 14, EDGE, GAP);
        self.plate([17, 13, 254, 198], 11, STEEL, DARK);
        self.plate([48, 16, 192, 191], 6, 0x434b55, 0x1c2229);
        self.bolts(&[65, 223], &[32, 190]);
        for x in [95, 158] {
            self.plate([x, 3, 36, 19], 4, EDGE, DARK);
            self.fill([x + 4, 7, 28, 9], GAP);
        }
        for i in 0..6 {
            let (x, led) = if i < 3 { (2, 47) } else { (244, 237) };
            let y = 35 + 58 * (i % 3);
            self.plate([x, y, 42, 40], 4, EDGE, DARK);
            self.fill([x + 3, y + 3, 36, 34], GAP);
            for j in [9, 17, 31] {
                self.fill([x + 10, y + j, 22, 3], BRASS)
            }
            self.fill([led, y + 5, 4, 30], self.led(i, 5));
        }
        self.stripes([94, 90], 7, 42, DARK);
    }
    fn stripes(&mut self, [x, y]: Pt, count: i32, height: i32, color: u32) {
        for i in 0..count {
            for j in 0..height {
                self.row(x + 12 * i + (height - 1 - j) / 2, y + j, 6)
                    .fill(color)
            }
        }
    }
    fn board(&mut self) {
        self.plate([4, 1, 239, 302], 5, STEEL, DARK);
        self.fill([6, 3, 235, 298], DARK);
        self.bolts(&[16, 147, 232], &[11, 147, 292]);
        for y in [20, 51, 78, 106] {
            self.plate([0, y, 32, 23], 1, EDGE, STEEL);
        }
        // Dissipateurs de l’étage d’alimentation et socket LGA.
        self.plate([21, 17, 38, 116], 3, 0x8a949f, CASE);
        self.plate([63, 12, 87, 21], 2, EDGE, CASE);
        for i in 0..6 {
            self.fill([25 + i * 5, 21, 2, 91], CASE);
            self.fill([72, 15 + i * 3, 72, 1], CASE);
            self.dot(68, 50 + i * 14, 5, EDGE);
            self.dot(79 + i * 13, 41, 4, EDGE);
        }
        self.plate([78, 50, 75, 87], 5, EDGE, STEEL);
        self.plate([81, 54, 68, 80], 3, GAP, CASE);
        self.fill([87, 60, 56, 68], 0xb1bdc7);
        self.plate([91, 64, 48, 60], 2, STEEL, DARK);
        self.fill([154, 60, 3, 76], 0xc4cbd6);
        for i in 0..4 {
            let x = 165 + i * 14;
            self.fill([x, 16, 10, 131], if i % 2 == 0 { STEEL } else { EDGE });
            self.fill([x + 3, 23, 4, 117], GAP);
            self.fill([x + 1, 71, 8, 4], STEEL);
        }
        for i in 0..12 {
            self.fill([224, 43 + i * 6, 13, 5], STEEL);
            for x in [226, 232] {
                self.fill([x, 44 + i * 6, 3, 3], GAP)
            }
        }
        for y in [162, 214, 263] {
            self.plate([21, y, 135, 12], 2, EDGE, STEEL);
            self.fill([24, y + 4, 128, 4], GAP);
            self.fill([46, y + 3, 4, 6], EDGE);
            self.fill([151, y - 2, 9, 16], EDGE);
        }
        for y in [182, 235] {
            self.plate([56, y, 95, 18], 2, STEEL, CASE);
            self.bolt(64, y + 9);
            for i in 0..4 {
                self.fill([80, y + 3 + i * 3, 63, 1], DARK)
            }
        }
        self.dot(191, 178, 21, GAP);
        self.dot(191, 178, 17, 0xb4bfcb);
        self.dot(191, 178, 14, EDGE);
        self.plate([166, 207, 55, 57], 4, EDGE, CASE);
        for i in 0..8 {
            self.fill([171, 212 + i * 6, 45, 3], CASE)
        }
        for i in 0..6 {
            self.dot(32, 186 + i * 13, 5, BRASS);
            self.fill([225, 191 + i * 13, 15, 10], STEEL);
        }
        for i in 0..4 {
            self.fill([43 + i * 46, 285, 30, 9], STEEL);
            self.fill([45 + i * 46, 286, 26, 4], self.led(i, 3));
        }
    }
    fn strip(&mut self) {
        let path = |x: i32| 82 + (57. * (x as f32 * 0.021).sin()) as i32;
        // La gaine translucide et le diffuseur suivent le même tracé.
        for r in [16, 13, 9, 5] {
            for x in 32..444 {
                let led = self.led(x - 32, 411);
                let c = match r {
                    16 => mix(EDGE, led, 85),
                    13 => mix(DARK, led, 140),
                    9 => led,
                    _ => mix(led, INK, 75),
                };
                self.dot(x, path(x), r, c);
            }
        }
        self.fill([0, 109, 27, 10], STEEL);
        self.plate([10, 100, 30, 28], 5, EDGE, DARK);
        for i in 0..3 {
            self.fill([15 + 6 * i, 104, 3, 20], CASE)
        }
    }
    fn contacts(&mut self, [x, y, w, h]: Area, count: i32, gap: i32) {
        for i in 0..count {
            if i != gap {
                self.fill([x + i * (w + 1), y, w, h], BRASS)
            }
        }
    }
    fn memory(&mut self, x: i32, y: i32) {
        self.contacts([x + 18, y + 86, 3, 12], 74, 33);
        self.plate([x + 5, y + 2, 320, 85], 8, EDGE, DARK);
        self.bar([x + 15, y + 4, 300, 16]);
        self.plate([x + 8, y + 22, 314, 62], 4, STEEL, DARK);
        for j in 0..52 {
            let inset = j / 2;
            self.row(x + 72 + inset, y + 27 + j, 186 - inset * 2)
                .fill(DARK);
            for i in 0..5 {
                let d = 14 + 10 * i + inset;
                self.row(x + d, y + 27 + j, 5).fill(CASE);
                self.row(x + 311 - d, y + 27 + j, 5).fill(CASE);
            }
        }
        self.plate([x + 111, y + 38, 108, 28], 2, STEEL, CASE);
        self.plate([x + 114, y + 41, 102, 22], 2, DARK, CASE);
        self.stripes([x + 146, y + 44], 3, 15, BRASS);
    }
    fn gpu(&mut self, y: i32) {
        self.fill([5, y + 1, 9, 181], EDGE);
        self.fill([0, y + 1, 28, 5], EDGE);
        self.contacts([37, y + 158, 4, 16], 34, 7);
        self.plate([14, y + 8, 433, 154], 18, EDGE, DARK);
        self.plate([17, y + 11, 427, 147], 15, CASE, GAP);
        self.bar([45, y + 10, 370, 8]);
        for i in 0..91 {
            self.fill([47 + i * 4, y + 136, 2, 18], STEEL);
        }
        // Les pales sont fixes et indépendantes des LED. Un seul calcul pour
        // toutes les vues de la carte, même pendant un effet animé.
        static ROTOR: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
        let rotor = ROTOR.get_or_init(|| {
            let mut pixels = vec![GAP; 123 * 123];
            for j in -61..=61 {
                for i in -61..=61 {
                    let d = i * i + j * j;
                    if !(360..=3721).contains(&d) {
                        continue;
                    }
                    let angle = (j as f32).atan2(i as f32);
                    let phase =
                        (angle * 9. / std::f32::consts::TAU + d as f32 * 0.00014).rem_euclid(1.);
                    if phase < 0.76 {
                        pixels[((j + 61) * 123 + i + 61) as usize] =
                            mix(0x718192, DARK, (phase * 330.) as i32);
                    }
                }
            }
            pixels
        });
        for x in [88, 230, 372] {
            let cy = y + 86;
            self.dot(x, cy, 68, STEEL);
            self.dot(x, cy, 65, GAP);
            for j in -61..=61 {
                let dx = ((3721 - j * j) as f32).sqrt() as i32;
                let start = ((j + 61) * 123 + 61 - dx) as usize;
                let row = self.row(x - dx, cy + j, 2 * dx + 1);
                row.copy_from_slice(&rotor[start..start + row.len()]);
            }
            self.plate([x - 22, cy - 22, 44, 44], 22, 0xbbcad7, CASE);
            self.plate([x - 18, cy - 18, 36, 36], 18, CASE, GAP);
            self.dot(x, cy, 6, EDGE);
        }
        self.bolts(&[27, 159, 301, 433], &[y + 29, y + 143]);
    }
}
