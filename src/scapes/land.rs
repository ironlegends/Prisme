//! Côtes, reliefs et villes.
use super::*;

pub(super) fn lighthouse(x: f32, y: f32, t: f32) -> Ink {
    let dx = x - 0.32;
    let h = 0.7 + 0.05 * swell(9. * x) - 0.09 * glow(dx, 0.14);
    let beam = (0.66 * t).sin() * 0.48;
    let tower = fill((dx.abs() - 0.015 - 0.05 * y).max(0.24 - y));
    let roof = fill(((dx.abs() - 0.054).max(0.25 - y)).max(y - 0.365));
    let lamp = dist(dx, y - 0.317);
    let s = sky(x, y, t)
        .over(ink(0.06, 0.11), fill(h - y))
        .over(ink(0.86, 0.83 - 0.5 * wave(34. * y)), tower)
        .over(ink(0.13, 0.18), roof)
        .plus(ink(
            1.,
            glow(y - 0.317 - dx * beam, 0.022 + 0.11 * dx.abs()) * 0.62 + glow(lamp, 0.031),
        ));
    s.over(
        water(x, y, t).plus(ink(1., 0.52 * glow(dx + 0.042 * swell(64. * y + t), 0.064))),
        fill(0.748 - y),
    )
}

pub(super) fn flats(x: f32, y: f32, t: f32) -> Ink {
    let bed = y + 0.14 * swell(x * 6. + 0.48 * t) + 0.055 * swell(x * 12. - 0.76 * t);
    let wet = bed - 0.51 + 0.07 * (t * 0.8).sin();
    let pool = (bed * 21. + swell(9. * x + t)).sin();
    let sand = ink(0.93, 0.62 + 0.17 * pool + 0.16 * wave(22. * x + 2. * t));
    sky(x, y, t)
        .over(sand, fill(0.26 - y))
        .over(
            water(x, y, t),
            edge(wet + 0.1 * pool, 0.022) * fill(0.26 - y),
        )
        .plus(ink(
            0.91,
            0.46 * glow(wet + 0.1 * pool, 0.018) * fill(0.26 - y),
        ))
}

pub(super) fn lagoon(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let a = (v * 1.38).atan2(u);
    let d = len(u, v * 1.38) * (1. + 0.073 * (4. * a).sin() + 0.061 * (9. * a).sin());
    let surf = d - 0.321 - 0.017 * (8. * a + t).sin();
    let gap = edge(v + u - 0.241, 0.035);
    let sand = fill(surf.abs() - 0.047) * gap;
    let sea = ink(
        0.15 + 0.75 * fill(d - 0.29),
        0.44 + 0.32 * wave(40. * d - 2. * t + 0.6 * swell(8. * x + t)),
    );
    sea.over(ink(1., 1.32 - 0.62 * glow(surf, 0.018)), sand)
        .plus(ink(0.87, 0.35 * glow(surf.abs() - 0.06, 0.021)))
}

pub(super) fn cliff(x: f32, y: f32, t: f32) -> Ink {
    let dx = x - 0.4;
    let cut = len(dx * 2.6, (y - 0.65) * 2.45) + 0.052 * swell(23. * x);
    let face = 0.097 + 0.053 * swell(7. * x) + 0.58 * sat(6. * (x - 0.73));
    let rock = fill((face - y).max(1. - cut));
    let cliff = ink(
        0.03,
        0.12 + 0.29 * wave(31. * x + 2. * y + 0.54 * swell(29. * y)) + 0.31 * glow(cut - 1., 0.07),
    );
    sky(x, y, t)
        .over(cliff, rock)
        .shore(x, y, t, 0.746 + 0.023 * swell(17. * x - t))
}

pub(super) fn breaker(x: f32, y: f32, t: f32) -> Ink {
    let dx = (x - 0.53 - 0.07 * (0.8 * t).sin()) * 1.6;
    let dy = y - 0.55 + 0.036 * (1.1 * t).cos();
    let r = len(dx, dy);
    let a = dy.atan2(dx);
    let lip = 0.29 + 0.032 * swell(3. * a + t);
    let curl = edge(-dy - dx - 0.13, 0.117);
    let crest = fill(r - lip) * curl;
    let hollow = fill(r - 0.165 + 0.045 * (a * 2. - t).sin());
    let base = fill(0.74 + 0.055 * swell(x * 12. - 1.7 * t) - 0.46 * glow(dx - 0.24, 0.14) - y);
    let foam = glow(r - lip, 0.027) * curl;
    sky(x, y, t)
        .over(
            ink(
                0.19 + 0.68 * wave(a + 4.3),
                0.54 + 0.37 * wave(45. * r + 3. * a + 2. * t),
            ),
            base.max(crest) * (1. - hollow),
        )
        .plus(ink(1., 1.05 * foam + 0.48 * glow(r - 0.169, 0.02) * base))
}

pub(super) fn fjord(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let shore = 0.094 + 0.42 * sat((y - 0.44) * 1.65) + 0.022 * swell(15. * y + 0.47 * t);
    let cliff = (u + 0.041 * (4. * y + t).sin()).abs() - shore;
    let ridge = 0.6 - 1.1 * u.abs() + 0.062 * swell(x * 18. + 0.21 * t);
    sky(x, y, t)
        .over(water(x * 0.48, y * 0.66, t * 0.7), fill(0.49 - y))
        .over(
            ink(
                0.16,
                0.16 + 0.14 * wave(64. * x + 5. * y) + 0.41 * glow(ridge - y, 0.047),
            ),
            fill(ridge - y) * fill(-cliff),
        )
}

pub(super) fn falls(x: f32, y: f32, t: f32) -> Ink {
    let dx = x - 0.46 + 0.03 * swell(7. * y + t);
    let stream = dx.abs() - 0.16 - 0.06 * y - 0.029 * (27. * x).sin();
    let ledge = 0.24 + 0.045 * swell(12. * x);
    let spray = glow(y - 0.8, 0.057) * glow(dx, 0.32);
    let flow = wave(76. * x + 2. * swell(y * 5. - 3. * t + x * 28.));
    sky(x, y, t)
        .over(
            ink(0.03, 0.23 + 0.12 * wave(35. * x + y * 17.)),
            fill(ledge - y),
        )
        .over(
            ink(0.46 + 0.5 * flow, 0.67 + 0.48 * flow),
            fill(stream) * fill(ledge - y),
        )
        .shore(x, y, t, 0.81)
        .plus(ink(0.95, spray * (0.58 + 0.35 * wave(51. * x - 4. * t))))
}

pub(super) fn river(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let z = y + 0.066 * t;
    let center = 0.26 * (z * 9.).sin() + 0.065 * (z * 17.).sin();
    let d = (u - center).abs() - 0.062 - 0.045 * sq((z * 9.).cos());
    let fields = wave(11. * x + 16. * z + 1.5 * swell(5. * x - z));
    ink(0.09, 0.36 + 0.33 * fields + 0.31 * glow(d, 0.029)).over(
        ink(0.94, 0.6 + 0.32 * wave(7. * x + 21. * y - 3. * t)),
        fill(d),
    )
}

pub(super) fn terrace(x: f32, y: f32, t: f32) -> Ink {
    let level =
        8. * y + 1.15 * swell(4. * x + 0.29 * t + y * 2.) + 0.48 * (15. * x - 0.47 * t).sin();
    let wall = cell(level);
    let pond = wave(7. * x + 0.7 * level.floor() - 1.3 * t);
    ink(0.17 + 0.48 * pond, 0.39 + 0.44 * pond)
        .over(
            ink(0.97, 0.87 + 0.24 * wall),
            edge(wall, 0.05) * fill(-wall - 0.17),
        )
        .over(ink(0.08, 0.2), line(wall - 0.075, 0.06))
}

pub(super) fn canyon(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let cut = (u + 0.11 * swell(5. * y + 0.41 * t)).abs() - 0.14 - 0.22 * sq(y - 0.42);
    let stratum = 15. * y + 0.7 * swell(7. * x + 0.3 * t) + x * 3.;
    let rock = ink(
        0.14 + 0.46 * wave(stratum),
        0.29 + 0.18 * wave(4. * stratum) + 0.32 * glow(cut, 0.088),
    );
    sky(x, y, t)
        .over(ink(0.87, 0.53 + 0.31 * wave(47. * y + t)), fill(0.77 - y))
        .over(rock, fill(-cut))
}

pub(super) fn volcano(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let flank = u.abs() - 0.062;
    let cone = 0.37 + 1.3 * flank.max(0.) + 0.023 * swell(34. * x);
    let steam = u + 0.07 * swell(10. * y + 1.1 * t);
    let plume = glow(steam, 0.042 + 0.35 * (0.38 - y).max(0.)) * edge(y - 0.4, 0.08);
    let lava = glow(u + 0.056 * swell(11. * y - 0.9 * t), 0.014) * wave(y * 20. - 3. * t);
    sky(x, y, t)
        .plus(ink(0.97, plume * (0.57 + 0.27 * wave(29. * y + 2.5 * t))))
        .over(
            ink(0.04, 0.12 + 0.17 * wave(25. * x + 9. * y))
                .plus(ink(1., 1.25 * lava + 0.73 * glow(y - cone, 0.026))),
            fill(cone - y),
        )
        .plus(ink(0.94, 0.98 * glow(dist(u, y - 0.36), 0.077)))
}

pub(super) fn salt(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let row = 5. * y + 0.38 * x + 0.24 * (0.4 * t).sin() + 0.39 * swell(5. * x + 3. * y);
    let col = x * 5. - 0.87 * y + 0.36 * row.floor() + 0.34 * swell(x * 4. + 3. * y);
    let rim = (0.5 - cell(col).abs()).min(0.5 - cell(row).abs());
    let mineral = hash(col.floor(), row.floor());
    let shine = glow(u + 0.46 * v + 0.52 * (0.7 * t).sin(), 0.097);
    ink(mineral, 0.45 + 0.38 * mineral + 0.37 * shine)
        .over(ink(0.69, 1.29), edge(rim - 0.047, 0.036))
}

pub(super) fn dunes(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for j in 0..4 {
        let k = j as f32;
        let q = 5. * x + 0.56 * t + k * 4.;
        let ridge = 0.3 + 0.2 * k + 0.163 * q.sin() + 0.038 * (q * 2.).sin();
        let d = y - ridge;
        s = s.over(
            ink(
                0.57 + 0.42 * q.cos(),
                0.51 + 0.45 * glow(d, 0.124) + 0.084 * wave(112. * d + 3. * x + t),
            ),
            fill(-d),
        );
    }
    s
}

pub(super) fn pyramids(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for (center, h, base) in [(0.78, 0.32, 0.72), (0.29, 0.53, 0.78), (0.55, 0.36, 0.86)] {
        let dx = x - center;
        let d = base - h + 1.56 * dx.abs() - y;
        let face = edge(dx - 0.21 * (y - base + h) * (0.63 * t).cos(), 0.008);
        s = s.over(
            ink(0.12 + 0.8 * face, 0.36 + 0.55 * face + 0.09 * wave(y * 84.)),
            fill(d.max(y - base)),
        );
    }
    s.over(
        ink(0.77, 0.52 + 0.19 * wave(37. * y + 9. * x - t)),
        fill(0.88 + 0.045 * swell(7. * x + 0.31 * t) - y),
    )
}

pub(super) fn mesa(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for (center, w, h) in [
        (0.12, 0.11, 0.36),
        (0.51, 0.082, 0.48),
        (0.73, 0.04, 0.42),
        (0.97, 0.135, 0.23),
    ] {
        let dx = x - center;
        let cliff = dx.abs() - w - 0.035 * y - 0.3 * (y - 0.6).max(0.) - 0.007 * swell(17. * y);
        let rock = ink(
            0.11 + 0.61 * edge(dx, 0.012),
            0.22 + 0.19 * wave(62. * x + y) + 0.21 * wave(19. * y),
        );
        s = s.over(rock, fill(cliff.max(h - y)));
    }
    let dust = glow(y - 0.68 - 0.14 * swell(4. * x - 0.63 * t), 0.127);
    s.over(ink(0.29, 0.37), fill(0.78 - y))
        .plus(ink(0.89, 0.48 * dust))
}

pub(super) fn karst(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for j in 0..3 {
        let k = j as f32;
        let q = 3. * x + 0.16 * k + 0.11 * t * (0.5 + k);
        let top = 0.19 + 0.19 * k + 0.37 * (1. - glow(cell(q), 0.14)) + 0.053 * swell(q * 7.);
        s = s.over(
            ink(
                0.32 - 0.14 * k,
                0.59 - 0.17 * k + 0.2 * glow(y - top, 0.068),
            ),
            fill(top - y),
        );
    }
    s.shore(x, y, t, 0.86)
}

pub(super) fn glacier(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let z = y + 0.13 * t;
    let crack =
        (u + 0.08 * swell(8. * z) + 0.025 * swell(26. * z)).abs() - 0.08 - 0.062 * wave(5. * z);
    let fissure = glow(cell(4. * z + 1.7 * x + 1.8 * crack.abs()), 0.061);
    let wall = ink(
        0.85 - 0.51 * fissure,
        0.78 + 0.25 * wave(29. * x + 7. * z) - 0.23 * fissure,
    );
    ink(0.08, 0.14 + 0.45 * glow(crack, 0.048))
        .over(wall, fill(-crack))
        .plus(ink(0.93, 0.37 * glow(crack, 0.021)))
}

pub(super) fn geyser(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let h = 0.21 + 0.42 * wave(1.2 * t);
    let z = 0.77 - y;
    let dx = u + 0.055 * swell(6. * z + t) * z;
    let jet = glow(dx, 0.025 + 0.13 * sq(z)) * edge(z - h, 0.09);
    let cloud = glow(dist(dx, y - 0.78 + h), 0.09 + 0.092 * wave(2. * t));
    ink(0.11, 0.31 + 0.21 * wave(6. * x + y - t))
        .shore(x, y, t, 0.77)
        .plus(ink(
            0.9,
            (jet * (0.41 + 0.28 * wave(43. * y + 4. * t)) + cloud * 0.3) * edge(y - 0.81, 0.046),
        ))
}

pub(super) fn cave(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let q = x * 13. + 0.18 * t;
    let drop = hash(q.floor(), 4.);
    let tip = 0.115 + 0.55 * drop * sq(1. - 2. * cell(q).abs());
    let floor = 0.88 - 0.22 * sq(1. - 2. * cell(10. * x + 0.39 * t).abs());
    let rock = ink(
        0.09,
        0.2 + 0.27 * wave(16. * q) + 0.29 * glow(tip - y, 0.062),
    );
    let drip = dist(
        cell(q) / 13.,
        y - 0.115 - 0.55 * drop - repeat(0.46 * t + drop),
    );
    ink(
        0.64,
        0.16 + 0.66 * glow(dist(u + 0.24 * (1.1 * t).sin(), v), 0.32),
    )
    .over(rock, fill((y - tip).min(floor - y)))
    .plus(ink(0.93, 0.88 * glow(drip, 0.012) * glow(cell(q), 0.23)))
}

pub(super) fn floes(x: f32, y: f32, t: f32) -> Ink {
    let z = y - 0.035 * t;
    let row = z * 5.;
    let col = x * 3.5 + 0.45 * row.floor() + 0.22 * t;
    let dx = cell(col);
    let dy = cell(row);
    let size = hash(col.floor(), row.floor());
    let ice = (dx.abs() - 0.397 + 0.15 * size)
        .max(dy.abs() - 0.31 - 0.12 * size)
        .max((dx + 0.81 * dy).abs() - 0.49 + 0.14 * size)
        .max((dx - 0.61 * dy).abs() - 0.45 + 0.07 * size);
    water(x * 1.2, y * 0.86, t * 0.67).over(
        ink(
            0.51 + 0.46 * edge(dy - 0.14, 0.035),
            0.94 - 0.4 * edge(0.14 - dy, 0.022),
        ),
        edge(ice, 0.03),
    )
}

pub(super) fn bridge(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let dx = u.abs();
    let deck = 0.61 + 0.17 * sq(u);
    let cable = if dx < 0.3 {
        0.52 - 4.2 * sq(dx)
    } else {
        0.142 + 2.2 * (dx - 0.3)
    };
    let structure = line(deck - y, 0.021)
        .max(line(dx - 0.3, 0.014) * fill(0.13 - y))
        .max(line(cable - y, 0.011));
    let hangers = line(cell(x * 25.) / 25., 0.002) * fill(cable - y) * fill(y - deck);
    let lamps = glow(y - deck + 0.03, 0.021) * sq(wave(32. * x - 2.8 * t));
    sky(x, y, t)
        .shore(x, y, t, 0.75)
        .over(ink(0.07, 0.14), structure.max(hangers))
        .plus(ink(0.95, 1.21 * lamps))
}

pub(super) fn viaduct(x: f32, y: f32, t: f32) -> Ink {
    let arch = len(1.6 * cell(x * 5.) / 5., (y - 0.76).min(0.));
    let bridge = fill(0.5 - y) * fill(0.122 - arch);
    let train = x * 1.48 - 0.32 * t;
    let wagon = fill((cell(train).abs() - 0.31).max((y - 0.442).abs() - 0.05));
    let lit = line(cell(13. * train) / 13., 0.02) * line(y - 0.437, 0.018);
    sky(x, y, t)
        .over(ink(0.12, 0.21 + 0.33 * glow(arch - 0.122, 0.024)), bridge)
        .over(ink(0.97, 0.53 + 0.94 * lit), wagon)
        .over(ink(0.1, 0.23), fill(0.914 + 0.045 * swell(14. * x - t) - y))
}

pub(super) fn pagoda(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let mut s = sky(x, y, t);
    let dx = u.abs();
    for j in 0..4 {
        let k = j as f32;
        let w = 0.131 + 0.045 * k;
        let base = 0.27 + 0.19 * k;
        let roof = base - 0.127 + 0.16 * (1. - sq(1. - dx / w)) - 0.036 * sq(dx / w);
        let house = fill((dx - w * 0.61).max((y - base - 0.048).abs() - 0.075));
        let tile = fill((dx - w).max(roof - y).max(y - roof - 0.05));
        let lamps = wave(2. * t - 9. * x + k);
        s = s
            .over(
                ink(0.47, 0.22 + 0.72 * lamps * line(cell(24. * x) / 24., 0.011)),
                house,
            )
            .over(ink(0.03, 0.17 + 0.21 * glow(y - roof, 0.012)), tile);
    }
    s.over(
        ink(0.06, 0.2),
        line(u, 0.007) * fill(0.033 - y) * fill(y - 0.17),
    )
}

pub(super) fn cathedral(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let v = y - 0.5;
    let dx = u.abs();
    let tower = (dx - 0.18).abs();
    let spire = 0.056 + 3.87 * tower;
    let walls = fill((0.31 + dx * 0.81 - y).min(spire - y).max(dx - 0.26));
    let rose = dist(u, y - 0.51);
    let petal = wave(8. * v.atan2(1.6 * u) + 1.6 * t);
    let glass = fill(rose - 0.126) * (0.48 + 0.58 * petal) + line(rose - 0.14, 0.008);
    let arch =
        fill((cell(x * 17.) / 17.).abs() - 0.014) * fill(0.76 - y + cell(x * 17.).abs() * 0.13);
    sky(x, y, t).over(
        ink(0.02, 0.15 + 0.25 * wave(55. * x)).plus(ink(0.97, glass + arch * wave(t + 13. * x))),
        walls,
    )
}

pub(super) fn castle(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let mut s = sky(x, y, t);
    let battlement = 0.5 - 0.055 * fill(cell(24. * x).abs() - 0.24);
    s = s.over(ink(0.13, 0.38), fill(battlement - y) * fill(u.abs() - 0.34));
    for (cx, top) in [(0.19, 0.22), (0.8, 0.19), (0.51, 0.058)] {
        let dx = (x - cx).abs();
        let gate = fill((dx - 0.046).max(0.73 + 1.4 * dx - y));
        let slit = line(dx - 0.031, 0.011) * line(y - top - 0.28, 0.052);
        let tower = fill((dx - 0.075).max(top + 0.19 - y));
        s = s
            .over(
                ink(0.02, 0.18 + 0.27 * glow(dx, 0.041))
                    .plus(ink(0.91, slit * wave(1.7 * t + cx * 7.))),
                tower,
            )
            .over(
                ink(0.69, 0.68),
                fill((top + 1.85 * dx - y).max(y - top - 0.202)),
            )
            .over(ink(0.2, 0.08), gate);
    }
    s.over(
        ink(0.07, 0.2 + 0.19 * wave(19. * x + t)),
        fill(0.86 + 0.043 * swell(9. * x) - y),
    )
}

pub(super) fn theatre(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let radius = len(u * 1.6, (y - 0.31) * 0.93);
    let tier = cell(12. * radius);
    let aisle = cell(12. * (y - 0.31).atan2(1.6 * u) / std::f32::consts::PI).abs();
    let seats = fill(0.31 - y) * fill(0.198 - radius);
    let spot = glow((u - 0.37 * (0.91 * t).sin()) * (1.23 - y), 0.094);
    ink(0.17, 0.19 + 0.39 * glow(radius, 0.26))
        .over(
            ink(
                0.67,
                0.34 + 0.27 * edge(tier, 0.09) + 0.21 * edge(aisle - 0.077, 0.04),
            ),
            seats,
        )
        .plus(ink(1., 0.71 * spot))
}

pub(super) fn canal(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let shore = 0.055 + 0.69 * (y - 0.41);
    let col = (u.abs() + 0.023) / (0.105 + 0.113 * y);
    let top = 0.043 + 0.17 * hash(col.floor(), u.signum()) + 0.49 * (0.52 - u.abs());
    let facade = fill((top - y).max(shore - u.abs()));
    let shutters = line(cell(col * 3.) / 3., 0.063) * line(cell(y * 6.) / 6., 0.047);
    let windows = 0.19 + 0.78 * wave(1.34 * t + col.floor() * 7. + (6. * y).floor());
    let walls = ink(hash(col.floor(), 4.), 0.46).plus(ink(0.97, windows * shutters));
    if facade >= 1. {
        walls
    } else {
        let canal = water(x * 1.66, y + 0.034 * swell(x * 9. + 0.35 * t), t)
            .plus(ink(0.85, 0.39 * wave(35. * x + 1.7 * swell(42. * y + t))));
        sky(x, y, t).over(canal, fill(0.41 - y)).over(walls, facade)
    }
}

pub(super) fn rooftops(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    for j in 0..3 {
        let k = j as f32;
        let q = 4. * x + 0.25 * k + 0.095 * t * (k + 1.);
        let roof = 0.24 + 0.26 * k + 0.37 * cell(q).abs();
        let stack = fill((cell(q) - 0.24).abs() - 0.056) * fill(0.227 + 0.26 * k - y);
        let window = fill(cell(q).abs() - 0.11) * line(y - 0.449 - 0.26 * k, 0.042);
        s = s.over(
            ink(
                0.09,
                0.19 + 0.29 * fill(cell(q)) * edge(cell(q).abs() - 0.472, 0.026)
                    + 0.16 * wave(42. * q),
            )
            .plus(ink(1., 0.79 * window)),
            fill(roof - y).max(stack),
        );
    }
    s
}

pub(super) fn pier(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.5;
    let z = (y - 0.29).max(0.012);
    let side = u.abs() - 0.49 * z;
    let deck = fill(side) * fill(0.35 - y);
    let board = wave(12. / z + 2. * t);
    let mut s = sky(x, y, t)
        .shore(x, y, t, 0.34)
        .over(ink(0.12, 0.19 + 0.31 * board), deck);
    for j in 0..4 {
        let k = repeat(j as f32 * 0.25 + 0.06 * t);
        let depth = 0.078 + 0.68 * sq(k);
        let dx = u.abs() - 0.49 * depth;
        let h = 0.29 - 0.24 * depth;
        let lamp = dist(dx, y - h);
        let post = line(dx, 0.017 * depth) * fill(h - y) * fill(y - 0.29 - depth);
        let fade = edge((k - 0.5).abs() - 0.386, 0.106);
        s = s
            .over(ink(0.02, 0.12), fade * post)
            .plus(ink(0.94, 1.51 * fade * glow(lamp, 0.107 * depth)));
    }
    s
}

pub(super) fn harbor(x: f32, y: f32, t: f32) -> Ink {
    let mut s = sky(x, y, t);
    let q = 7. * x;
    let row = cell(y * 10.);
    let boxes = fill(0.56 + 0.1 * (3. * hash(q.floor(), 0.)).floor() - y);
    s = s.over(
        ink(
            hash(q.floor(), (y * 10.).floor()),
            0.46 + 0.25 * wave(89. * x),
        ),
        boxes * fill(row.abs() - 0.46),
    );
    for center in [0.23, 0.68] {
        let dx = x - center;
        let lift = 0.22 + 0.14 * wave(t + center * 9.);
        let trolley = 0.096 + 0.097 * (0.74 * t + center).sin();
        let post = line(dx, 0.014) * fill(0.13 - y);
        let boom = line(y - 0.18, 0.019) * fill((dx - 0.057).abs() - 0.187);
        let cord = line(dx - trolley, 0.005) * fill(0.18 - y) * fill(y - lift);
        let load = fill(((dx - trolley).abs() - 0.055).max((y - lift - 0.044).abs() - 0.04));
        s = s
            .over(ink(0.01, 0.16), post.max(boom).max(cord))
            .over(ink(1., 1.03), load);
    }
    s.shore(x, y, t, 0.804)
}
