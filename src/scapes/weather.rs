//! Nuages, pluie, neige et vent.
use super::*;

pub(super) fn cumulus(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for j in 0..3 {
        let k = j as f32;
        let q = 3.2 * x - 0.26 * t - 0.113 * t * k + 0.29 * k;
        let dome = (0.25 - sq(cell(q))).max(0.).sqrt();
        let top = 0.39 + 0.22 * k - 0.36 * dome + 0.046 * swell(4. * q);
        let shade = 0.52 + 0.51 * glow(y - top, 0.099) + 0.14 * wave(q * 7.);
        s = s.over(
            ink(0.28 + 0.29 * glow(y - top, 0.18) + 0.12 * k, shade),
            edge(top - y, 0.021),
        );
    }
    s
}

pub(super) fn cirrus(x: f32, y: f32, t: f32) -> Ink {
    let q = x - 0.14 * t;
    let z = y + 0.16 * swell(3. * q) - 0.24 * x;
    let strands = wave(74. * z + 2. * swell(9. * q + 3. * y));
    let wisps = glow(z - 0.22, 0.18) + glow(z - 0.59, 0.088);
    sky(x, y, t).plus(ink(
        0.86,
        wisps * (0.16 + 0.41 * sq(strands)) * wave(5. * q + 8. * y),
    ))
}

pub(super) fn mammatus(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for j in 0..3 {
        let k = j as f32;
        let q = x * (5. + k) - (0.21 + 0.091 * k) * t + 0.53 * k;
        let z = (y - 0.51 + 0.161 * k) * 2.54;
        let bulb = len(cell(q), z);
        let light =
            0.25 + 0.51 * glow(bulb - 0.47, 0.14) + 0.19 * (cell(q) * std::f32::consts::TAU).sin();
        s = s.over(ink(0.67 - 0.19 * k, light), edge(bulb - 0.549, 0.046));
    }
    s
}

pub(super) fn rainbow(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let r = dist(u + 0.044 * (0.61 * t).sin(), y - 0.96);
    let arc = glow(r - 0.676, 0.12);
    let hue = sat((r - 0.573) * 4.9);
    let band = edge((r - 0.676).abs() - 0.111, 0.017);
    let color = ink(hue, 0.94 + 0.23 * wave(178. * r));
    let green = (1. - (2. * hue - 1.).abs()) * 0.37;
    let horizon = 0.88 + 0.049 * swell(14. * x - 0.39 * t);
    sky(x, y, t)
        .plus(ink(0.43, 0.27 * arc))
        .over(color.plus(ink(0.47, green)), 0.84 * band)
        .over(
            ink(0.22, 0.4 + 0.34 * glow(y - horizon, 0.046)),
            fill(horizon - y),
        )
}

pub(super) fn tornado(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let dx = u - 0.16 * swell(4. * y + 0.72 * t);
    let w = 0.026 + 0.43 * sq(1. - y);
    let d = dx.abs() - w;
    let ground = glow(y - 0.881, 0.06);
    let cloud = fill(y - 0.21 - 0.046 * swell(11. * x + t));
    let rope = wave(64. * y + 1.56 * swell(16. * x - 2.6 * t));
    let funnel = ink(0.19, 0.22 + 0.31 * rope + 0.22 * glow(d, 0.026));
    sky(x, y, t)
        .over(funnel, edge(d, 0.026).max(cloud))
        .over(ink(0.46, 0.41), fill(0.91 - y))
        .plus(ink(0.74, 0.48 * ground * wave(34. * x + 3. * t)))
}

pub(super) fn thunder(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let arc = u + 0.12 * swell(y * 8. + 0.54 * t) + 0.027 * swell(24. * y + 0.76 * t);
    let branch = arc - 0.61 * (y - 0.39) - 0.034 * swell(46. * y);
    let storm = 0.23 + 0.068 * swell(11. * x - 0.51 * t);
    let charge = 0.22 + 0.69 * sq(wave(1.53 * t));
    let bolt = glow(arc, 0.013) + 0.6 * glow(branch, 0.01) * edge((y - 0.54).abs() - 0.15, 0.046);
    let bolts = (bolt + 0.48 * glow(arc, 0.061)) * charge;
    ink(0.08, 0.17 + 0.35 * glow(y - storm, 0.19))
        .plus(ink(
            0.97,
            bolts * edge(storm - y, 0.094) * edge(y - 0.91, 0.089),
        ))
        .over(ink(0.06, 0.18), fill(0.901 + 0.052 * swell(16. * x) - y))
}

pub(super) fn snow(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for j in 0..3 {
        let k = j as f32;
        let row = y * (10. - 2. * k) - t * (1. + 0.38 * k);
        let q = x * (17. - 3. * k) - 0.54 * t + 0.48 * row.floor() + 0.29 * (row + t).sin();
        let seed = hash(q.floor(), row.floor());
        let d = len(
            cell(q) + 0.27 * (seed * 31.).sin(),
            cell(row) + 0.42 * (seed - 0.5),
        );
        s = s.plus(ink(
            0.96,
            0.8 * glow(d, 0.051 + 0.022 * k) * edge(d - 0.245, 0.092),
        ));
    }
    let drift = 0.79 + 0.068 * swell(x * 6. + 0.32 * t);
    s.over(
        ink(0.81, 0.77 + 0.33 * glow(y - drift, 0.067)),
        fill(drift - y),
    )
}

pub(super) fn inversion(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for j in 0..3 {
        let k = j as f32;
        let ridge = 0.28 + 0.21 * k + 0.16 * swell(8. * x + k * 4.);
        let cloud = 0.45
            + 0.192 * k
            + 0.057 * swell(9. * x - t * (0.51 + 0.12 * k) + k)
            + 0.027 * swell(31. * x - t);
        s = s.over(ink(0.08, 0.41 - 0.14 * k), fill(ridge - y)).over(
            ink(0.67, 0.55 + 0.53 * glow(y - cloud, 0.096)),
            edge(cloud - y, 0.034),
        );
    }
    s
}

pub(super) fn dust(x: f32, y: f32, t: f32) -> Ink {
    let d = x - 0.42 - 0.21 * (0.73 * t).sin() - 0.31 * y + 0.061 * swell(y * 13. + 0.6 * t);
    let eddy = wave(23. * x - 2. * t + 2. * swell(11. * y + 0.61 * t));
    let wall = ink(
        0.18 + 0.38 * glow(d, 0.15),
        0.32 + 0.27 * eddy + 0.37 * glow(d, 0.084),
    );
    sky(x, y, t).over(wall, edge(d, 0.073)).plus(ink(
        0.9,
        0.37 * glow(y - 0.85, 0.112) * wave(41. * y + 5. * x - t),
    ))
}

pub(super) fn hail(x: f32, y: f32, t: f32) -> Ink {
    let q = 13. * x - 0.72 * y;
    let seed = hash(q.floor(), 3.);
    let age = repeat(t * (0.58 + 0.32 * seed) + seed * 7.);
    let altitude = if age < 0.63 {
        sq(age / 0.63)
    } else {
        1. - 0.32 * (1. - sq((age - 0.815) / 0.185))
    };
    let d = dist(cell(q) / 13., y - 0.807 * altitude);
    let floor = 0.81 + 0.031 * swell(12. * x);
    let splash = glow(y - floor, 0.037) * glow(age - 0.63, 0.034) * glow(cell(q), 0.27);
    let fade = edge((age - 0.5).abs() - 0.44, 0.057) * edge(cell(q).abs() - 0.37, 0.12);
    sky(x, y, t)
        .over(ink(0.07, 0.21 + 0.12 * wave(45. * y + t)), fill(floor - y))
        .plus(ink(1., fade * (1.12 * glow(d, 0.017) + 0.66 * splash)))
}

pub(super) fn virga(x: f32, y: f32, t: f32) -> Ink {
    let top = 0.31 + 0.06 * swell(11. * x - 0.57 * t);
    let z = y - top;
    let shear = x - 0.13 * swell(5. * z + 0.48 * t);
    let strands = sq(wave(81. * shear + 2. * swell(13. * x + t)));
    let curtain = glow(z - 0.13, 0.25) * wave(14. * shear + t);
    sky(x, y, t)
        .over(ink(0.07, 0.26 + 0.22 * glow(z, 0.074)), edge(z, 0.024))
        .plus(ink(
            0.93,
            curtain * (0.25 + 0.68 * strands) * edge(-z, 0.047),
        ))
}

pub(super) fn sundogs(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let dx = u - 0.14 * (0.53 * t).sin();
    let dy = y - 0.48 - 0.077 * (0.71 * t).cos();
    let r = dist(dx, dy);
    let halo = glow(r - 0.407, 0.022);
    let spots = glow(dist(dx.abs() - 0.254, dy), 0.056);
    let pillar = glow(dy, 0.023) * glow(dx, 0.38);
    sky(x, y, t).plus(ink(
        0.82,
        0.91 * glow(r, 0.08) + 0.36 * halo + 0.78 * spots + 0.24 * pillar,
    ))
}

pub(super) fn lenticular(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let ridge = 0.59 + 0.86 * u.abs() + 0.033 * swell(15. * x);
    let mut s = sky(x, y, t).over(
        ink(0.06, 0.31 + 0.47 * glow(y - ridge, 0.046)),
        fill(ridge - y),
    );
    for j in 0..3 {
        let k = j as f32;
        let dx = u + 0.145 * (0.77 * t + k).sin();
        let dy = y - 0.22 - 0.136 * k + 0.023 * (1.23 * t + 5. * x).sin();
        let lens = len(dx * (2.6 + 0.57 * k), dy * 11.);
        s = s.over(
            ink(
                0.84,
                0.56 + 0.52 * edge(dy, 0.022) + 0.16 * glow(lens - 1., 0.17),
            ),
            edge(lens - 1., 0.074),
        );
    }
    s
}

pub(super) fn hurricane(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = 1.6 * u + 0.093 * (0.51 * t).sin();
    let dy = v + 0.076 * (0.66 * t).cos();
    let r = len(dx, dy);
    let phi = dy.atan2(dx) - 0.46 * t;
    let arms = wave(5. * phi + 18. * r + 1.35 * (7. * phi + 27. * r).sin());
    let bands = wave(11. * phi + 61. * r + 2.4 * arms);
    let cloud = glow(r - 0.18, 0.37) * (0.42 + 0.32 * arms + 0.25 * bands);
    let eye = edge(0.081 - r, 0.016);
    ink(0.06, 0.21).plus(ink(0.81, cloud * eye + 0.48 * glow(r - 0.112, 0.035)))
}
