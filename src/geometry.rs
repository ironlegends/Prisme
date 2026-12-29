//! Compositions graphiques, mécanismes et optique, calculés en coordonnées d’écran.
use crate::art::{glow, length as radius, turn, wave};
use crate::{engine::Color, studio::mix};
use std::f32::consts::{PI, TAU};

crate::art::catalogue! {
    Pattern, pub ALL, 60;
    // Compositions géométriques
    Cantilever, "Porte-à-faux", 0xff8058, 0x58e4fd;
    Deco, "Art déco", 0xffcd6a, 0x22889e;
    RoseWindow, "Rosace", 0xff517e, 0x7d96ff;
    Bauhaus, "Bauhaus", 0xff5245, 0xffd25c;
    Atrium, "Atrium", 0x5dcdee, 0xfda879;
    Masonry, "Briques de verre", 0x45f5cc, 0x6e70ff;
    Escalier, "Escaliers", 0xc37aff, 0xffbc74;
    Chevrons, "Chevrons", 0xf84475, 0xffbe51;
    Stencil, "Pochoir", 0xfce480, 0x37bc9e;
    Gallery, "Galerie", 0x6be0ec, 0xb969f3;
    Inlay, "Marqueterie", 0xff9454, 0xfce19f;
    Blueprint, "Épure", 0x318ae6, 0xacf8ff;
    Crosses, "Croisillons", 0xff5e6c, 0x72e2d4;
    Monument, "Monolithe", 0xf6a147, 0xca4bff;
    Lozenges, "Losanges", 0x54d0ff, 0xf971a7;
    Terrazzo, "Terrazzo", 0xff9772, 0x62e0cb;
    Canopy, "Verrière", 0x6f7afa, 0x77ffdc;
    Keys, "Grecque", 0xffcc87, 0xd65782;
    Script, "Signes", 0xd1ff78, 0x34c6e7;
    Maze, "Labyrinthe", 0x70ffbf, 0x6973ff;
    Brackets, "Accolades", 0xd06aff, 0x66d3fd;
    Collage, "Découpages", 0xf65347, 0x5dc6ff;
    Scales, "Écailles", 0x24bdac, 0xb1f9ff;
    Keystone, "Clé de voûte", 0xffad59, 0xe34e96;
    Slabs, "Strates", 0xa392ff, 0xff9598;
    FanVault, "Voûte en éventail", 0xf78555, 0xf0d989;
    Cartouche, "Cartouche", 0xff5090, 0xffde87;
    Circuit, "Circuit imprimé", 0x2edb8c, 0xe9f765;
    Textile, "Kilim", 0xdc4a44, 0xffc85f;
    Perspective, "Point de fuite", 0x85e3ff, 0x995dfa;

    // Mécanismes et optique
    Gears, "Engrenage", 0xffaf56, 0x70d8ef;
    Belt, "Courroie", 0x53dcfa, 0xff7862;
    Pistons, "Pistons", 0xf65d67, 0x8edaff;
    Iris, "Diaphragme", 0x925afa, 0x53ebfb;
    Escapement, "Échappement", 0xffd577, 0xf78257;
    Scissors, "Pantographe", 0xe85e96, 0x72eddf;
    Eccentric, "Excentriques", 0x5ac8ff, 0xffd585;
    Geneva, "Croix de Malte", 0xae8eff, 0xffac55;
    Rollers, "Rouleaux", 0x63e7ce, 0x9467fb;
    Domino, "Dominos", 0xff6882, 0xffce58;
    Springs, "Ressorts", 0x5fbcef, 0xf589d6;
    Shuttle, "Navettes", 0xff927b, 0x74f9e2;
    Spirograph, "Spirographe", 0xff76d7, 0x80efff;
    Cam, "Arbre à cames", 0xffcb6c, 0x59b0fb;
    Shutter, "Persiennes", 0xfe9258, 0x9188fb;
    DoubleSlit, "Fentes de Young", 0x71ddff, 0xf879c4;
    Splitter, "Dispersion", 0xff7272, 0x71dcff;
    Lens, "Loupe", 0x69f1c9, 0xf377ab;
    Newton, "Anneaux de Newton", 0xffb459, 0xd76df2;
    Moire, "Moiré", 0xb3fb81, 0x56a9ff;
    Polarizer, "Polariseurs", 0x69dcff, 0xc46def;
    Mirror, "Miroir brisé", 0xff83c3, 0x5ae4fc;
    Grating, "Réseau optique", 0xffbd69, 0xec6eac;
    Periscope, "Périscope", 0x8ceaff, 0xff987e;
    Fresnel, "Lentille de Fresnel", 0x64f3cb, 0x596dfb;
    Diffuser, "Verre cannelé", 0xff5166, 0xffde71;
    Beam, "Foyer", 0x7c92ff, 0xfd85c4;
    Parallax, "Parallaxe", 0xff9964, 0x7ce5ed;
    Projector, "Projection", 0x61d6ff, 0xff9e6f;
    Aberration, "Aberration", 0xfe5070, 0x54e6fa;
}

// Motif répété autour du centre le plus proche.
fn repeat(x: f32, pitch: f32) -> f32 {
    x - pitch * (x / pitch).round()
}

// Les distances sont exprimées en demi-hauteurs. Un pixel mesure 0,02.
fn fill(d: f32) -> f32 {
    let k = (0.5 - d * 28.).clamp(0., 1.);
    k * k * (3. - 2. * k)
}

fn line(d: f32, width: f32) -> f32 {
    fill(d.abs() - width)
}

fn rect(u: f32, v: f32, w: f32, h: f32) -> f32 {
    (u.abs() - w).max(v.abs() - h)
}

fn segment(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (p, q) = (x - ax, y - ay);
    let (u, v) = (bx - ax, by - ay);
    let k = ((p * u + q * v) / (u * u + v * v).max(0.0001)).clamp(0., 1.);
    radius(p - k * u, q - k * v)
}

impl Pattern {
    pub fn color(self, x: f32, y: f32, t: f32, a: Color, b: Color) -> Color {
        let (u, v) = (3.2 * (x - 0.5), 2. * y - 1.);
        let (h, light) = match self {
            Self::Cantilever => {
                let row = (v * 3.6).round();
                let slide = (t * 0.77 + row * 1.43).sin();
                let p = u - 0.65 * slide;
                let q = repeat(v, 1. / 3.6);
                let d = rect(p, q, 1.06, 0.106);
                let pillar = line(u, 0.135);
                (
                    0.5 + 0.46 * slide,
                    0.32 * pillar + fill(d) * (0.52 + 0.26 * p) + 0.28 * line(d, 0.015),
                )
            }
            Self::Deco => {
                let p = u.abs();
                let fin = (p / 0.16).round();
                let tip = -0.91 + fin * 0.115 + 0.14 * (0.8 * t + fin * 0.68).sin();
                let z = v - tip;
                let rib = repeat(p, 0.16).abs();
                let shine = wave(4. * z - 1.3 * t);
                (
                    0.2 + 0.75 * shine,
                    fill(-z) * (0.23 + 0.38 * shine + 0.32 * line(rib, 0.018))
                        + 0.7 * line(z, 0.029),
                )
            }
            Self::RoseWindow => {
                let r = radius(u, v);
                let phi = repeat(v.atan2(u), TAU / 12.);
                let petal = radius(r * phi.sin() * 2.25, r * phi.cos() - 0.58) - 0.32;
                let rim = (r - 0.94).abs();
                let glass = wave(12. * r - 1.5 * t + 3. * v.atan2(u));
                let pane = fill(petal).max(fill(r - 0.21));
                (
                    glass,
                    0.15 * glow(r - 0.7, 1.2)
                        + pane * (0.42 + 0.52 * glass)
                        + 0.8 * line(rim, 0.022),
                )
            }
            Self::Bauhaus => {
                let row = (v / 0.66).round();
                let col = (u / 0.66).round();
                let p = repeat(u, 0.66);
                let q = repeat(v, 0.66);
                let (i, j) = turn(p, q, 0.5 * PI * (row + col) + 0.6 * (t + row).sin());
                let phase = wave(col * 1.22 + row * 2.13 + t * 0.8);
                let disk = fill(radius(i, j) - 0.292);
                let shape = if (row + col).rem_euclid(2.) < 1. {
                    fill(i)
                } else {
                    fill(i.max(j))
                };
                (
                    phase,
                    disk * (0.18 + 0.74 * shape) + 0.48 * line(radius(i, j) - 0.245, 0.016),
                )
            }
            Self::Atrium => {
                let z = 1. / (1.92 - u.abs());
                let floor = repeat(v * z, 0.29);
                let post = repeat(z - 0.52, 0.23);
                let light = wave(z * 5.2 - 1.7 * t + v);
                let pane = line(floor, 0.12) * line(post, 0.091);
                (
                    light,
                    0.12 + pane * (0.18 + 0.68 * light) + 0.14 * glow(v, 0.6),
                )
            }
            Self::Masonry => {
                let j = (v / 0.37).round();
                let drift = 0.16 * (t * 0.82 + 2. * j).sin();
                let p = repeat(u + 0.38 * j + drift, 0.76);
                let q = repeat(v, 0.37);
                let bevel = rect(p, q, 0.31, 0.11);
                let lit = wave(2. * (u - p) - 1.2 * t + j);
                (
                    lit,
                    fill(bevel - 0.052) * (0.29 + 0.33 * lit - 0.68 * q)
                        + 0.29 * line(bevel, 0.019),
                )
            }
            Self::Escalier => {
                let p = u + 0.33 * t;
                let q = v + 0.2 * ((p / 0.28).floor() - 0.33 * t / 0.28);
                let depth = repeat(q, 0.64);
                let edge = repeat(p - 0.14, 0.28) - 0.119;
                let top = line(depth, 0.105);
                let side = line(edge, 0.017) * line(depth + 0.2, 0.115);
                (
                    wave(q * 3. + t),
                    top * (0.56 - 2. * depth) + 0.94 * side + 0.33 * glow(depth, 0.28),
                )
            }
            Self::Chevrons => {
                let tip = u - 0.83 * v.abs() - 0.44 * t;
                let arrow = repeat(tip, 0.65);
                let cut = repeat(v, 0.19);
                (
                    wave(3. * tip + 1.7 * v.abs()),
                    line(arrow, 0.21) * (0.22 + 0.72 * line(cut, 0.071))
                        + 0.63 * line(arrow - 0.268, 0.014),
                )
            }
            Self::Stencil => {
                let (p, q) = turn(u, v, 0.32 * (0.7 * t).sin());
                let slit = line(repeat(p + 0.18 * t, 0.195), 0.059);
                let plate = fill(rect(p, q, 1.2, 0.69));
                let hole = fill(radius(p + 0.38 * (t * 0.54).sin(), q) - 0.55);
                (0.5 + 0.41 * p, plate * (0.18 + 0.76 * (slit - hole).abs()))
            }
            Self::Gallery => {
                let column = (u / 0.72).round();
                let p = repeat(u, 0.72);
                let offset = (t * 0.74 + column * 1.35).sin();
                let q = v - 0.25 * offset;
                let frame = rect(p, q, 0.315, 0.64);
                let inner = rect(p, q, 0.225, 0.56);
                let orb = radius(p, q + 0.31 * offset);
                (
                    0.5 + 0.49 * offset,
                    0.91 * line(frame, 0.021) + 0.3 * fill(inner) + 0.69 * fill(orb - 0.18),
                )
            }
            Self::Inlay => {
                let p = repeat(u + 0.09 * t, 0.88).abs();
                let q = repeat(v, 0.88).abs();
                let seam = (p - q).abs();
                let point = (p + q - 0.44).abs();
                let grain = wave(25. * p.min(q) + 9. * p.max(q) - 1.3 * t);
                (
                    fill(p - q),
                    fill(0.019 - seam.min(point)) * (0.28 + 0.46 * grain)
                        + 0.7 * line(point - 0.12, 0.018),
                )
            }
            Self::Blueprint => {
                let grid = line(repeat(u, 0.2).abs().min(repeat(v, 0.2).abs()), 0.009);
                let k = (t * 0.68).sin();
                let r = radius(u, v);
                let shell = line(rect(u, v, 0.91, 0.72), 0.017).max(line(r - 0.72, 0.021));
                let guide = line(v - u * 0.79 * k, 0.016).max(glow(u - 0.91 * k, 0.44).sqrt());
                let mark = fill(radius(u - 0.91 * k, v - 0.72 * k * k) - 0.074);
                (
                    guide.max(mark).max(0.42 * shell),
                    0.32 * grid + 0.78 * shell + 0.68 * guide + mark,
                )
            }
            Self::Crosses => {
                let i = (u / 0.52).round();
                let j = (v / 0.52).round();
                let phase = t * 0.95 + i * 0.68 - j;
                let (p, q) = turn(repeat(u, 0.52), repeat(v, 0.52), 0.76 * phase.sin());
                let d = rect(p, q, 0.216, 0.067).min(rect(p, q, 0.067, 0.216));
                (
                    wave(phase),
                    fill(d) * (0.57 + 0.4 * wave(phase + 1.3)) + 0.18 * glow(d, 0.12),
                )
            }
            Self::Monument => {
                let drift = 0.45 * (t * 0.58).sin();
                let p = u - drift;
                let h = v + 0.64 - 0.32 * p.abs();
                let body = fill((-h).max(p.abs() - 0.46).max(v - 0.85 + 0.32 * p.abs()));
                let face = fill(p);
                let aura = glow(p.abs() - 0.45, 0.94);
                (
                    0.2 + 0.71 * face,
                    body * (0.15 + 0.56 * face + 0.17 * wave(v * 3. - t))
                        + (1. - body) * aura * 0.35
                        + line(p, 0.016) * body
                        + line(h, 0.023) * line(p, 0.46),
                )
            }
            Self::Lozenges => {
                let p = repeat(u + v * 0.79, 0.8);
                let q = repeat(u - v * 0.79, 0.8);
                let d = p.abs().max(q.abs());
                let phase = wave(2. * u + 2. * v - t * 1.15);
                let edge = d - 0.105 - 0.24 * phase;
                (
                    phase,
                    0.62 * line(d - 0.36, 0.016) + 0.82 * line(edge, 0.039) + 0.25 * fill(edge),
                )
            }

            Self::Terrazzo => {
                let row = (v / 0.4).round();
                let col = ((u + 0.21 * row) / 0.4).round();
                let seed = (13. * col + 5.7 * row).sin() * 3.;
                let phase = t * 0.66 + seed;
                let (p, q) = turn(
                    repeat(u + 0.21 * row, 0.4) + 0.033 * seed.sin(),
                    repeat(v, 0.4) + 0.038 * seed.cos(),
                    phase,
                );
                let d = (p.abs() * 0.91 + q * 0.46 - 0.096)
                    .max(-q - 0.132)
                    .max(q - 0.116);
                (
                    wave(seed + 0.41 * t),
                    fill(d) * (0.56 + 0.39 * wave(2. * seed + t)),
                )
            }
            Self::Canopy => {
                let z = 1. / (1.67 + v);
                let p = u * z;
                let web = repeat(p, 0.255);
                let frame = repeat(z, 0.124);
                let hue = wave((p - web) * 4.6 + z * 7. - 0.85 * t);
                let sun = glow(p - 0.49 * (t * 0.61).sin(), 0.6);
                (
                    hue,
                    (0.26 + 0.61 * sun + 0.14 * hue) * line(web, 0.108) * line(frame, 0.051),
                )
            }
            Self::Keys => {
                let j = (v / 0.64).round();
                let p = repeat(u + 0.25 * t * (PI * j).cos(), 0.8);
                let q = repeat(v, 0.64);
                let d = segment(p, q, -0.4, 0.23, 0.28, 0.23)
                    .min(segment(p, q, 0.28, 0.23, 0.28, -0.22))
                    .min(segment(p, q, 0.28, -0.22, -0.24, -0.22))
                    .min(segment(p, q, -0.24, -0.22, -0.24, 0.04))
                    .min(segment(p, q, -0.24, 0.04, 0.08, 0.04))
                    .min(segment(p, q, 0.08, 0.04, 0.08, -0.04))
                    .min(segment(p, q, 0.4, -0.22, 0.4, 0.23))
                    .min(segment(p, q, -0.4, -0.22, -0.4, 0.23));
                let shade = wave(u * 3. + j - t);
                (shade, line(d, 0.042) * (0.61 + 0.37 * shade))
            }
            Self::Script => {
                let i = (u / 0.46).round();
                let j = (v / 0.62).round();
                let p = repeat(u, 0.46);
                let q = repeat(v, 0.62);
                let phase = 2. * i - 1.7 * j;
                let upright = if phase.sin() > 0. { 0.12 } else { -0.12 };
                let stroke = segment(p, q, upright, -0.22, upright, 0.22)
                    .min(segment(p, q, -0.12, 0., 0.12, -0.15))
                    .min(segment(p, q, -upright, 0.21, upright, 0.09));
                let dot = radius(p + upright, q + 0.19);
                let light = wave(0.76 * i - 1.3 * t + j);
                (
                    light,
                    line(stroke, 0.031) * (0.28 + 0.54 * light)
                        + 0.31 * light * glow(stroke, 0.17)
                        + fill(dot - 0.041) * (1. - 0.6 * light),
                )
            }
            Self::Maze => {
                let p = repeat(u, 0.32);
                let q = repeat(v, 0.32);
                let hash = 1.72 * (u / 0.32).round() + 2.43 * (v / 0.32).round();
                let north = if hash.sin() > 0. { q } else { -q };
                let east = if (hash * 1.7).cos() > 0. { p } else { -p };
                let branch =
                    rect(east - 0.08, q, 0.095, 0.034).min(rect(p, north - 0.08, 0.034, 0.095));
                let trail = wave(3.4 * u - 2.7 * v - 1.52 * t + 0.56 * hash.sin());
                (
                    trail,
                    fill(branch) * (0.28 + 0.7 * trail) + 0.18 * glow(branch, 0.15),
                )
            }
            Self::Brackets => {
                let p = u.abs() - 0.83 - 0.27 * (0.81 * t).sin();
                let q = v.abs();
                let curve = 0.26 * glow(q, 0.32) - 0.21 * glow(q - 0.77, 0.19);
                let d = repeat(p - curve, 0.285);
                let shade = wave(3.4 * u + t);
                (
                    shade,
                    line(d, 0.052) * line(p - curve, 0.39) * fill(q - 0.8)
                        + 0.4 * glow(p - curve, 0.47),
                )
            }
            Self::Collage => {
                let (p, q) = turn(u + 0.44, v, 0.43 + 0.46 * (0.51 * t).sin());
                let block = fill(rect(p, q, 0.61, 0.46));
                let disk = fill(radius(u - 0.45 - 0.29 * (0.82 * t).sin(), v + 0.14) - 0.61);
                let bar = line(v + u * 0.32 - 0.128 * (t * 0.77).sin(), 0.069) * line(u, 1.32);
                (
                    (disk - block * 0.18).abs(),
                    0.73 * (disk - block).abs() + 0.92 * bar + 0.19 * block * disk,
                )
            }
            Self::Scales => {
                let j = (v / 0.32).floor();
                let p = repeat(u + j * 0.4, 0.8);
                let q = v - j * 0.32;
                let d = radius(p, q + 0.23) - 0.48;
                let next = radius(0.4 - p.abs(), q - 0.09) - 0.48;
                let pearl = wave(3. * u + v * 5. - 1.3 * t);
                (
                    pearl,
                    0.21 + 0.62 * line(d, 0.021)
                        + 0.34 * line(next, 0.024)
                        + 0.36 * pearl * glow(d, 0.24),
                )
            }
            Self::Keystone => {
                let r = radius(u, v - 0.74);
                let phi = u.atan2(0.74 - v);
                let sector = (phi / 0.235).round();
                let lit = wave(0.78 * sector - 1.32 * t);
                let depth = r - 1.31 - 0.14 * lit;
                let edge = repeat(phi, 0.235) * r;
                let stone = line(edge, 0.106 * r) * line(depth, 0.312);
                (
                    lit,
                    stone * (0.49 + 0.4 * lit - 0.38 * depth) + 0.3 * glow(depth, 0.65),
                )
            }
            Self::Slabs => {
                let row = (u / 0.31).round();
                let offset = 0.55 * (1.23 * row + 0.65 * t).sin();
                let q = repeat(u, 0.31);
                let p = v + 0.52 * q + 0.42 * offset;
                let d = rect(p, q, 0.66, 0.128);
                let tip = fill(p.abs() - 0.51);
                (
                    wave(row * 0.58 + t * 0.45),
                    fill(d) * (0.88 - tip * 0.41 - 2.2 * q),
                )
            }
            Self::FanVault => {
                let p = 1.6 - u.abs();
                let z = 1.09 - v;
                let r = radius(p, z);
                let phi = z.atan2(p);
                let ribs = repeat(phi, PI / 16.) * r;
                let ring = repeat(r, 0.47);
                let beam = wave(4.3 * r - 1.6 * t);
                (
                    beam,
                    0.22 * beam
                        + line(ribs, 0.029) * (0.43 + 0.51 * beam)
                        + 0.39 * line(ring, 0.021),
                )
            }
            Self::Cartouche => {
                let p = (u.abs() - 0.79).max(0.);
                let r = radius(p, v);
                let outline = line(r - 0.66, 0.028).max(line(r - 0.54, 0.018));
                let tag = repeat(u, 0.39).abs() + v.abs();
                let motif = fill(tag - 0.16) * line(u, 0.97);
                let silk = wave(u * 3.1 + v * 1.7 - t * 1.38);
                (
                    silk,
                    outline + motif * (0.36 + 0.63 * silk) + 0.2 * fill(r - 0.54),
                )
            }
            Self::Circuit => {
                let p = u.abs();
                let q = v.abs();
                let run = q - (p - 0.56).clamp(0., 0.39);
                let track = (run / 0.159).round();
                let end = 1.18 + 0.13 * track.sin();
                let d = repeat(run, 0.159);
                let lead = line(d, 0.023) * fill(p - end) * fill(0.39 - p) * line(run - 0.16, 0.23);
                let pad = fill(radius(p - end, d) - 0.057) * line(run - 0.16, 0.23);
                let chip = rect(u, v, 0.386, 0.38);
                let pulse = wave(6. * p - 1.9 * t - track);
                (
                    pulse,
                    lead * (0.3 + 0.67 * pulse) + pad + 0.72 * line(chip, 0.03) + 0.29 * fill(chip),
                )
            }
            Self::Textile => {
                let p = repeat(u, 1.04).abs();
                let q = repeat(v, 1.04).abs();
                let d = (p * 12.).round() / 12. + (q * 12.).round() / 12.;
                let zig = repeat(d, 0.333).abs();
                let hue = wave(d * 6.7 + t * 0.91 + u * 1.9);
                (
                    hue,
                    0.18 + 0.57 * line(zig, 0.05) + 0.14 * wave(79. * v) + 0.21 * hue,
                )
            }
            Self::Perspective => {
                let p = u - 0.63 * (0.63 * t).sin();
                let q = v - 0.24 * (0.86 * t).cos();
                let z = (p.abs() / 1.6).max(q.abs());
                let stride = repeat(z, 0.28);
                let seams = (p.abs() - q.abs() * 1.6).abs();
                let hue = wave(3. * z + 1.4 * t);
                (
                    hue,
                    0.24 * fill(p.abs() - q.abs() * 1.6)
                        + 0.63 * line(seams, 0.03)
                        + line(stride, 0.03) * (0.47 + 0.48 * hue),
                )
            }

            Self::Gears => {
                let (p, sign) = if u < 0. {
                    (u + 0.69, 1.)
                } else {
                    (u - 0.69, -1.)
                };
                let r = radius(p, v);
                let angle = v.atan2(p) + sign * 0.32 * t;
                let tooth = (14. * angle).cos() * sign;
                let outer = 0.674 + 0.068 * (tooth * 2.6).clamp(-1., 1.);
                let spokes = line(r * (3. * angle).sin(), 0.102);
                let body = fill(r - outer)
                    * fill(0.09 - r)
                    * spokes.max(fill(0.502 - r)).max(fill(r - 0.22));
                let glint = wave(2. * angle + 0.52 * t);
                (
                    0.5 + 0.39 * sign + 0.11 * glint,
                    body * (0.42 + 0.43 * glint) + 0.62 * line(r - 0.57, 0.018),
                )
            }
            Self::Belt => {
                let p = u - u.clamp(-0.87, 0.87);
                let r = radius(p, v);
                // Abscisse curviligne le long des deux brins et des deux demi-poulies.
                let half = 1.74 + PI * 0.51;
                let run = u.clamp(-0.87, 0.87) + 0.51 * p.atan2(v.abs());
                let arc = if v < 0. { run } else { half - run };
                let tooth = line(repeat(arc - 0.57 * t, half / 14.), 0.071);
                let wheel = radius(u.abs() - 0.87, v);
                let peg = radius(
                    u.abs() - 0.87 - 0.225 * (1.12 * t).sin(),
                    v - u.signum() * 0.225 * (1.12 * t).cos(),
                );
                let rim = line(wheel - 0.39, 0.054);
                (
                    wave(2. * u - 1.1 * t),
                    line(r - 0.51, 0.069) * (0.21 + 0.78 * tooth)
                        + rim
                        + 0.29 * fill(wheel - 0.39)
                        + 0.69 * fill(peg - 0.09),
                )
            }
            Self::Pistons => {
                let i = (u / 0.6).round();
                let p = repeat(u, 0.6);
                let (s, c) = (1.62 * t + i * 2.51).sin_cos();
                let pin = 0.53 + 0.21 * c;
                let piston = pin - (0.89 - 0.0441 * s * s).sqrt();
                let rod = segment(p, v, 0., piston, 0.21 * s, pin);
                let cap = rect(p, v - piston, 0.233, 0.17);
                let crank = line(radius(p, v - 0.53) - 0.21, 0.03);
                (
                    0.5 + 0.45 * c,
                    0.28 * line(p.abs() - 0.26, 0.017)
                        + 0.55 * crank
                        + 0.73 * line(rod, 0.05)
                        + fill(cap) * (0.75 - 1.4 * (v - piston)),
                )
            }
            Self::Iris => {
                let r = radius(u, v);
                let opening = 0.23 + 0.51 * wave(0.89 * t);
                let sector = TAU / 9.;
                let theta = v.atan2(u) + 0.56 * opening;
                let phi = repeat(theta + (opening / r.max(opening)).acos(), sector);
                let shade = phi / sector + 0.5;
                let blade = fill(opening - r) * fill(r - 0.95);
                (
                    0.14 + 0.72 * shade,
                    blade * (0.29 + 0.65 * shade)
                        + 0.84 * line(r - opening, 0.025)
                        + 0.21 * glow(r - 0.94, 0.48),
                )
            }
            Self::Escapement => {
                let tick = 1.35 * t;
                let phase = tick - tick.floor();
                let ease = 0.5 - 0.5 * (PI * phase).cos();
                let angle = (tick.floor() + ease) * TAU / 15.;
                let r = radius(u, v - 0.2);
                let phi = (v - 0.2).atan2(u) - angle;
                let teeth = repeat(phi, TAU / 15.);
                let wheel = fill(r - 0.66 - 0.36 * teeth) * fill(0.53 - r);
                let spokes = line(r * (3. * phi).sin(), 0.083) * fill(r - 0.59);
                let (p, q) = turn(u, v + 0.72, 0.29 * (PI * tick).cos());
                let lever = segment(p.abs(), q, 0., 0., 0.64, 0.18).min(segment(
                    p.abs(),
                    q,
                    0.64,
                    0.18,
                    0.55,
                    0.48,
                ));
                (
                    0.2 + 0.74 * line(lever, 0.093),
                    0.83 * wheel + 0.55 * spokes + line(lever, 0.071) + fill(radius(p, q) - 0.106),
                )
            }
            Self::Scissors => {
                let pitch = 0.52 + 0.58 * wave(0.82 * t);
                let reach = (1.76 - pitch * pitch).sqrt() * 0.5;
                let p = repeat(u, pitch);
                let arm = p * (2. * reach / pitch);
                let upper = line((v - arm) * pitch, 0.065);
                let lower = line((v + arm) * pitch, 0.065);
                let rivet = radius(p, v).min(radius(p.abs() - pitch * 0.5, v.abs() - reach));
                (
                    upper,
                    0.74 * upper.max(lower) + 0.32 * fill(rivet - 0.094)
                        - 0.54 * fill(rivet - 0.039),
                )
            }
            Self::Eccentric => {
                let mut peak = 0.0f32;
                let mut total = 0.;
                let mut tint = 0.;
                for i in 0..6 {
                    let j = i as f32;
                    let (s, c) = (t * (0.63 + 0.071 * j) + 1.21 * j).sin_cos();
                    let r = radius(u - 0.54 * c, v - 0.28 * s);
                    let trace = glow(r - 0.21 - 0.113 * j, 0.122);
                    peak = peak.max(trace);
                    total += trace;
                    tint += trace * j / 5.;
                }
                (tint / total.max(0.001), peak.sqrt())
            }
            Self::Geneva => {
                // Une avance d’un quart de tour par passage du galet dans une rainure.
                let phase = repeat(1.12 * t, TAU);
                let (s, c) = phase.sin_cos();
                let k = phase.clamp(-PI * 0.25, PI * 0.25);
                let angle = k.sin().atan2(2_f32.sqrt() - k.cos());
                let (p, q) = turn(u + 0.46, v, -angle);
                let r = radius(p, q);
                let slot = p.abs().min(q.abs());
                let recess = radius(p.abs() - 0.72, q.abs() - 0.72);
                let cross = fill(r - 0.77)
                    * fill(0.48 - recess)
                    * (1. - line(slot, 0.065) * fill(0.26 - r));
                let hub = radius(u - 0.56, v);
                let disk = fill(hub - 0.455);
                let shine = wave(4. * ((u - 0.56) * c + v * s) + phase);
                let rim = line(hub - 0.38, 0.024);
                let stud = radius(u - 0.56 + 0.72 * c, v - 0.72 * s);
                let rod = segment(u, v, 0.56, 0., 0.56 - 0.72 * c, 0.72 * s);
                (
                    0.08 + (0.49 + 0.43 * shine) * disk,
                    0.73 * cross
                        + disk * (0.26 + 0.49 * shine)
                        + 0.28 * rim
                        + 0.51 * line(rod, 0.044)
                        + fill(stud - 0.061),
                )
            }
            Self::Rollers => {
                let j = (u / 0.54).round();
                let p = repeat(u, 0.54) / 0.257;
                let rot = (PI * j).cos() * t * 1.1;
                let arc = p.clamp(-1., 1.).asin();
                let stripe = wave(arc * 3. + v * 4.1 + rot * 3.);
                let light = (1. - p * p).max(0.).sqrt();
                (
                    stripe,
                    light * (0.29 + 0.62 * stripe) + 0.26 * glow(p + 0.48, 0.29),
                )
            }
            Self::Domino => {
                let mut d = 2.0f32;
                let mut hue = 0.;
                // Le bord droit s’écarte de moins de quatre pas de sa base.
                let last = ((u + 0.09) / 0.375).floor();
                for i in 0..4 {
                    let col = last - i as f32;
                    let tilt = 1.25 * wave(0.57 * col - 1.09 * t);
                    let (p, q) = turn(u - 0.375 * col, v - 0.49, -tilt);
                    let slab = rect(p, q + 0.65, 0.067, 0.65);
                    if slab < d {
                        d = slab;
                        hue = tilt * 0.76;
                    }
                }
                (hue, 0.69 * fill(d) + 0.31 * line(d, 0.019))
            }
            Self::Springs => {
                let i = (u / 0.78).round();
                let p = repeat(u, 0.78);
                let height = 0.46 + 0.41 * wave(t * 1.28 + i * 1.63);
                let arc = (p / 0.265).clamp(-1., 1.).asin() / TAU;
                let pitch = 2. * height / 5.;
                let q = repeat(v - arc * pitch, pitch);
                let coil = line(q, 0.028)
                    .max(0.48 * line(repeat(v + arc * pitch + 0.5 * pitch, pitch), 0.025));
                let clamp = line(p, 0.325) * line(v.abs() - height, 0.048);
                (height, clamp + coil * line(p, 0.262) * line(v, height))
            }
            Self::Shuttle => {
                let j = (v / 0.42).round();
                let q = repeat(v, 0.42);
                let p = u - 1.18 * (t * 1.09 + j * 1.32).sin();
                let capsule = radius((p.abs() - 0.174).max(0.), q);
                let track = line(q.abs() - 0.146, 0.019);
                let notch = line(p, 0.085) * line(q, 0.036);
                (
                    wave(0.83 * j + t),
                    0.42 * track + 0.94 * fill(capsule - 0.128) - 0.61 * notch
                        + 0.21 * glow(p, 1.3),
                )
            }
            Self::Spirograph => {
                let r = radius(u, v);
                let phi = v.atan2(u);
                let mut score = 0.0f32;
                for i in 0..5 {
                    let j = i as f32;
                    let a = 3. * phi + 0.35 * t + j * TAU / 5.;
                    let path = 0.61 + 0.23 * a.cos() + 0.11 * (2. * a + 0.81 * t).cos();
                    score += glow((r - path) * 0.72, 0.073);
                }
                (wave(2. * phi + 0.8 * t), score.sqrt())
            }
            Self::Cam => {
                let j = (u / 0.74).round();
                let p = repeat(u, 0.74);
                let (s, c) = (1.37 * t + j * 1.72).sin_cos();
                let shaft = line(v - 0.26, 0.054);
                let cam = radius(p - 0.119 * s, v - 0.26 - 0.23 * c);
                let tappet = v + 0.049 - 0.23 * c;
                let follower =
                    fill(rect(p, tappet, 0.29, 0.054)).max(line(p, 0.061) * fill(tappet));
                (
                    0.5 + 0.48 * c,
                    0.35 * shaft
                        + 0.58 * fill(cam - 0.256)
                        + 0.44 * line(cam - 0.241, 0.024)
                        + 0.83 * follower,
                )
            }
            Self::Shutter => {
                let row = (v / 0.225).round();
                let q = repeat(v, 0.225);
                let tilt = 0.74 + 0.72 * (0.91 * t + 0.29 * row).sin();
                let width = 0.106 * tilt.cos();
                let slat = line(q, width);
                let behind = wave(2.6 * u - 1.12 * t);
                (
                    behind,
                    slat * (0.21 + 0.26 * tilt - 1.8 * q)
                        + (1. - slat) * (0.16 + 0.84 * behind)
                        + 0.32 * line(q + width, 0.013),
                )
            }

            Self::DoubleSlit => {
                let p = u + 0.94;
                let offset = 0.21 + 0.12 * wave(0.7 * t);
                let slit = v.abs() - offset;
                let source = radius(p, slit);
                let far = radius(p, v.abs() + offset);
                let path = far - source;
                let fringe = wave(42. * path - 0.96 * t);
                let beam = glow(slit, 0.26);
                let wall = line(p, 0.036) * (1. - line(slit, 0.066));
                let field = 0.12 + 0.72 * fringe.powi(2) + 0.27 * glow(source, 0.6);
                (fringe, wall + fill(p) * beam + (1. - fill(p)) * field)
            }
            Self::Splitter => {
                let input = 0.11 * (0.83 * t).sin();
                let tri = (u.abs() * 0.866 - 0.5 * v - 0.35).max(v - 0.35);
                let q = v - input;
                let spread = (u + 0.32).max(0.) * (0.27 + 0.14 * wave(t));
                let edge = glow(q.abs() - spread, 0.14);
                let fan = line(q, spread);
                (
                    0.5 + 0.5 * q / spread.max(0.06),
                    0.61 * line(tri, 0.024) + 0.18 * fill(tri) + 0.93 * edge + 0.49 * fan,
                )
            }
            Self::Lens => {
                let dx = 0.78 * (0.64 * t).sin();
                let dy = 0.22 * (1.2 * t).sin();
                let r = radius(u - dx, v - dy);
                let scale = 1. - 0.63 * fill(r - 0.69);
                let p = repeat((u - dx) * scale + dx, 0.34);
                let q = repeat((v - dy) * scale + dy, 0.34);
                let dot = fill(radius(p, q) - 0.112);
                (
                    0.15 + 0.74 * fill(r - 0.69),
                    0.63 * dot + 0.21 * glow(r, 0.87) + 0.88 * line(r - 0.69, 0.032),
                )
            }
            Self::Newton => {
                let p = u - 0.42 * (t * 0.57).sin();
                let q = v - 0.18 * (t * 0.68).cos();
                let d = p * p + q * q;
                let phase = (9. + 1.8 * (t * 0.58).sin()) * d - 1.12 * t;
                let bright = wave(phase);
                (
                    wave(phase * 0.79),
                    0.12 + 0.79 * bright.powi(2) / (1. + 0.26 * d),
                )
            }
            Self::Moire => {
                let (p, q) = turn(u, v, 0.35 * (0.67 * t).sin());
                let z = 0.11 * (t * 0.74).cos();
                let base = wave(36. * u + 7. * v * v);
                let mask = wave(37. * p + 6. * q * q + z * 36.);
                (
                    0.5 + 0.5 * (mask - base),
                    0.12 + 0.83 * (mask + base - 1.).abs(),
                )
            }
            Self::Polarizer => {
                let angle = 0.78 * t;
                let (p, _) = turn(u - 0.39, v, angle);
                let left = fill(radius(u + 0.39, v) - 0.79);
                let right = fill(radius(u - 0.39, v) - 0.79);
                let l = left * (0.47 + 0.34 * line(repeat(u, 0.118), 0.025));
                let r = right * (0.47 + 0.34 * line(repeat(p, 0.118), 0.025));
                (
                    0.5 + 0.5 * (left - right),
                    l * (1. - right) + r * (1. - left) + left * right * angle.cos().powi(2),
                )
            }
            Self::Mirror => {
                let p = u + 0.36;
                let q = v - 0.31;
                let phi = q.atan2(p);
                let sector = (phi * 7. / PI).round();
                let (i, j) = turn(p, q, 0.56 * sector.sin());
                let glint = wave(3.9 * i + 1.8 * j + 1.67 * sector - 1.34 * t);
                let crack = radius(p, q) * repeat(phi, PI / 7.);
                (
                    wave(i * 2. + 0.8 * t + sector),
                    fill(0.016 - crack.abs()) * (0.16 + 0.79 * glint.powi(2)),
                )
            }
            Self::Grating => {
                let pitch = 0.46 + 0.12 * (0.71 * t).sin();
                let q = v + 0.29 * u * (0.51 * t).cos();
                let order = (u / pitch).round();
                let center = repeat(u, pitch);
                let peak = glow(center, 0.21) * glow(q, 0.45);
                let smear = glow(center, 0.055) * glow(q, 1.26);
                (
                    wave(1.77 * order + t),
                    peak.sqrt() + 0.48 * smear + 0.16 * glow(q, 0.86),
                )
            }
            Self::Periscope => {
                let reach = 0.69 + 0.26 * (0.73 * t).sin();
                let v = v - 0.18 * (1.12 * t).sin();
                let d = segment(u, v, -1.6, 0.54, -reach, 0.54)
                    .min(segment(u, v, -reach, 0.54, reach, -0.54))
                    .min(segment(u, v, reach, -0.54, 1.6, -0.54));
                let mirror = segment(u, v, -reach - 0.11, 0.28, -reach + 0.11, 0.8).min(segment(
                    u,
                    v,
                    reach - 0.11,
                    -0.8,
                    reach + 0.11,
                    -0.28,
                ));
                let lit = wave(4. * u - 1.2 * v - 2.1 * t);
                (
                    lit,
                    line(mirror, 0.046)
                        + 0.69 * glow(d, 0.42)
                        + line(d, 0.049) * (0.2 + 0.54 * lit),
                )
            }
            Self::Fresnel => {
                let r = radius(u, v);
                let zone = (r / 0.201).floor();
                let ridge = r - 0.201 * zone;
                let tilt = (ridge - 0.1) * 6.;
                let normal = 1. / r.max(0.06);
                let (s, c) = (0.74 * t).sin_cos();
                let beam = tilt + (u * c + v * s) * normal;
                let light = glow(beam, 0.68);
                (
                    wave(0.72 * zone + t),
                    0.23 + 0.61 * light + 0.23 * tilt + 0.14 * glow(ridge, 0.055),
                )
            }
            Self::Diffuser => {
                let flute = repeat(u, 0.21) / 0.105;
                let curve = (1. - flute * flute).max(0.).sqrt();
                let refract = u + 0.28 * flute + 0.42 * (t * 0.92).sin();
                let field = wave(3.4 * refract + 2.7 * v - 0.31 * t);
                (
                    field,
                    0.15 + 0.64 * field * curve + 0.32 * glow(flute + 0.52, 0.38),
                )
            }
            Self::Beam => {
                let focus = 0.86 * (0.63 * t).sin();
                let fan = (u - focus).abs();
                let tilt = 0.12 * (0.76 * t).sin();
                let q = v - tilt * u;
                let step = 0.114 * fan + 0.013;
                let beam = repeat(q, step);
                let gate = fill(q.abs() - step * 4.3);
                (
                    0.5 + 0.49 * (u - focus),
                    gate * (0.26 + 0.59 * line(beam, 0.023))
                        + 0.76 * glow(radius(u - focus, q), 0.43),
                )
            }
            Self::Parallax => {
                let scroll = (0.64 * t).sin();
                let back = repeat(u - 0.19 * scroll, 0.43);
                let mid = repeat(u - 0.53 * scroll, 0.79);
                let front = repeat(u - 1.14 * scroll, 1.26);
                let upper = fill(rect(back, v + 0.29, 0.173, 0.55));
                let lower = fill(rect(mid, v - 0.21, 0.282, 0.49));
                let rail = fill(rect(front, v, 0.18, 0.91));
                (
                    0.11 + 0.38 * lower + 0.49 * rail,
                    0.38 * upper * (1. - lower) + 0.65 * lower * (1. - rail) + 0.91 * rail,
                )
            }
            Self::Projector => {
                let pivot = 0.41 * (0.74 * t).sin();
                let p = (u + 1.35).max(0.);
                let q = v - pivot * p;
                let cone = fill(q.abs() - 0.33 * p) * fill(-u - 1.35);
                let screen = (0.26 + 0.68 * cone) * line(u - 1.17, 0.065) * line(v, 0.89);
                let aperture = radius(u + 1.35, v);
                let film = wave(10. * q / p.max(0.1) + 0.91 * t);
                (
                    film,
                    glow(aperture, 0.43) + screen + cone * (0.25 + 0.66 * film) / (1. + 0.18 * p),
                )
            }
            Self::Aberration => {
                let (p, q) = turn(u, v, 0.36 * (t * 0.54).sin());
                let gap = 0.12 + 0.19 * wave(0.85 * t);
                let mark = |x: f32| {
                    let r = radius(x, q);
                    line(r - 0.72, 0.073)
                        .max(fill(rect(x, q, 0.44, 0.099)))
                        .max(fill(rect(x, q, 0.099, 0.44)))
                };
                let l = mark(p - gap);
                let r = mark(p + gap);
                (0.5 + 0.5 * (r - l), 0.75 * l.max(r) + 0.25 * l.min(r))
            }
        };
        mix([2, 4, 12], mix(a, b, h), 0.075 + 0.925 * light)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn distinct_patterns_respond_to_both_colors_and_time() {
        let mut names = HashSet::new();
        let mut shapes = HashSet::new();
        for pattern in ALL {
            assert!(names.insert(pattern.name()), "{pattern:?}");
            let saved = serde_json::to_string(&pattern).unwrap();
            assert_eq!(serde_json::from_str::<Pattern>(&saved).unwrap(), pattern);
            let frame = |t, a, b| {
                (0..576)
                    .map(|i| pattern.color((i % 32) as f32 / 31., (i / 32) as f32 / 17., t, a, b))
                    .collect::<Vec<_>>()
            };
            let (a, b) = ([255, 0, 0], [0, 0, 255]);
            let base = frame(0.33, a, b);
            assert!(base != frame(1.26, a, b), "{pattern:?} animation");
            assert!(base != frame(0.33, b, b), "{pattern:?} first color");
            assert!(base != frame(0.33, a, a), "{pattern:?} second color");
            assert!(shapes.insert(base), "{pattern:?}");
        }
    }

    #[test]
    fn center_strip_shows_motion_with_default_palette() {
        for pattern in ALL {
            let [a, b] = pattern.palette();
            let moving = (0..16)
                .filter(|&i| {
                    let pixel = |t| pattern.color((i as f32 + 0.5) / 16., 0.5, t, a, b);
                    let start = pixel(0.65);
                    [1.65, 3.45].into_iter().any(|t| {
                        start
                            .into_iter()
                            .zip(pixel(t))
                            .any(|(l, r)| l.abs_diff(r) > 16)
                    })
                })
                .count();
            assert!(moving >= 3, "{pattern:?} on {moving} LEDs");
        }
    }
}
