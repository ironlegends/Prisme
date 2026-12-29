//! Scènes du vivant : végétaux, animaux et microcosmes.
use super::*;

// Végétaux
pub(super) fn fern(x: f32, y: f32, t: f32) -> Ink {
    let x = x - 0.18 * (t * 1.3).sin() * (0.6 - y) - 0.15 * y * y;
    let r = len(x - 0.12, y + 0.21);
    let curl = (y + 0.21).atan2(x - 0.12);
    let tip = line(r - 0.09 - 0.03 * curl / PI, 0.019) * fill(-x - 0.002);
    let stem = line(x, 0.017) * fill(-y - 0.21);
    let z = y + 0.56 * x.abs();
    let width = 0.18 + 0.39 * z;
    let blades =
        fill(x.abs() - width) * fill(-z - 0.15) * line(tile(z, 0.095), 0.038 - 0.06 * x.abs());
    (
        0.13 * fade(x, 0.61) + stem + blades * (0.5 + 0.4 * wave(11. * y + 2. * t)),
        tip + stem * 0.55 + blades * fade(x.abs() - width, 0.16),
    )
}

pub(super) fn dandelion(x: f32, y: f32, t: f32) -> Ink {
    let x = x + 0.33 + 0.035 * t.sin();
    let y = y + 0.07;
    let r = len(x, y);
    let theta = y.atan2(x);
    let stalk = line(x - 0.32 * y * y, 0.016) * fill(-y);
    let spokes = fill(r - 0.24) * line(tile(theta, TAU / 18.) * r, 0.007);
    let mut seeds = fade(r - 0.24, 0.06) * wave(18. * theta);
    for i in 0..4 {
        let f = i as f32;
        let u = (t * 0.15 + f * 0.25).rem_euclid(1.);
        let dx = x - 0.17 - u * 1.2;
        let dy = y + 0.16 * (5. * u + f).sin() + 0.15 * u;
        seeds += (line(dy + dx, 0.007) * fill(dx.abs() - 0.05)
            + oval(dx - 0.045, dy + 0.046, 0.055, 0.024))
            * fade(u - 0.5, 0.5).sqrt();
    }
    (
        stalk + spokes + 0.16 * fade(r, 0.38),
        seeds + oval(x, y, 0.06, 0.06),
    )
}

pub(super) fn kelp(x: f32, y: f32, t: f32) -> Ink {
    let mut leaves = (0., 0.);
    for i in 0..2 {
        let f = i as f32;
        let z = x + 0.078 * (5. * y + 1.4 * t + f * 3. + x * 3.).sin() * (0.68 - y);
        let d = tile(z + 0.13 * f, 0.32);
        let height = 0.29 + 0.16 * (7. * (z - d) + f).cos();
        let blade = fill(d.abs() - 0.067 * (y + height).max(0.).sqrt()) * fill(-height - y);
        leaves.0 += blade * (0.65 - 0.3 * f);
        leaves.1 +=
            blade * (0.15 + 0.4 * f) * wave(9. * y + 3. * t + 4. * x) + line(d, 0.008) * blade;
    }
    leaves
}

pub(super) fn sprouts(x: f32, y: f32, t: f32) -> Ink {
    let u = tile(x, 0.32);
    let h = 0.24 + 0.46 * wave(1.25 * t + 9. * (x - u));
    let v = y - 0.36 + h;
    let (p, q) = turn(u.abs() - 0.061, v + 0.025, 0.45 + h * 0.45);
    let shoot =
        oval(p, q, 0.104, 0.042) * fill(-v - 0.15) + line(u, 0.011) * fill(-v) * fill(y - 0.35);
    let seed = oval(u, y - 0.35, 0.083, 0.052);
    (
        0.08 + 0.17 * fade(v, 0.4) + shoot + seed * 0.3,
        seed + 0.5 * shoot * fade(q, 0.034) + 0.17 * fade(y - 0.36, 0.14),
    )
}

pub(super) fn mushroom(x: f32, y: f32, t: f32) -> Ink {
    let u = tile(x, 0.55);
    let z = (x - u) * 5. + t * 1.7;
    let h = 0.03 + 0.13 * z.sin();
    let v = y - h;
    let cap = oval(u, v, 0.25, 0.22) * fill(v - 0.03);
    let spots = oval(
        tile(u, 0.14),
        v + 0.11 - 0.04 * (u * 19.).cos(),
        0.035,
        0.036,
    );
    let trunk = fill(u.abs() - 0.047 - 0.19 * v) * fill(-v - 0.01) * fill(y - 0.39);
    let gills = oval(u, v - 0.03, 0.25, 0.05);
    (
        cap * (1. - spots) + gills * 0.4 + trunk * 0.24,
        trunk * 0.84 + cap * spots + gills * (0.48 + 0.36 * wave(73. * u + z)),
    )
}

pub(super) fn monstera(x: f32, y: f32, t: f32) -> Ink {
    let (x, y) = turn(x, y, 0.15 + 0.27 * (t * 0.85).sin());
    let w = 0.49 - 0.61 * (y + 0.07).powi(2) - 0.14 * y;
    let vein = y - 0.44 * x.abs() + 0.13 * x * x;
    let outline =
        fill(x.abs() - w) * fill(y - 0.4 + 0.2 * fade(x, 0.13)) * fill(-y - 0.46 + 0.49 * x.abs());
    let holes = oval(x.abs() - 0.21, tile(vein, 0.14), 0.058, 0.024)
        + line(tile(vein + 0.05, 0.14), 0.02) * fill(0.31 - x.abs());
    let leaf = outline * (1. - holes);
    (
        leaf * (0.59 + 0.3 * wave(5. * vein + t)),
        leaf * (0.6 * line(tile(vein, 0.14), 0.008) + 0.13) + line(x, 0.014) * fill(-y - 0.45),
    )
}

pub(super) fn wheat(x: f32, y: f32, t: f32) -> Ink {
    let x = x + 0.14 * (0.6 - y) * (t * 1.6 + 3. * x).sin();
    let u = tile(x, 0.24);
    let v = y + 0.1 + 0.104 * (13. * (x - u)).sin();
    let (p, q) = turn(u.abs() - 0.04, tile(v, 0.098), 0.57);
    let grains = oval(p, q, 0.029, 0.073) * fill(v.abs() - 0.24);
    let stalk = line(u, 0.009) * fill(-v - 0.27);
    (
        grains + 0.6 * stalk,
        grains * wave(7. * v + t * 2.5)
            + 0.3 * stalk
            + line(u, 0.005) * fill((v + 0.26).abs() - 0.13),
    )
}

pub(super) fn citrus(x: f32, y: f32, t: f32) -> Ink {
    let p = tile(x + 0.097 * t, 0.76);
    let q = y - 0.081 * (t * 2. + (x + 0.097 * t - p) * 3.).sin();
    let r = len(p, q);
    let slice = (q.atan2(p) + t * 0.44) * 5.;
    let membrane = line(slice.sin() * r, 0.056);
    let pulp = fill(r - 0.277);
    (
        pulp * (1. - 0.82 * membrane) * (0.59 + 0.35 * wave(79. * r + 2. * slice))
            + line(r - 0.33, 0.019),
        line(r - 0.297, 0.021) + pulp * (0.08 + 0.71 * membrane) + oval(p, q, 0.044, 0.044),
    )
}

pub(super) fn cherry(x: f32, y: f32, t: f32) -> Ink {
    let (u, v) = turn(x, y + 0.4, 0.32 * (1.85 * t).sin());
    let d = 0.205 + 0.044 * (3.7 * t).cos();
    let p = u.abs() - d;
    let q = v - 0.54;
    let fruit = oval(p, q, 0.212, 0.199);
    let twig = line(segment(u.abs(), v, d, 0.51), 0.014);
    let (s, z) = turn(u - 0.145, v - 0.023, -0.19);
    (
        0.16 * fade(len(p, q), 0.54) + fruit * (0.66 + 0.29 * fade(q + 0.05, 0.24)),
        twig * (1. - fruit)
            + oval(s, z, 0.18, 0.063)
            + 0.77 * oval(p + 0.071, q + 0.076, 0.048, 0.029),
    )
}

pub(super) fn cactus(x: f32, y: f32, t: f32) -> Ink {
    let x = x - 0.076 * (t * 1.36).sin() * (0.59 - y);
    let p = x.abs();
    let side = y + 0.06 + 0.08 * x;
    let body = fill(segment(x, y + 0.26, 0., 0.8) - 0.138)
        .max(fill(segment(p - 0.32, side, 0., 0.186) - 0.079))
        .max(fill(segment(p - 0.32, side - 0.18, -0.28, 0.045) - 0.079));
    let (u, v) = turn(x, y + 0.387, 0.45 * t.sin());
    let blossom =
        fill(len(u, v) - 0.087 - 0.021 * (5. * v.atan2(u)).cos() - 0.031 * (2. * t).sin());
    let spines = oval(
        tile(p, 0.082),
        tile(y + 0.04 * (p * 39.).cos(), 0.113),
        0.013,
        0.021,
    );
    (
        body * (0.61 + 0.28 * (p * 54. + t * 1.4).cos()) + 0.19 * fade(x, 0.72),
        spines * body + 0.17 * body * wave(6. * y + t * 3.) + blossom,
    )
}

// Animaux
pub(super) fn jellyfish(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.18 * (t * 0.65).sin();
    let v = y + 0.07 + 0.094 * (2. * t).sin();
    let w = 0.31 + 0.058 * (2. * t).cos();
    let bell = oval(u, v, w, 0.235) * fill(v - 0.014 * (49. * u).cos());
    let d = u + 0.047 * (v * 13. - 3. * t + 7. * u).sin() * v * 5.;
    let arms = line(tile(d, 0.081), 0.013)
        * fill(d.abs() - 0.26)
        * fill(-v)
        * fill(v - 0.44 - 0.069 * (23. * d).cos());
    (
        0.17 * fade(u, 0.66) + bell * (0.6 + 0.4 * wave(38. * u + 6. * v)) + arms * 0.35,
        arms * 0.8
            + line(v - 0.014 * (49. * u).cos(), 0.017) * fill(u.abs() - w)
            + bell * fade(v + 0.17, 0.13),
    )
}

pub(super) fn shoal(x: f32, y: f32, t: f32) -> Ink {
    let mut fish = (0., 0.);
    for i in -1..=1 {
        let k = i as f32;
        let u = tile(x - 0.176 * t + 0.25 * k + 0.047 * k * t, 0.83);
        let v = y - 0.28 * k - 0.084 * (4. * x + 1.4 * t + k).sin();
        if v.abs() > 0.14 {
            continue;
        }
        let body = oval(u, v, 0.196, 0.099);
        let tail = fill((v + 0.029 * (6. * t + k).sin()).abs() + 0.75 * (u + 0.133))
            * rect(u + 0.212, v, 0.078, 0.127);
        let eye = oval(u - 0.121, v + 0.022, 0.022, 0.022);
        fish.0 += body * (1. - eye) * (0.54 + 0.4 * wave(43. * u)) + tail * 0.47;
        fish.1 += tail + 0.68 * body * (1. - eye) * wave(4. * k + u * 9. + 0.6) + 0.3 * eye;
    }
    fish
}

pub(super) fn ray(x: f32, y: f32, t: f32) -> Ink {
    let v = y + 0.05 + 0.073 * t.sin();
    let p = x.abs();
    let q = v + 0.36 * p * (1.85 * t - p * 4.).sin();
    let wing = fill((q - 0.09 * p).abs() - 0.254 + 0.37 * p) * fill(p - 0.67);
    let tail = line(x - 0.072 * v * (11. * v - 3. * t).sin(), 0.012) * fill(0.15 - v);
    (
        wing * (0.94 - p) + tail,
        wing * (0.14
            + 0.7 * fade(q + 0.21 - 0.27 * p, 0.1)
            + 0.42 * oval(tile(p, 0.095), q + 0.04, 0.021, 0.021))
            + oval(p - 0.067, q + 0.148, 0.023, 0.024),
    )
}

pub(super) fn caterpillar(x: f32, y: f32, t: f32) -> Ink {
    let u = x + 0.13 * (t * 0.82).sin();
    let mut body: f32 = 0.;
    let mut spots: f32 = 0.;
    for i in 0..6 {
        let k = i as f32;
        let p = u + 0.42 - 0.156 * k;
        let q = y - 0.084 + 0.25 * wave(3. * t - 1.22 * k);
        body = body.max(oval(p, q, 0.115, 0.117) * (0.57 + 0.07 * k));
        spots = spots.max(oval(p + 0.01, q - 0.005, 0.04, 0.046));
        if i == 5 {
            spots += line(segment(p, q + 0.09, 0.065, -0.122), 0.011)
                + oval(p - 0.065, q + 0.21, 0.026, 0.025);
        }
    }
    (body, spots)
}

pub(super) fn snail(x: f32, y: f32, t: f32) -> Ink {
    let u = x + 0.12 + 0.2 * (t * 0.68).cos();
    let v = y + 0.06 + 0.021 * (t * 3.).sin();
    let r = len(u, v);
    let shell = fill(r - 0.263);
    let spiral = tile(r - 0.024 * (v.atan2(u) + 0.33 * t), TAU * 0.024);
    let foot = oval(
        u - 0.1,
        y - 0.191 - 0.013 * (19. * u - 4. * t).sin(),
        0.47,
        0.088,
    );
    let p = u - 0.419;
    let head = oval(p, y - 0.11, 0.11, 0.137);
    let stalk = line(segment(p.abs() - 0.042, y, 0.044, -0.142), 0.009);
    (
        shell * (0.63 + 0.37 * line(spiral, 0.027)),
        foot + head
            + stalk
            + oval(p.abs() - 0.086, y + 0.142, 0.025, 0.03)
            + shell * 0.41 * line(spiral, 0.012),
    )
}

pub(super) fn frog(x: f32, y: f32, t: f32) -> Ink {
    let y = y + 0.047 * (t * 1.43).sin();
    let p = x.abs() - 0.244;
    let q = y + 0.106;
    let face = oval(x, y - 0.13, 0.498, 0.263).max(oval(p, q, 0.194, 0.205));
    let eye = oval(p, q, 0.146, 0.147 - 0.129 * wave(t * 1.53).powi(12));
    let pupil = oval(
        (x.abs() - 0.244) * x.signum() - 0.041 * t.sin(),
        q - 0.021 * (2. * t).cos(),
        0.083,
        0.053,
    );
    let smile = line(y - 0.212 + 0.57 * x * x, 0.013) * fill(x.abs() - 0.29);
    (
        face * (1. - eye) * (1. - smile),
        eye * (1. - pupil)
            + face * 0.22 * fade(y - 0.25, 0.16)
            + 0.72 * oval(p + 0.04, q + 0.043, 0.023, 0.025),
    )
}

pub(super) fn owl(x: f32, y: f32, t: f32) -> Ink {
    let (x, y) = turn(x, y, 0.25 * (t * 0.93).sin());
    let p = x.abs() - 0.218;
    let mask = oval(x, y - 0.022, 0.48, 0.37).max(fill(
        (y + 0.37).abs() * 0.53 + (x.abs() - 0.34).abs() - 0.116,
    ));
    let eye = len(p, y + 0.029);
    let beak = fill(x.abs() + 0.64 * (y - 0.126).abs() - 0.075);
    let brow = fill(-y - 0.088 - 0.53 * p);
    (
        mask * (1. - fill(eye - 0.176) * brow) * (0.64 + 0.32 * wave(51. * y + 15. * x.abs())),
        line(eye - 0.137 - 0.017 * wave(2. * t), 0.043) * brow
            + beak
            + oval(p + 0.03, y + 0.052, 0.022, 0.025),
    )
}

pub(super) fn ladybug(x: f32, y: f32, t: f32) -> Ink {
    let (u, v) = turn(
        x + 0.31 * (t * 0.67).sin(),
        y + 0.071 * (t * 2.).cos(),
        0.32 * (t * 1.34).sin(),
    );
    let shell = oval(u, v, 0.212, 0.244);
    let spots = oval(u.abs() - 0.109, tile(v, 0.135), 0.043, 0.042);
    let head = oval(u, v + 0.207, 0.126, 0.112);
    let legs =
        line(tile(v + 0.04 * (t * 5. + u * 12.).sin(), 0.125), 0.011) * rect(u, v, 0.29, 0.169);
    (
        shell * (1. - spots) * fill(0.011 - u.abs()) * (1. - 0.9 * head),
        head * 0.62
            + legs * (1. - shell)
            + oval(u.abs() - 0.054, v + 0.256, 0.023, 0.024)
            + 0.12 * fade(v, 0.36),
    )
}

pub(super) fn flock(x: f32, y: f32, t: f32) -> Ink {
    let mut birds: f32 = 0.;
    let mut light: f32 = 0.;
    for i in -2..=2 {
        let f = i as f32;
        let p = tile(x - 0.18 * t + 0.31 * f.abs(), 1.72);
        let v = y - 0.174 * f - 0.055 * (t * 1.5 + f).sin();
        let q = v + p.abs() * (0.82 * (t * 3. + f).cos() + 0.14) - 2.1 * p * p;
        let wing = line(q, 0.024 - 0.086 * p.abs()) * fill(p.abs() - 0.162);
        birds = birds.max(wing);
        light = light.max(fade(q, 0.16) * fade(p, 0.28));
    }
    (0.62 * light + 0.08, birds)
}

pub(super) fn paw(x: f32, y: f32, t: f32) -> Ink {
    let u = x + 0.16 * t;
    let p = tile(u, 0.36);
    let side = (((u - p) / 0.36) * PI).cos();
    let q = y * side - 0.105;
    let pad = oval(p + 0.019, q, 0.074, 0.094);
    let toes = oval(
        p - 0.076 + 0.047 * (q * 15.).powi(2) * 0.42,
        q,
        0.034,
        0.035,
    )
    .max(oval(p - 0.057, q.abs() - 0.055, 0.037, 0.033))
    .max(oval(p + 0.01, q.abs() - 0.115, 0.035, 0.033));
    let mark = (pad + toes) * (0.73 + 0.27 * (u - p).cos());
    (mark * (0.6 + 0.4 * side), mark * (0.6 - 0.4 * side))
}

// Microcosmes et détails du vivant
pub(super) fn amoeba(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.17 * (t * 0.77).sin();
    let a = y.atan2(u);
    let d = len(u, y) - 0.29 - 0.05 * (5. * a + 1.4 * t).sin() - 0.053 * (3. * a - t).cos();
    let nucleus = len(u - 0.092 * t.cos(), y - 0.085 * t.sin());
    let vacuoles = oval(
        tile(u + 0.08 * y, 0.158),
        tile(y + 0.04 * t.sin(), 0.13),
        0.031,
        0.028,
    );
    (
        fade(d, 0.055) + fill(d) * (0.29 + 0.16 * vacuoles),
        fade(nucleus, 0.159) + line(nucleus - 0.093, 0.015) + 0.3 * vacuoles * fill(d),
    )
}

pub(super) fn mitosis(x: f32, y: f32, t: f32) -> Ink {
    let gap = 0.43 * wave(1.3 * t);
    let r = len(x.abs() - gap, y);
    let d = r - 0.214 - 0.097 * fade(gap, 0.46) - 0.08 * fade(x, 0.21);
    let core = len(x.abs() - gap, y - 0.044 * (4. * t).sin() * x.signum());
    (
        fill(d) * (0.23 + 0.48 * fade(d, 0.08)),
        line(d, 0.013) + fade(core, 0.157) + fill(core - 0.064) * 0.56,
    )
}

pub(super) fn bacilli(x: f32, y: f32, t: f32) -> Ink {
    let v = y + 0.092 * t + 0.04 * (7. * x + 0.7 * t).sin();
    let q = tile(v, 0.314);
    let row = v - q;
    let p = tile(x + 0.3 * row + 0.076 * (t + 7. * row).sin(), 0.417);
    let (p, q) = turn(p, q, 0.78 * (8. * row + t * 0.88).sin());
    let d = len((p.abs() - 0.077).max(0.), q);
    let spores = oval(tile(p, 0.065), q, 0.016, 0.021) * fill(p.abs() - 0.105);
    let rod = fill(d - 0.062);
    let s = wave(7. * row + 1.5 * t);
    (
        0.093 + rod * (0.32 + 0.58 * s) + spores * 0.43,
        rod * (0.88 - 0.63 * s) + line(d - 0.061, 0.008) * 0.42,
    )
}

pub(super) fn neuron(x: f32, y: f32, t: f32) -> Ink {
    let p = x.abs() - 0.44;
    let q = y + 0.049 * (11. * x + t).sin();
    let soma = len(p, q);
    let twig = tile(q - 0.35 * p, 0.16);
    let branches = line(twig + 0.04 * (24. * p).sin(), 0.009) * fill(-p) * fill(q.abs() - 0.16 - p);
    let axon = line(q, 0.019) * fill(p);
    let spike = fade(tile(x - 0.49 * t, 1.49), 0.23);
    let nerve = branches + axon + fill(soma - 0.094);
    (
        nerve * 0.71 + fade(soma, 0.3),
        spike * (0.3 * fade(q, 0.27) + nerve) + line(soma - 0.104, 0.017) + 0.14 * branches,
    )
}

pub(super) fn anemone(x: f32, y: f32, t: f32) -> Ink {
    let v = y - 0.31;
    let r = len(x, v);
    let a = x.atan2(-v);
    let strand = a + 0.18 * r * (t * 2.4 + 8. * r + 3. * a).sin();
    let g = tile(strand, 0.194);
    let h = 0.48 + 0.135 * (9. * (strand - g) + t * 1.9).sin();
    let spread = fill(strand.abs() - 1.47);
    let arm = line(g * r, 0.024) * fill(r - h) * spread;
    let end = oval(g * r, r - h, 0.044, 0.044) * spread;
    (
        arm * (0.45 + 0.92 * r) + 0.65 * oval(x, v, 0.27, 0.123),
        end + 0.38 * arm * wave(19. * r - 3. * t),
    )
}

pub(super) fn iris(x: f32, y: f32, t: f32) -> Ink {
    let h = 0.36 - 0.26 * wave(t * 1.13).powi(16);
    let lid = y.abs() - h * (1. - (x / 0.72).powi(2));
    let eye = fill(lid);
    let x = x - 0.19 * (1.28 * t).sin();
    let y = y - 0.064 * (0.68 * t).sin();
    let r = len(x, y);
    let theta = y.atan2(x);
    let fibers = wave(theta * 37. + 5. * (13. * theta).sin() + 6. * r);
    let disk = eye * fill(r - 0.31) * fill(0.118 + 0.042 * wave(t * 2.) - r);
    (
        line(lid, 0.016) * fill(x.abs() - 0.728)
            + disk * (0.52 + 0.48 * fibers)
            + 0.16 * eye * fill(0.31 - r),
        eye * (0.9 * fade(r - 0.159, 0.137) * disk
            + 0.17 * fill(0.31 - r)
            + oval(x + 0.113, y + 0.104, 0.058, 0.054)),
    )
}

pub(super) fn plankton(x: f32, y: f32, t: f32) -> Ink {
    let u = x + 0.071 * t + 0.056 * (8. * y + t).sin();
    let v = y - 0.058 * t + 0.037 * (x * 7. + t).cos();
    let p = tile(u, 0.249);
    let q = tile(v, 0.194);
    let phase = 12. * (u - p) + 17. * (v - q);
    let d = len(p, q);
    let cell = fill(d - 0.017 - 0.041 * wave(phase + t));
    let halo = fade(d, 0.1) * wave(phase + 2.5 * t);
    let cilia = line(d - 0.077, 0.007) * wave(8. * q.atan2(p) + 4. * t);
    (
        halo + 0.66 * cilia + 0.14,
        cell * (0.51 + 0.48 * wave(phase - t)) + halo * 0.48,
    )
}

pub(super) fn feather(x: f32, y: f32, t: f32) -> Ink {
    let (p, q) = turn(x, y + 0.079 * (1.68 * t).sin(), 0.39 + 0.18 * t.sin());
    let v = q + 0.36 * p * p - 0.056 * (6. * p + t * 2.).sin();
    let w = 0.216 * (1. - ((p - 0.044) / 0.584).powi(2));
    let vane = fill(v.abs() - w) * fill(-p - 0.434);
    let barbs = tile(p - 0.57 * v.abs() - 0.55 * v * v, 0.045);
    let spine = line(v, 0.012) * fill(p.abs() - 0.628);
    (
        vane * (0.28 + 0.6 * line(barbs, 0.014)),
        spine + vane * (0.51 * fade(w - v.abs(), 0.116) + 0.17),
    )
}

pub(super) fn scales(x: f32, y: f32, t: f32) -> Ink {
    let v = y + 0.047 * (x * 6. + 1.58 * t).cos();
    let p = tile(x, 0.262);
    let q = tile(v, 0.246);
    let d1 = len(p, q + 0.117) - 0.145;
    let d2 = len(0.131 - p.abs(), q) - 0.145;
    let front = fill(d1) * fill(-q - 0.095);
    let rim = |w| fade(d2, w) * (1. - front) + fade(d1, w) * front;
    let shine = wave(5. * x + 4. * y - 2.3 * t);
    (
        0.26 + 0.55 * rim(0.115),
        rim(0.045) * (0.5 + 0.5 * shine) + 0.45 * shine,
    )
}

pub(super) fn coral(x: f32, y: f32, t: f32) -> Ink {
    let x = x + 0.038 * (7. * y + 1.5 * t).cos();
    let p = tile(x, 0.47);
    let q = y + 0.121 * (7. * (x - p)).sin();
    let side = p.abs();
    let mut trunk = fill(segment(p, q + 0.239, 0., 0.8) - 0.041);
    let mut tips = oval(p, q + 0.243, 0.061, 0.063);
    for i in 0..2 {
        let z = q - 0.26 * i as f32;
        let width = 0.125 + 0.057 * i as f32;
        trunk = trunk
            .max(fill(segment(side, z - 0.135, width, -0.124) - 0.026))
            .max(fill(segment(side - width, z - 0.01, 0.017, -0.144) - 0.024));
        tips += oval(side - width - 0.017, z + 0.134, 0.041, 0.047);
    }
    (
        trunk * (0.68 + 0.31 * wave(7. * q + 3. * t)),
        tips + 0.25 * trunk * wave(28. * x),
    )
}
