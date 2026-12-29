//! Motifs animés originaux. Les deux couleurs et la vitesse proviennent du profil local.
use crate::{engine::Color, studio::mix};
use std::f32::consts::TAU;

// Une entrée associe l’identité enregistrée, le titre et les deux encres de départ.
// L’ordre, les types et les noms des variantes restent stables dans les profils enregistrés.
macro_rules! catalogue {
    ($kind:ident, $vis:vis $list:ident, $count:literal $(, $series:ident($pattern:path))*;
     $($id:ident, $name:literal, $a:literal, $b:literal;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub enum $kind {
            $($id,)+
            $($series($pattern),)*
        }

        $vis const $list: [$kind; $count] = [$($kind::$id,)+];

        impl $kind {
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$id => $name,)+
                    $(Self::$series(pattern) => pattern.name(),)*
                }
            }

            pub fn palette(self) -> [Color; 2] {
                match self {
                    $(Self::$id => [$crate::art::rgb($a), $crate::art::rgb($b)],)+
                    $(Self::$series(pattern) => pattern.palette(),)*
                }
            }
        }
    };
}
pub(crate) use catalogue;

pub(crate) const fn rgb(hex: u32) -> Color {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
}

catalogue! {
    Art, FIRST, 59,
    Landscape(crate::scapes::Pattern),
    Geometry(crate::geometry::Pattern),
    Atelier(crate::atelier::Pattern);

    Plasma, "Plasma", 0xff529f, 0x894dff;
    Orbit, "Orbite", 0xffc36b, 0x4786ff;
    Ribbon, "Rubans", 0x32e7cc, 0xa086ff;
    SeaGlass, "Verre de mer", 0x288997, 0x74f7bb;
    Vortex, "Vortex", 0xe82483, 0x4d44fe;
    Dusk, "Crépuscule", 0x4d2871, 0xff925a;
    Arches, "Arches", 0xffbb3e, 0xff5e77;
    Tartan, "Tartan", 0x4475fc, 0xf25e98;
    Comet, "Comète", 0x60eaff, 0xb3fc98;
    Mist, "Brume", 0x6477ba, 0xc5a3ff;
    Pulse, "Pouls", 0xff4263, 0xffe08a;
    Scanner, "Scanner", 0x23f4d1, 0x547dff;
    Rain, "Pluie digitale", 0x2bdd8f, 0xb8ff64;
    Honey, "Alvéoles", 0xff8907, 0xffe76b;
    Sonar, "Sonar", 0x10b87b, 0x4bfff4;
    Veil, "Voile polaire", 0x24cce7, 0x9cffbf;
    Current, "Courant", 0x25a3ea, 0x463fff;
    Interference, "Interférences", 0xff9083, 0x5b6cff;
    Lantern, "Lanternes", 0xff6e35, 0xffe793;
    Checkers, "Damier", 0xfc6282, 0x3866ee;
    Tunnel, "Tunnel", 0x1be5ab, 0x7a4cff;
    Tide, "Écume", 0x005e7e, 0x7df5ef;
    Disco, "Piste de danse", 0xf847af, 0x42f4f4;
    Rays, "Rayons", 0xfff696, 0xfe6d58;
    Nodes, "Réseau", 0x45ef77, 0x2194c7;
    Dna, "Double hélice", 0x52cdf7, 0xbf72fb;
    Ripple, "Goutte", 0x2268df, 0x58fff6;
    Kaleido, "Kaléidoscope", 0xa635ff, 0xfaba42;
    Caustics, "Reflets", 0x2b75e9, 0x5ffbd0;
    Bands, "Bandes obliques", 0xd64269, 0xffb647;
    Eclipse, "Éclipse", 0xff8050, 0xffdb70;
    Skyline, "Ville nocturne", 0x5681ff, 0xffac5c;
    Peaks, "Massifs", 0x7b54cc, 0xffb68c;
    Sunset, "Soleil rétro", 0xff397b, 0xffe058;
    Speedway, "Autoroute", 0x594fe8, 0x35ffe6;
    Saturn, "Saturne", 0xff9f6d, 0x7eafff;
    MoonPhases, "Lunaison", 0x5166bd, 0xfff0cb;
    Fireflies, "Lucioles", 0x0b9b79, 0xedff69;
    Bubbles, "Bulles", 0x1366d9, 0x76fff6;
    Lava, "Lampe à lave", 0xc72277, 0xffb435;
    Flame, "Brasier", 0xef3e16, 0xfff280;
    Topography, "Relief", 0x218675, 0xf1ed86;
    Woodgrain, "Veines du bois", 0xa9482e, 0xffc574;
    Sandglass, "Sablier", 0x56acce, 0xffda72;
    Lotus, "Lotus", 0xdb358c, 0xffc3db;
    Butterfly, "Papillon", 0x6543fa, 0x3df7ec;
    Peacock, "Paon", 0x08b996, 0x4942ee;
    Pinwheel, "Moulinet", 0xff6454, 0xffdc8b;
    Gyroscope, "Gyroscope", 0x3ae6f5, 0xfc76bc;
    Pendulum, "Balanciers", 0x9177ff, 0xffb872;
    Lissajous, "Lissajous", 0x65f6ec, 0xfe62a6;
    Equalizer, "Égaliseur", 0x36d1ac, 0xf7ff6c;
    Piano, "Clavier", 0x9180fb, 0xffe5bc;
    Marquee, "Marquise", 0xf5346d, 0xffe69a;
    Truchet, "Pavage de Truchet", 0x4e90ff, 0xfcaa77;
    Weave, "Tressage", 0xff8791, 0x74d1dd;
    Cubes, "Isométrie", 0x7783ff, 0xf99365;
    Halftone, "Demi-teinte", 0xed4271, 0xffe279;
    Fold, "Origami", 0x1d8ac5, 0x97f6bc;
}

// Indices persistants des favoris et des raccourcis. Ajouter une série à la fin.
const COUNT: usize =
    FIRST.len() + crate::scapes::ALL.len() + crate::geometry::ALL.len() + crate::atelier::ALL.len();
pub const STYLES: [Art; COUNT] = {
    let mut list = [Art::Plasma; COUNT];
    let mut i = 0;
    while i < FIRST.len() {
        list[i] = FIRST[i];
        i += 1;
    }
    let start = i;
    while i - start < crate::scapes::ALL.len() {
        list[i] = Art::Landscape(crate::scapes::ALL[i - start]);
        i += 1;
    }
    let start = i;
    while i - start < crate::geometry::ALL.len() {
        list[i] = Art::Geometry(crate::geometry::ALL[i - start]);
        i += 1;
    }
    let start = i;
    while i - start < crate::atelier::ALL.len() {
        list[i] = Art::Atelier(crate::atelier::ALL[i - start]);
        i += 1;
    }
    list
};

fn pulse(v: f32) -> f32 {
    0.5 + v.sin() * 0.5
}
fn band(x: f32) -> f32 {
    (1. - x.abs()).max(0.).powi(2)
}
fn noise(x: f32, y: f32) -> f32 {
    ((x * 127.1 + y * 311.7).sin() * 2304.3).rem_euclid(1.)
}
fn fract(x: f32) -> f32 {
    x.rem_euclid(1.)
}
// Transition douce autour d’un contour de distance signée négative à l’intérieur.
fn fill(d: f32, width: f32) -> f32 {
    let p = (0.5 - d / width).clamp(0., 1.);
    p * p * (3. - 2. * p)
}
pub(crate) fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}
pub(crate) fn wave(p: f32) -> f32 {
    0.5 + 0.5 * p.sin()
}
pub(crate) fn turn(x: f32, y: f32, angle: f32) -> (f32, f32) {
    let (s, c) = angle.sin_cos();
    (x * c - y * s, x * s + y * c)
}
pub(crate) fn glow(d: f32, width: f32) -> f32 {
    (1. - d.abs() / width).max(0.).powi(2)
}
impl Art {
    pub fn color(self, x: f32, y: f32, t: f32, a: Color, b: Color) -> Color {
        let (u, v) = ((x - 0.5) * 1.6, y - 0.5);
        let r = (u * u + v * v).sqrt();
        let angle = || v.atan2(u);
        let (h, k) = match self {
            Self::Landscape(pattern) => return pattern.color(x, y, t, a, b),
            Self::Geometry(pattern) => return pattern.color(x, y, t, a, b),
            Self::Atelier(pattern) => return pattern.color(x, y, t, a, b),
            Self::Plasma => {
                let p =
                    ((9. * u + t).sin() + (9. * v - 1.13 * t).sin() + (12. * r - 0.83 * t).cos())
                        / 3.;
                (0.5 + p * 0.5, 0.34 + 0.66 * pulse(5. * p + t))
            }
            Self::Orbit => {
                let body = |a: f32, rad: f32| {
                    band(
                        ((u - a.cos() * rad).powi(2) + (v - a.sin() * rad * 0.6).powi(2)).sqrt()
                            * 3.9,
                    )
                };
                let (i, j) = (body(t, 0.43), body(-t * 1.3, 0.64));
                (j / (i + j + 0.01), 0.08 + i + j)
            }
            Self::Ribbon => {
                let p = (t + u * 5.).sin() * 0.21;
                let q = (t * 1.3 - u * 4.).cos() * 0.24;
                let (i, j) = (band((v - p) * 5.), band((v - q) * 8.));
                (j / (i + j + 0.01), 0.06 + i + j)
            }
            Self::SeaGlass => {
                let p = (13. * u + (v * 6. + t).cos()).cos() + (v * 17. - t * 0.73).sin();
                (
                    pulse(p * 2. + t * 0.4),
                    0.2 + 0.8 * (p * 2.6).sin().abs().sqrt(),
                )
            }
            Self::Vortex => (
                pulse(3. * angle() + r * 16. - t * 1.5),
                0.13 + 0.87 * pulse(6. * angle() + r * 32. - t * 3.),
            ),
            Self::Dusk => {
                let horizon = 0.32 - 0.28 * (1.5 * t).sin();
                let sun = band(((v - horizon).powi(2) + u * u).sqrt() * 2.4);
                (1. - y + sun, 0.16 + 0.38 * (1. - v) + sun)
            }
            Self::Arches => {
                let d = ((fract(2. * x + t * 0.12) - 0.5).powi(2) + (y - 0.85).powi(2)).sqrt();
                (pulse(d * 7. - t), 0.1 + 0.9 * pulse(29. * d + t).powi(3))
            }
            Self::Tartan => {
                let i = pulse((x * 7. + 0.14 * t) * TAU).powi(4);
                let j = pulse((y * 5. - 0.19 * t) * TAU).powi(6);
                (i / (i + j + 0.05), 0.14 + 0.7 * (i + j))
            }
            Self::Comet => {
                let d = fract(t * 0.16 - x + 0.15 * y);
                (
                    d * 2.,
                    0.04 + band((v + 0.19 * (8. * x - t * 1.7).cos()) * 3.5) * (1. - d).powi(5),
                )
            }
            Self::Mist => {
                let d = (4. * u + (v * 6. + t).sin()).cos()
                    + (v * 5. - t).sin()
                    + (r * 9. - 1.23 * t).cos();
                (pulse(d), 0.18 + 0.78 * pulse(1.7 * d + 0.3 * t))
            }
            Self::Pulse => {
                let q = fract(t * 0.26 - x);
                let j = band((q - 0.13) * 6.);
                let d = band((v - 0.28 * (q * 55.).sin() * j) * 9.);
                (j + q, d * (1. - q) + 0.06)
            }
            Self::Scanner => {
                let pos = pulse(t * 1.6);
                (pos, 0.08 + 0.95 * band((x - pos) * 3.8))
            }
            Self::Rain => {
                let n = noise((x * 23.).floor(), 7.);
                let d = fract(t * (0.32 + n * 0.28) + n - y);
                (
                    n,
                    0.04 + (1. - d).powi(5) * (0.6 + 0.4 * band((fract(x * 23.) - 0.5) * 1.8)),
                )
            }
            Self::Honey => {
                let row = (y * 8.).floor();
                let col = x * 12. + 0.5 * row;
                let d = (fract(col) - 0.5).abs() + 0.54 * (fract(y * 8.) - 0.5).abs();
                let n = noise(col.floor(), row);
                (n, 0.08 + pulse(t * 1.8 + TAU * n) * band((d - 0.44) * 4.))
            }
            Self::Sonar => {
                let ray = fract((t * 1.25 - angle()) / TAU);
                (
                    r,
                    0.08 + 0.84 * (1. - ray).powi(6) + 0.22 * pulse(58. * r).powi(9),
                )
            }
            Self::Veil => {
                let d = v + 0.25 * (t * 0.65 + u * 4.2).cos() + 0.06 * (u * 12. - t).sin();
                (
                    pulse(u * 4. + t),
                    0.1 + band(d * 2.1) * (0.75 + 0.25 * (u * 73. + t).cos()),
                )
            }
            Self::Current => {
                let d = (u * 3. + (v * 9. - t).sin()).cos();
                (
                    pulse(t + u * 4. - v * 3.),
                    0.04 + 0.96 * pulse(2.1 * d + v * 12. + t).powi(2),
                )
            }
            Self::Interference => {
                let p = (((u - 0.41).powi(2) + v * v).sqrt() * 33. - 2. * t).sin();
                let q = (((u + 0.41).powi(2) + v * v).sqrt() * 33. - 2.5 * t).sin();
                ((1. + p) * 0.5, 0.13 + 0.87 * ((p + q) * 0.5).abs())
            }
            Self::Lantern => {
                let n = noise((x * 8.).floor(), 1.);
                let a = fract(t * (0.08 + n * 0.17) + y + n);
                let d = ((fract(x * 8.) - 0.5).powi(2) + ((a - 0.5) * 5.).powi(2)).sqrt();
                (n, 0.07 + band(1.8 * d))
            }
            Self::Checkers => {
                let q = ((x * 9. + t * 0.75).floor() + (y * 6. - t * 0.6).floor()).rem_euclid(2.);
                (q, 0.5 + 0.46 * pulse(5. * u - 4. * v + t))
            }
            Self::Tunnel => {
                let d = u.abs().max(v.abs());
                (
                    pulse(d * 10. + t),
                    0.09 + 0.9 * pulse(6. * (d + 0.04).ln() - t * 2.1).powi(4),
                )
            }
            Self::Tide => {
                let p = t * 0.6 + u * 3.8;
                let d = v - 0.15 * p.cos() - 0.1 * (u * 8. - t).cos();
                (
                    0.5 + d,
                    0.21 + 0.62 * y + 0.45 * band((d + (p * 9.).sin() * 0.02) * 6.),
                )
            }
            Self::Disco => {
                let (i, j) = (x * 15., y * 9.);
                let n = noise(i.floor(), j.floor());
                let edge = ((fract(i) - 0.5).abs().max((fract(j) - 0.5).abs()) - 0.41).max(0.);
                (
                    n,
                    (0.12 + 0.85 * pulse(t * 2.45 + TAU * n)) * band(8. * edge),
                )
            }
            Self::Rays => (
                pulse(10. * angle() + t),
                0.1 + pulse(15. * angle() - t * 1.7).powi(2) * (1. - r * 0.65),
            ),
            Self::Nodes => {
                let (i, j) = (x * 11., y * 7.);
                let c = band((fract(i) - 0.5) * 2.) * band((fract(j) - 0.5) * 2.);
                let d = 0.19 * (band((fract(i) - 0.5) * 14.) + band((fract(j) - 0.5) * 14.));
                (
                    pulse(8. * x + t),
                    0.05 + (c + d) * (0.48 + 0.58 * pulse(i + j + t * 1.9)),
                )
            }
            Self::Dna => {
                let p = 0.25 * (x * 11. - 1.6 * t).cos();
                let (i, j) = (band((p - v) * 10.), band((p + v) * 10.));
                let cross = if v.abs() < p.abs() {
                    0.26 * band((fract(x * 29.) - 0.5) * 4.)
                } else {
                    0.
                };
                (0.5 + 0.5 * (j - i), 0.05 + i + j + cross)
            }
            Self::Ripple => {
                let d = fract(1.45 * r - 0.48 * t);
                (pulse(r * 8. + t), 0.09 + (1. - d).powi(3) * (1. - 0.65 * r))
            }
            Self::Kaleido => {
                let d = (angle() * 5. + 0.34 * t).cos() * r;
                (
                    pulse(12. * d + t),
                    0.1 + 0.9 * pulse(16. * d - 10. * r - t).powi(2),
                )
            }
            Self::Caustics => {
                let p = (13. * u + (y * 5. + t).sin()).sin() + (11. * y + (u * 6. - t).cos()).cos();
                (pulse(y * 4. - u * 3. + t), 0.24 + 0.75 * band(p * 1.85))
            }
            Self::Bands => {
                let d = fract(3. * x + 1.8 * y - 0.26 * t);
                (d, 0.13 + 0.85 * (1. - (2. * d - 1.).abs()).sqrt())
            }
            Self::Eclipse => {
                let p = ((u - 0.5 * (0.68 * t).cos()).powi(2) + v * v).sqrt();
                (
                    pulse(angle() + t),
                    0.06 + band((r - 0.32) * 5.) * (7. * (p - 0.21)).clamp(0., 1.),
                )
            }
            Self::Skyline => {
                let col = (x * 13.).floor();
                let roof = 0.16 + 0.54 * noise(col, 9.);
                let wall = fill(roof - y, 0.018);
                let (i, j) = (x * 39., y * 15.);
                let pane = fill(
                    (fract(i) - 0.5).abs().max((fract(j) - 0.5).abs()) - 0.29,
                    0.15,
                );
                let light = pane * pulse(0.8 * t + TAU * noise(i.floor(), j.floor())).powi(2);
                (
                    wall * light,
                    (1. - wall) * (0.13 + y) + wall * (0.065 + light),
                )
            }
            Self::Peaks => {
                let ridge = |p: f32| (fract(p) - 0.5).abs() * 0.48 + 0.05 * (p * 14.).sin();
                let far = y - 0.15 - ridge(x * 2.5 + 0.028 * t);
                let mid = y - 0.39 - ridge(x * 1.7 + 0.055 * t + 0.32);
                let near = y - 0.64 - ridge(x * 2.1 + 0.09 * t);
                let depth = fill(-far, 0.02) + fill(-mid, 0.02) + fill(-near, 0.02);
                (
                    0.65 + y - depth * 0.46,
                    0.6 + 0.55 * y - 0.32 * depth + 0.22 * band(far * 10.),
                )
            }
            Self::Sunset => {
                let u = u - 0.16 * (t * 0.49).cos();
                let h = v + 0.105 + 0.065 * (t * 0.72).sin();
                let disc = fill(length(u, h) - 0.345, 0.02);
                let stripe = fill((fract(11. * y) - 0.5).abs() - 0.42 + 0.75 * h, 0.12);
                let sea = fill(0.19 - v, 0.016);
                let reflection =
                    band((u + 0.06 * (v * 80. + t).sin()) * 2.1) * pulse(v * 73. - t * 2.);
                (
                    0.39 - 1.7 * h + sea * reflection,
                    0.08 + (1. - sea) * (disc * stripe + 0.28 * band(1.4 * r)) + sea * reflection,
                )
            }
            Self::Speedway => {
                let z = (v + 0.32).max(0.);
                let bend = u - 0.16 * (t * 0.55 - z * 3.).sin() * (1. - z);
                let lane = bend.abs() / (z + 0.055);
                let dash = pulse(5. * (z + 0.055).ln() - t * 2.);
                let lines = band((lane - 0.94) * 5.) + dash * band((lane - 0.33) * 7.);
                (
                    lane.min(1.) * fill(-z + 0.035, 0.07),
                    0.07 + 0.42 * band((v + 0.32) * 3.8)
                        + fill(-z + 0.035, 0.07) * (lines + 0.2 * fill(lane - 1., 0.13)),
                )
            }
            Self::Saturn => {
                let (s, c) = (0.32 + 0.13 * (0.58 * t).sin()).sin_cos();
                let (p, q) = (c * u - s * v, s * u + c * v);
                let ring = length(p, 4.1 * q);
                let planet = fill(r - 0.268, 0.018);
                let rings = (band((ring - 0.51) * 6.) + 0.6 * band((ring - 0.65) * 15.))
                    * (1. - planet * fill(q, 0.02));
                let surface = planet * (0.62 - 0.85 * u - 0.7 * v + 0.11 * (q * 40. - t).sin());
                (rings / (rings + surface + 0.01), 0.05 + surface + rings)
            }
            Self::MoonPhases => {
                let i = x * 5.;
                let p = (fract(i) - 0.5) * 2.3;
                let q = (v - 0.11 * ((i.floor() - 2.) * 1.4).cos()) * 7.2;
                let z = (1. - p * p - q * q).max(0.).sqrt();
                let (s, c) = (0.63 * t + i.floor() * TAU / 5.).sin_cos();
                let lit = fill(-p * s - z * c, 0.23);
                let moon = fill(length(p, q) - 1., 0.12);
                (
                    moon * lit,
                    0.08 + 0.18 * band(length(p, q) * 0.87) + moon * (0.14 + 0.65 * lit),
                )
            }
            Self::Fireflies => {
                let (i, j) = (x * 6., y * 3.);
                let n = noise(i.floor(), j.floor()) * TAU;
                let d = length(
                    fract(i) - 0.5 + 0.21 * (n + t).sin(),
                    fract(j) - 0.5 + 0.23 * (n * 3. - t * 0.73).sin(),
                );
                let glow = pulse(1.4 * t + n) * (band(d * 2.) + fill(d - 0.064, 0.066));
                (
                    glow * 2.,
                    0.07 + 0.27 * pulse(7. * u + 4. * v - t * 0.4) * y + glow,
                )
            }
            Self::Bubbles => {
                let i = x * 7.;
                let n = noise(i.floor(), 4.);
                let j = y * 2.5 + t * (0.18 + 0.2 * n) + n;
                let p = fract(i) - 0.5 + 0.09 * (j * 4. + t).sin();
                let q = (fract(j) - 0.5) * 1.75;
                let radius = 0.18 + 0.19 * noise(i.floor(), j.floor());
                let edge = length(p, q) - radius;
                let glint = band(length(p + radius * 0.4, q + radius * 0.5) * 6.);
                (
                    (0.48 - q) * fill(edge, 0.18) + glint,
                    0.1 + 0.2 * (1. - y) + 0.68 * band(edge * 8.) + glint,
                )
            }
            Self::Lava => {
                let mut field = 0.;
                for n in [0., 1.8, 3.9, 5.1] {
                    let dx = u - 0.53 * (n + t * 0.49).sin();
                    let dy = v - 0.39 * (n * 4. + t * 0.83).cos();
                    field += 0.023 / (0.007 + dx * dx + dy * dy);
                }
                let inside = fill(0.79 - field, 0.15);
                (
                    inside * 0.54 + 0.42 * y,
                    0.1 + 0.38 * field.min(1.3) + inside * 0.36,
                )
            }
            Self::Flame => {
                let flow = 0.38 * (v * 6. + t * 1.2).sin() + 0.22 * (v * 12. + t * 1.7).sin();
                let heat =
                    y - 0.48 + 0.21 * (13. * u + flow).sin() + 0.09 * (u * 28. - t + flow).cos()
                        - u.abs() * 0.22;
                (
                    2.2 * heat,
                    0.05 + 0.62 * fill(-heat, 0.24) + 0.33 * fill(0.25 - heat, 0.12),
                )
            }
            Self::Topography => {
                let z = 0.24 * (u * 5. + t * 0.37).sin()
                    + 0.17 * (v * 7. - t * 0.44).cos()
                    + 0.12 * (u * 8. - v * 4. + t * 0.25).sin();
                let terrace = (z * 9.).floor() / 9.;
                (
                    0.5 + terrace,
                    0.41 + 0.54 * terrace + 0.49 * band((fract(z * 9.) - 0.5) * 3.),
                )
            }
            Self::Woodgrain => {
                let p = u - 0.29 * (t * 0.42).sin();
                let q = v + 0.07 * (u * 5. - t * 0.4).sin();
                let knot = length(p * 0.36, q);
                let grain = 52. * knot + 0.65 * (13. * u + 18. * v).sin();
                (
                    pulse(grain),
                    0.34 + 0.52 * pulse(grain + 0.9) + 0.14 * pulse(grain * 2. + t),
                )
            }
            Self::Sandglass => {
                let (s, c) = (TAU * 0.5 * fill((t * 0.61).cos(), 0.58)).sin_cos();
                let (p, q) = (c * u - s * v, s * u + c * v);
                let d = (p.abs() - 0.72 * q.abs() - 0.024).max(q.abs() - 0.405);
                let level = 0.22 + 0.16 * (t * 0.61).sin() * c;
                let sand = if q < 0. {
                    fill(-q - level, 0.022)
                } else {
                    fill(level + 0.36 * p.abs() - q, 0.022)
                };
                let stream = band(p * 23.) * (0.6 + 0.4 * pulse(q * 33. - t * 2.));
                let grains = fill(d + 0.022, 0.025) * sand.max(stream);
                let glow = band(r * 3.8) * pulse(t * 1.4);
                (
                    grains + glow,
                    0.075 + grains * 0.88 + 0.87 * band(d * 19.) + 0.35 * glow,
                )
            }
            Self::Lotus => {
                let petals = (angle() * 8. + 0.69 * t).cos();
                let bloom = 0.28 + 0.07 * (t * 0.85).sin();
                let outer = r - bloom - 0.104 * petals;
                let inner = r - bloom * 0.66 + 0.08 * petals;
                (
                    fill(inner, 0.055),
                    0.07 + 0.32 * fill(outer, 0.045)
                        + 0.51 * band(outer * 8.)
                        + 0.68 * band(inner * 10.)
                        + band(r * 6.),
                )
            }
            Self::Butterfly => {
                let p = u.abs() / (0.78 + 0.22 * (t * 1.6).cos());
                let upper = length((p - 0.33) * 0.68, v + 0.12 + 0.41 * (p - 0.33)) - 0.205;
                let lower = length(p - 0.236, (v - 0.148) * 0.85) - 0.176;
                let wing = fill(upper.min(lower), 0.024);
                let spots = band((length(p - 0.44, v + 0.19) - 0.072) * 17.);
                let veins = pulse(13. * v.atan2(p + 0.02)).powi(4);
                (
                    p * 1.7 - spots,
                    0.06 + wing * (0.76 - 0.43 * veins + spots)
                        + 0.75 * band(length(u * 4., v) * 3.),
                )
            }
            Self::Peacock => {
                let p = v - 0.58;
                let fan = u.atan2(-p) * 13. + 0.45 * (0.73 * t).sin();
                let d = length(u, p);
                let cell = fract(fan / 2. + 0.5) - 0.5;
                let eye = length(cell, (d - 0.83) * 2.25);
                let plume = fill(d - 1.02 + cell.abs() * 0.25, 0.04);
                (
                    pulse(15. * eye),
                    0.08 + plume
                        * (0.17
                            + 0.38 * band(cell * 2.)
                            + 0.48 * band((eye - 0.24) * 6.)
                            + band(eye * 6.)),
                )
            }
            Self::Pinwheel => {
                let phase = 4. * angle() / TAU - 0.12 * t;
                let fold = fract(phase);
                let paper = fill(r - 0.57 * (1. - fold * 0.78), 0.025);
                (
                    phase.floor().rem_euclid(2.),
                    0.06 + paper * (0.97 - fold * 0.68) + band(8. * r),
                )
            }
            Self::Gyroscope => {
                let ring = |a: f32, radius: f32| {
                    let (s, c) = a.sin_cos();
                    band((length(c * u - s * v, (s * u + c * v) * 2.9) - radius) * 10.)
                };
                let i = ring(t * 0.45, 0.44);
                let j = ring(1.2 - t * 0.37, 0.33);
                (j / (i + j + 0.01), 0.075 + i + j + band(r * 5.))
            }
            Self::Pendulum => {
                let i = x * 7.;
                let swing = (t * 1.5 + i.floor() * 0.91).sin() * 0.25;
                let p = fract(i) - 0.5 - swing * y;
                let q = (y - 0.72 + 0.62 * swing * swing) * 4.375;
                let ball = length(p, q);
                let string = band(p * 13.) * fill(q, 0.14);
                (
                    i.floor() / 6.,
                    0.08 + 0.6 * string + 0.65 * fill(ball - 0.32, 0.09) + 0.4 * band(ball * 2.9),
                )
            }
            Self::Lissajous => {
                // Élimination du paramètre de la courbe (cos θ, sin 2θ).
                let p = u / 0.67;
                let q = v / 0.36;
                let (s, c) = (t * 0.67).sin_cos();
                let bow = 2. * p * (1. - p * p).max(0.).sqrt() * c;
                let offset = q - (2. * p * p - 1.) * s;
                let d = (offset.abs() - bow.abs()).abs();
                (
                    0.5 + offset * 0.58,
                    0.08 + fill(p.abs() - 1., 0.035) * (band(d * 3.2) + 0.29 * band(d)),
                )
            }
            Self::Equalizer => {
                let i = x * 15.;
                let height = 0.13
                    + 0.51 * pulse(i.floor() * 0.72 - 1.7 * t)
                    + 0.29 * pulse(2.1 * i.floor() + t);
                let cell = fill((fract(i) - 0.5).abs() - 0.4, 0.12)
                    * fill((fract(y * 11.) - 0.5).abs() - 0.41, 0.12);
                let peak = band((y + height - 0.94) * 19.);
                (
                    1. - y,
                    0.065 + cell * (0.82 * fill(1. - height - y, 0.073) + peak),
                )
            }
            Self::Piano => {
                let key = x * 14.;
                let black = key.round().rem_euclid(7.);
                let short = if black == 0. || black == 3. {
                    0.
                } else {
                    fill((key - key.round()).abs() - 0.29, 0.09) * fill(y - 0.58, 0.03)
                };
                let note = pulse(1.45 * t - key.floor() * 1.36).powi(6);
                let ivory = fill((fract(key) - 0.5).abs() - 0.46, 0.06);
                (
                    1. - note,
                    0.065 + (1. - short) * ivory * (0.43 + y * 0.26 + 0.33 * note),
                )
            }
            Self::Marquee => {
                let p = u.clamp(-0.44, 0.44);
                let q = u - p;
                let d = length(q, v);
                let along = p + 0.31 * q.atan2(v.abs());
                let phase = if v < 0. {
                    along
                } else {
                    0.88 + 0.31 * TAU * 0.5 - along
                };
                let bulbs = length(fract(phase * 8.08) - 0.5, (d - 0.31) * 8.08);
                let light = pulse(phase * 6.78 - 1.6 * t);
                (
                    light,
                    0.09 + 0.25 * band((d - 0.31) * 8.)
                        + fill(bulbs - 0.33, 0.16) * (0.21 + light * 0.66),
                )
            }
            Self::Truchet => {
                let (i, j) = (x * 8., y * 5.);
                let p = if noise(i.floor(), j.floor()) > 0.5 {
                    fract(i)
                } else {
                    1. - fract(i)
                };
                let q = fract(j);
                let arc = length(p, q).min(length(1. - p, 1. - q)) - 0.5;
                let glow = pulse(6. * u + 4. * v - t);
                (
                    glow,
                    0.09 + fill(arc.abs() - 0.135, 0.068) * (0.43 + 0.45 * glow)
                        + 0.19 * band(arc * 10.),
                )
            }
            Self::Weave => {
                let (i, j) = ((u + v) * 4.4, (u - v) * 4.4);
                let (p, q) = (fract(i) - 0.5, fract(j) - 0.5);
                let over = (i.floor() + j.floor()).rem_euclid(2.);
                let (top, bottom) = if over == 0. { (p, q) } else { (q, p) };
                let ribbon = fill(top.abs() - 0.29, 0.085);
                let shade = 0.62 + 0.34 * pulse(7. * u + 3. * v - t);
                (
                    if over == 0. { 1. - ribbon } else { ribbon },
                    0.06 + shade
                        * (ribbon * (1. - top.abs())
                            + (1. - ribbon) * fill(bottom.abs() - 0.29, 0.08) * top.abs() * 1.55),
                )
            }
            Self::Cubes => {
                let (i, j) = (u * 5., v * 5. / 1.732);
                let a = (i - i.round(), (j - j.round()) * 1.732);
                let b = (fract(i) - 0.5, (fract(j) - 0.5) * 1.732);
                let (p, q) = if a.0 * a.0 + a.1 * a.1 < b.0 * b.0 + b.1 * b.1 {
                    a
                } else {
                    b
                };
                let face = if q < -p.abs() * 0.577 {
                    1.
                } else if p > 0. {
                    0.64
                } else {
                    0.32
                };
                let light = pulse((i - p) * 1.3 + (j - q / 1.732) * 2. - t);
                (light, face * (0.58 + 0.42 * light))
            }
            Self::Halftone => {
                let (i, j) = (x * 15., y * 9.);
                let wave = pulse(
                    0.56 * i.floor() + 0.23 * j.floor() - t + (0.84 * j.floor() + t * 0.62).sin(),
                );
                let d = length(fract(i) - 0.5, fract(j) - 0.5);
                (wave, 0.09 + 0.88 * fill(d - 0.12 - 0.47 * wave, 0.13))
            }
            Self::Fold => {
                let crease = 0.16 * (t * 0.64).sin();
                let p = u + 0.42 * v;
                let q = v - crease;
                let panel = fract(p * 2.9);
                let ridge = (panel - 0.5).abs();
                let above = fill(q - ridge * 0.46, 0.016);
                let side = fill(panel - 0.5, 0.018);
                let face = (above - side).abs();
                (
                    0.12 + 0.74 * above,
                    0.22 + face * 0.39 + 0.35 * ridge + 0.21 * pulse(5. * p - t),
                )
            }
        };
        mix([2, 4, 12], mix(a, b, h), k)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn new_patterns_animate_even_on_a_single_row_of_leds() {
        for &art in &STYLES[31..] {
            let [a, b] = art.palette();
            let changes = (0..16).any(|i| {
                let color = |t| art.color((i as f32 + 0.5) / 16., 0.5, t, a, b);
                let first = color(0.65);
                [1.65, 3.45].into_iter().any(|t| {
                    first
                        .into_iter()
                        .zip(color(t))
                        .any(|(x, y)| x.abs_diff(y) > 16)
                })
            });
            assert!(changes, "{}", art.name());
        }
    }
    #[test]
    fn all_patterns_are_unique_reactive_to_palette_and_time() {
        let mut images = HashSet::new();
        let mut names = HashSet::new();
        for art in STYLES {
            let frame = |t, a, b| {
                (0..630)
                    .map(|n| art.color((n % 35) as f32 / 34., (n / 35) as f32 / 17., t, a, b))
                    .collect::<Vec<_>>()
            };
            let a = [20, 222, 245];
            let b = [255, 28, 133];
            let initial = frame(0.33, a, b);
            assert_ne!(initial, frame(1.26, a, b), "{}", art.name());
            assert_ne!(initial, frame(0.33, b, b), "{}", art.name());
            assert_ne!(initial, frame(0.33, a, a), "{}", art.name());
            assert!(images.insert(initial), "{}", art.name());
            assert!(names.insert(art.name()));
            assert_eq!(
                serde_json::from_str::<Art>(&serde_json::to_string(&art).unwrap()).unwrap(),
                art
            );
        }
        assert_eq!(images.len(), 239);
    }
}
