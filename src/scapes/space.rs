//! Ciel nocturne et espace.
use super::*;

pub(super) fn milky_way(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let z = v + 0.69 * u + 0.056 * swell(6. * x + 0.33 * t);
    let dust = wave(24. * y + 3. * swell(16. * x + 0.54 * t) + swell(23. * y - 0.64 * t));
    let spine = glow(z, 0.139) * (0.36 + 0.45 * dust)
        - 0.24 * glow(z + 0.031 * swell(17. * x - 0.39 * t), 0.027);
    stars(x, y, t)
        .plus(ink(0.11 + 0.71 * dust, spine))
        .plus(stars(x * 1.73, y * 1.73, t + 0.67))
}

pub(super) fn dipper(x: f32, y: f32, t: f32) -> Ink {
    let v = y - 0.5;
    let mut s = stars(x, y, t);
    let mut prev: (f32, f32) = (0.118, 0.294);
    for (j, (cx, cy)) in [
        (0.118, 0.294),
        (0.235, 0.244),
        (0.34, 0.324),
        (0.46, 0.429),
        (0.56, 0.683),
        (0.77, 0.655),
        (0.854, 0.387),
        (0.46, 0.429),
    ]
    .into_iter()
    .enumerate()
    {
        let (dx, dy) = (cx - prev.0, cy - prev.1);
        let k = sat(((x - prev.0) * dx + (y - prev.1) * dy) / (sq(dx) + sq(dy) + 0.000001));
        let d = dist(x - prev.0 - k * dx, y - prev.1 - k * dy);
        let glint = wave(1.8 * t - j as f32 * 0.84);
        let star = glow(dist(x - cx, y - cy), 0.017 + 0.018 * glint);
        s = s.plus(ink(
            0.84,
            0.46 * glow(d, 0.009) + star * (0.81 + 0.52 * glint),
        ));
        prev = (cx, cy);
    }
    s.plus(ink(
        0.36,
        0.21 * glow(v - 0.22 * (0.84 * t + 3. * x).sin(), 0.12),
    ))
}

pub(super) fn meteors(x: f32, y: f32, t: f32) -> Ink {
    let mut s = stars(x, y, t);
    for j in 0..4 {
        let k = j as f32;
        let age = repeat(0.36 * t + 0.261 * k);
        let head = 0.94 - 0.79 * age + 0.17 * (7.1 * k).sin();
        let d = x - head;
        let length = 0.19 + 0.07 * (3.8 * k).cos();
        let path = y - 0.06 - 0.2 * k - 0.75 * age + (0.83 + 0.19 * k) * d;
        let trail = glow(path, 0.009) * sat(1. - d / length) * edge(-d, 0.009);
        let flare = glow(dist(d, path), 0.029);
        s = s.plus(ink(
            0.92,
            (trail * 0.87 + flare * 1.21) * edge((age - 0.5).abs() - 0.361, 0.12),
        ));
    }
    s
}

pub(super) fn nebula(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let z = swell(x * 8. - 0.37 * t + 1.12 * swell(5. * y + 0.25 * t));
    let h = swell(y * 6. + z + 0.25 * t) + 0.42 * swell(16. * x + 4. * y - 0.4 * t);
    let rim = glow(h - 0.22, 0.28);
    let cloud = glow(h + 0.64, 0.93) * glow(dist(u, v), 0.59);
    stars(x, y, t).plus(ink(0.48 + 0.44 * z, 0.49 * rim + 0.57 * cloud))
}

pub(super) fn galaxy(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = u * 1.6;
    let z = v - 0.31 * u;
    let r = len(dx, z * 6.);
    let back = glow(r, 0.46) * (0.65 + 0.23 * wave(32. * x + 3. * swell(y * 22. + 0.81 * t)));
    let dust = glow(z + 0.017 * swell(8. * x + 0.72 * t), 0.019);
    let bulge = glow(len(dx, z * 1.29), 0.121);
    stars(x, y, t).plus(ink(
        0.23 + 0.77 * glow(r, 0.3),
        (0.93 * back + bulge) * (1. - 0.81 * dust),
    ))
}

pub(super) fn gravity(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = 1.6 * u;
    let z = v + 0.22 * u;
    let r = len(dx, z);
    let disk = len(dx, 5. * z);
    let trail = 0.6 + 0.37 * wave(28. * disk - 2. * t + 2. * (5. * z).atan2(dx));
    let ring = glow(r - 0.234, 0.032) * (0.64 + 0.52 * wave(4. * z.atan2(dx) - 1.1 * t));
    let near = edge(-z, 0.019);
    let stream = glow(disk - 0.36, 0.16) * trail * near.max(fill(0.21 - r));
    stars(x, y, t)
        .over(ink(0., 0.016), fill(r - 0.227))
        .plus(ink(0.56, ring))
        .plus(ink(
            0.18 + 0.76 * trail,
            stream + 0.49 * glow(z, 0.011) * fill(0.23 - r),
        ))
}

pub(super) fn binary(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let angle = 0.83 * t;
    let dx = 0.18 * angle.cos();
    let dy = 0.21 * angle.sin();
    let hot = dist(u - dx, v - dy);
    let cool = dist(u + dx, v + dy);
    let bridge = glow(hot + cool - 2. * dist(dx, dy), 0.038);
    stars(x, y, t)
        .plus(ink(0.5, 0.5 * bridge))
        .plus(ink(
            0.02,
            0.88 * glow(cool, 0.16) + 0.51 * fill(cool - 0.121),
        ))
        .plus(ink(
            0.98,
            0.91 * glow(hot, 0.104) + 0.49 * fill(hot - 0.074),
        ))
}

pub(super) fn cluster(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = u + 0.056 * (0.73 * t).sin();
    let d = dist(dx, v);
    let magnify = 1. + 1.32 * glow(d, 0.23);
    let dots = stars(dx * magnify + 1., v * magnify + 1., t);
    let dust = stars(dx * 2. + 1., v * 2. + 1., t + 0.5);
    stars(x, y, t)
        .plus(ink(0.7, 0.65 * glow(d, 0.127) + 0.29 * glow(d, 0.33)))
        .plus(ink(
            0.41,
            (dots.0 + dots.1 + dust.0 + dust.1) * 1.63 * glow(d, 0.39),
        ))
}

pub(super) fn pulsar(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = u * 1.6;
    let r = len(dx, v);
    let axis = dx - 0.67 * v * (1.14 * t).sin();
    let beam = glow(axis, 0.021 + 0.125 * r) * (0.63 + 0.28 * wave(25. * v + 3. * t));
    let wind = len(dx, v * 3. + dx * 0.61);
    let bow = glow(wind - 0.26, 0.049) * (0.31 + 0.29 * wave(17. * x + t));
    stars(x, y, t).plus(ink(0.83, beam + bow + glow(r, 0.088)))
}

pub(super) fn supernova(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = u * 1.6;
    let r = len(dx, v);
    let a = v.atan2(dx);
    let gas =
        0.033 * (7. * a + t).sin() + 0.028 * (13. * a - 0.7 * t).cos() + 0.021 * (23. * a).sin();
    let phase = repeat(0.137 * t + 0.265);
    let shell =
        glow(r - 0.1 - 0.56 * phase - gas, 0.037) * edge((phase - 0.5).abs() - 0.292, 0.206);
    let filaments = sq(wave(
        17. * a + 6. * r - t + 1.13 * (9. * a + 0.53 * t).sin(),
    )) * 0.59
        * glow(r - 0.274 + gas, 0.142);
    stars(x, y, t)
        .plus(ink(0.23, 0.79 * shell + filaments))
        .plus(ink(
            0.91,
            0.93 * glow(r, 0.061) + 0.46 * glow(r - 0.19 - gas, 0.049),
        ))
}

pub(super) fn asteroids(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let mut s = stars(x, y, t);
    for j in 0..2 {
        let k = j as f32;
        let row = (v + 0.42 * u) * 3.6 + 0.5;
        let col = x * (8. - 3. * k) + row.floor() * 0.32 + t * (0.29 + 0.36 * k);
        let seed = hash(col.floor(), row.floor() + 5. * k);
        let dx = cell(col);
        let dy = cell(row) + 0.15 * (seed * 18.).sin();
        let angle = dy.atan2(dx) + seed * 41. + t;
        let radius = len(dx, dy * 1.21);
        let r =
            radius - (0.16 + 0.13 * k) * seed - 0.037 * (5. * angle).sin() * sat(radius / 0.084);
        let shape = edge(r, 0.032)
            * edge((row - 0.5).abs() - 1.48, 0.22)
            * edge(cell(row).abs() - 0.43, 0.066);
        s = s.over(
            ink(
                seed,
                0.21 + 0.54
                    * edge(
                        dy + dx - 0.022 * wave(angle * 4.) * sat(radius / 0.084),
                        0.066,
                    )
                    + 0.27 * glow(r, 0.039),
            ),
            shape,
        );
    }
    s
}

pub(super) fn jovian(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = 1.6 * u + 0.31 * (t * 0.49).cos();
    let dy = (v - 0.046) * 1.51;
    let r = len(dx, dy);
    let curl = glow(r, 0.25);
    let angle = dy.atan2(dx) + 3. * curl - 0.85 * t;
    let z = v + 0.029 * swell(x * 11. + 0.62 * t) + 0.16 * curl * angle.sin();
    let clouds = 0.64 + 0.23 * wave(35. * z + swell(12. * z - 0.38 * t)) + 0.11 * wave(115. * z);
    let storm = ink(
        0.88,
        0.68 + 0.22 * wave(73. * r + 2. * angle) + 0.36 * glow(r - 0.16, 0.041),
    );
    ink(0.23 + 0.25 * swell(15. * z), clouds).over(storm, edge(r - 0.187, 0.024))
}

pub(super) fn craters(x: f32, y: f32, t: f32) -> Ink {
    let dx = (x - 0.53) * 1.6;
    let dy = y - 0.77;
    let radius = len(dx, dy);
    let q = 7. * x + 0.16 * t;
    let z = 5. * y;
    let a = q + 0.54 * z.floor();
    let k = hash(a.floor(), z.floor());
    let bowl = len(
        cell(a) + 0.13 * (31. * k).sin(),
        cell(z) + 0.119 * (71. * k).cos(),
    ) - 0.052
        - 0.206 * k;
    let light = 0.41 + 0.41 * glow(radius - 0.577, 0.149) + 0.19 * wave(11. * x - 0.64 * t);
    let regolith = ink(
        0.71,
        light - 0.29 * edge(bowl, 0.039)
            + 0.36 * glow(bowl, 0.051) * edge(cell(a) + cell(z), 0.062),
    );
    stars(x, y, t).over(regolith, fill(radius - 0.581))
}

pub(super) fn sun(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let dx = 1.6 * u;
    let dy = y - 0.864;
    let r = len(dx, dy);
    let a = dy.atan2(dx);
    let granules =
        wave(39. * r + swell(13. * a - 0.97 * t) + swell(23. * x + t) + swell(21. * y - 0.83 * t));
    let jet = glow(r - 0.61 - 0.16 * sq(wave(13. * a + 0.68 * t)), 0.018) * glow(r - 0.64, 0.096);
    stars(x, y, t)
        .plus(ink(0.22, 0.73 * jet + 0.5 * glow(r - 0.59, 0.067)))
        .over(
            ink(
                0.19 + 0.56 * granules,
                0.72 + 0.23 * granules + 0.31 * glow(r - 0.59, 0.046),
            ),
            fill(r - 0.59),
        )
}

pub(super) fn earth(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = u * 1.6;
    let r = len(dx, v);
    let z = (0.2116 - r * r).max(0.).sqrt();
    let lon = dx.atan2(z) + 0.29 * t;
    let land = swell(3. * lon + 1.32 * swell(7. * v)) + 0.46 * swell(8. * lon + 23. * v);
    let cloud = glow(
        swell(8. * v + 2. * lon + 0.32 * t) + 0.46 * swell(15. * lon - 13. * v),
        0.19,
    );
    let light = 0.15 + 0.77 * edge(dx - 0.63 * z - 0.18 * v, 0.19);
    let globe = ink(0.82 * edge(land - 0.12, 0.19), light).plus(ink(0.45, light * 0.71 * cloud));
    stars(x, y, t)
        .over(globe, fill(r - 0.46))
        .plus(ink(0.17, 0.67 * glow(r - 0.456, 0.019)))
}

pub(super) fn trails(x: f32, y: f32, t: f32) -> Ink {
    let dx = (x - 0.427) * 1.6;
    let dy = y - 0.41;
    let r = len(dx, dy);
    let band = r * 35.;
    let k = hash(band.floor(), 1.);
    let a = dy.atan2(dx);
    let arc = sq(wave(a * 3. + 43. * k - 0.73 * t));
    let streak = glow(cell(band), 0.148) * arc;
    ink(k, 0.074 + 0.81 * streak + 0.55 * glow(r, 0.039))
        .over(ink(0.08, 0.12), fill(0.842 + 0.067 * swell(13. * x) - y))
}
