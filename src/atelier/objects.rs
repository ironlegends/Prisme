//! Scènes d’objets : textile, papier, musique et objets animés.
use super::*;

// Textile, papier et matières
pub(super) fn yarn(x: f32, y: f32, t: f32) -> Ink {
    let p = x + 0.32 * t.sin();
    let v = y + 0.04;
    let r = len(p, v);
    let (u, w) = turn(p, v, -t);
    let strand = |z| line(tile(z, 0.051), 0.015);
    let top = fill(w + 0.43 * u * u + 0.086);
    let side = fill(0.084 - u);
    let under = side * strand(u + 0.36 * w * w) + (1. - side) * strand(w - u * 0.72 - 0.47 * u * u);
    let windings = top * strand(w + 0.57 * u * u) + (1. - top) * under;
    let ball = fill(r - 0.313);
    let thread = line(y - 0.265 - 0.039 * (x * 12. + 2. * t).sin(), 0.012) * fill(-p) * (1. - ball);
    (
        ball * (0.39 + 0.6 * windings) + thread,
        ball * (0.23 + fade(r, 0.316) * 0.64) + thread * 0.37,
    )
}

pub(super) fn knitting(x: f32, y: f32, t: f32) -> Ink {
    let u = tile(x, 0.182);
    let v = y + 0.086 * t + 0.024 * (7. * x + t).cos();
    let q = tile(v, 0.194);
    let (p, q) = turn(u.abs() - 0.041, q, 0.29);
    let loop_dist = len(p / 0.036, q / 0.094);
    let yarn = fill((loop_dist - 1.) * 0.04) * fill(q.abs() - 0.086);
    let dye = wave(6. * (x - u) + 4. * v + t);
    (
        yarn * (0.32 + 0.68 * dye),
        yarn * (0.84 - 0.72 * dye) + fade(loop_dist - 0.5, 0.4) * 0.24,
    )
}

pub(super) fn embroidery(x: f32, y: f32, t: f32) -> Ink {
    let p = tile(x + 0.0525, 0.105);
    let q = tile(y, 0.105);
    let u = x - p;
    let v = y - q;
    let v = v + 0.096;
    let heart = (u * u + v * v - 0.107).powi(3) + 0.33 * u * u * v.powi(3);
    let stitch = line(p.abs() - q.abs(), 0.014) * rect(p, q, 0.043, 0.043);
    let motif = fill(heart * 260.);
    let needle = 0.53 * (t * 0.88).sin() - u - 0.36 * v;
    let thread = fade(needle, 0.16) * 0.51;
    (
        stitch * (0.15 + 0.85 * motif) * (0.4 + 0.6 * fill(-needle)),
        thread + stitch * (0.13 + 0.82 * fade(needle, 0.277) + 0.32 * (1. - motif)),
    )
}

pub(super) fn zipper(x: f32, y: f32, t: f32) -> Ink {
    let p = x - 0.41 * (t * 0.92).sin();
    let gap = 0.035 + 0.32 * p.max(0.);
    let teeth = line(tile(x + 0.025 * y.signum(), 0.081), 0.026) * line(y.abs() - gap, 0.043);
    let fabric = fill(gap + 0.06 - y.abs()) * fade(y.abs() - gap, 0.43);
    let slider = rect(p, y, 0.09, 0.089);
    let ring = fade(len(p - 0.11, y) - 0.064, 0.057);
    (
        fabric + 0.38 * slider,
        teeth * (1. - slider) + 0.58 * slider + ring,
    )
}

pub(super) fn buttons(x: f32, y: f32, t: f32) -> Ink {
    let u = x + 0.089 * t;
    let p = tile(u, 0.45);
    let q = y - 0.15 * (t * 1.52 + 6. * (u - p)).sin();
    let (i, j) = turn(p, q, t + 7. * (u - p));
    let r = len(i, j);
    let holes = oval(i.abs() - 0.045, j.abs() - 0.045, 0.026, 0.026);
    let sew = line(i.abs() - j.abs(), 0.009) * rect(i, j, 0.049, 0.049);
    let dye = wave(7. * (u - p));
    let button = fill(r - 0.192) * (1. - holes);
    (
        button * (0.22 + 0.67 * dye) + sew,
        button * (0.83 - 0.69 * dye) + line(r - 0.156, 0.013) * 0.38 + sew,
    )
}

pub(super) fn scissors(x: f32, y: f32, t: f32) -> Ink {
    let (p, q) = turn(x + 0.142 * (t * 0.94).cos(), y, 0.16 * t.sin());
    let (u, v) = turn(p, q.abs() * p.signum(), -0.22 - 0.41 * wave(t * 2.64));
    let handle = line(len(u + 0.32, v + 0.065) - 0.119, 0.025)
        + line(segment(u + 0.214, v, 0.218, 0.), 0.023);
    let blade = fill(v.abs() - 0.054 + 0.089 * u) * rect(u - 0.257, v, 0.27, 0.058);
    (
        handle + oval(p, q, 0.041, 0.041) + 0.15 * fade(q, 0.4),
        blade * (0.8 + 0.2 * wave(v * 65.)) + 0.28 * handle,
    )
}

pub(super) fn brush(x: f32, y: f32, t: f32) -> Ink {
    let head = 0.56 * (t * 0.79).sin();
    let q = y - 0.139 * (5. * x + t * 0.82).cos();
    let tips = 0.066 * (q * 129.).sin() + 0.031 * (q * 67.).sin();
    let paint = fill(x - head - tips) * fill(q.abs() - 0.18 - 0.023 * (21. * x + q * 74.).sin());
    let fibers = wave(121. * q + 6. * x);
    let (u, v) = turn(x - head, q, 0.73);
    let wood = rect(u, v + 0.36, 0.053, 0.24);
    let bristles = rect(u, v + 0.079, 0.12, 0.107);
    (
        paint * (0.5 + 0.5 * fibers) + bristles * 0.59,
        wood + bristles * (0.38 + 0.61 * wave(99. * u)) + paint * (0.08 + 0.39 * fade(q, 0.21)),
    )
}

pub(super) fn ink(x: f32, y: f32, t: f32) -> Ink {
    let (p, q) = turn(x, y, 0.18 * t);
    let a = q.atan2(p);
    let d = len(p, q)
        - 0.34
        - 0.1 * (3. * a + t).sin()
        - 0.021 * (31. * a).cos()
        - 0.073 * (7. * a - 0.63 * t).cos();
    let pool = fill(d);
    let drops = oval(tile(p, 0.197), tile(q, 0.18), 0.032, 0.031) * fade(d - 0.096, 0.17);
    (
        pool * (0.38 + 0.59 * fade(d, 0.23)) + drops,
        fade(d, 0.066) * 0.78 + pool * (0.12 + 0.31 * wave(17. * p + 3. * (q * 19. + t).cos())),
    )
}

pub(super) fn kiln(x: f32, y: f32, t: f32) -> Ink {
    let h = 0.31 + 0.06 * t.sin();
    let v = y / h;
    let w = 0.244 + 0.09 * (3.8 * v - 0.9).cos() + 0.053 * (2. * t + v * 3.).sin();
    let vase = fill(x.abs() - w) * fill(y.abs() - h);
    let stripe = line(tile(v + 0.068 * (x * 21. + 4. * t).sin(), 0.41), 0.063);
    let rim = oval(x, y + h, w, 0.039);
    let wheel = oval(x, y - h - 0.037, 0.476, 0.061);
    (
        vase * (0.85 - 0.41 * stripe) + wheel * 0.48,
        rim + 0.65 * stripe * vase + wheel * 0.56 + vase * 0.44 * fade(x + 0.142, 0.14),
    )
}

pub(super) fn glass(x: f32, y: f32, t: f32) -> Ink {
    let r = 0.19 + 0.153 * wave(1.49 * t);
    let p = x + 0.17 - r;
    let s = len(p, y);
    let tube = line(y, 0.027) * fill(x + 0.17);
    let bulb = fill(s - r);
    let shine = oval(p + 0.43 * r, y + 0.49 * r, 0.25 * r, 0.106 * r);
    (
        tube + bulb * (0.36 + 0.56 * fade(s - r, 0.109)),
        shine + line(s - r, 0.018) + fade(s, r) * 0.72 + 0.21 * tube,
    )
}

// Musique
pub(super) fn vinyl(x: f32, y: f32, t: f32) -> Ink {
    let p = x + 0.146;
    let r = len(p, y);
    let a = y.atan2(p) - 1.9 * t;
    let surface = fill(r - 0.449) * fill(0.143 - r);
    let grooves = 0.16 + 0.23 * wave(r * 156.) + 0.46 * wave(2. * a).powi(6);
    let label = fill(r - 0.142) * fill(0.029 - r);
    let u = 0.26 + 0.084 * t.sin();
    let arm = line(segment(x - 0.584, y + 0.296, u - 0.584, 0.369), 0.024);
    let needle = oval(x - u, y - 0.073, 0.059, 0.043);
    (
        surface * grooves + arm + label * 0.36 * wave(a),
        label * (0.67 + 0.28 * wave(a))
            + needle
            + oval(x - 0.584, y + 0.296, 0.077, 0.077)
            + 0.18 * arm,
    )
}

pub(super) fn harp(x: f32, y: f32, t: f32) -> Ink {
    let u = tile(x, 0.117);
    let anchor = x - u;
    let top = -0.283 + 0.112 * (6. * anchor + 0.53).sin();
    let bottom = 0.181 - 0.49 * anchor;
    let pluck = fade(tile(anchor - 0.37 * t, 1.5), 0.27);
    let bow = 0.041 * (t * 11. + anchor).sin() * pluck;
    let d = u - bow * ((y - top) * PI / (bottom - top).max(0.04)).sin();
    let inside = fill(top - y) * fill(y - bottom) * fill(anchor.abs() - 0.47);
    let frame = line(y + 0.283 - 0.112 * (6. * x + 0.53).sin(), 0.032) * fill(x.abs() - 0.514)
        + line(y - 0.181 + 0.49 * x, 0.041) * fill(x.abs() - 0.514)
        + line(segment(x + 0.5, y - 0.421, 0., -0.78), 0.026);
    (
        frame + inside * line(d, 0.008),
        inside * (fade(d, 0.051) * (0.29 + pluck) + pluck * 0.51) + frame * 0.26,
    )
}

pub(super) fn drum(x: f32, y: f32, t: f32) -> Ink {
    let beat = (t * 3.8).sin();
    let v = y - 0.013 * (beat * 6.).cos();
    let top = oval(x, v, 0.412, 0.116);
    let wall = rect(x, v - 0.154, 0.412, 0.154) + oval(x, v - 0.306, 0.412, 0.096);
    let cords = line(tile(x + 0.38 * (v - 0.15).abs(), 0.142), 0.012);
    let q = 0.28 + 0.16 * beat * x.signum();
    let stick = line(segment(x.abs() - 0.574, y + 0.451, -0.398, q), 0.016);
    let tip = oval(x.abs() - 0.176, y + 0.451 - q, 0.043, 0.036);
    (
        wall.min(1.) * (1. - top) * (0.68 + 0.21 * wave(22. * x)),
        top * (0.57 + 0.35 * wave(7. * beat + 12. * x))
            + stick
            + tip
            + cords * wall.min(1.) * (1. - top),
    )
}

pub(super) fn notes(x: f32, y: f32, t: f32) -> Ink {
    let u = x + 0.188 * t;
    let p = tile(u, 0.32);
    let q = y - 0.059 * (4. * x + 1.35 * t).sin();
    let v = q - 0.187 * (9. * (u - p)).sin();
    let staff = line(tile(q, 0.105), 0.007) * fill(q.abs() - 0.232);
    let head = oval(p, v + 0.37 * p, 0.069, 0.043);
    let stem = rect(p - 0.058, v + 0.118, 0.01, 0.119);
    let flag = line(v + 0.236 - 0.075 * (11. * (p - 0.056)).sin(), 0.018)
        * rect(p - 0.098, v + 0.207, 0.047, 0.076);
    (
        0.12 * fade(q, 0.39) + 0.58 * staff + 0.23 * head,
        head + stem + flag + 0.25 * fade(len(p, v), 0.167),
    )
}

pub(super) fn accordion(x: f32, y: f32, t: f32) -> Ink {
    let half = 0.305 + 0.151 * (1.37 * t).sin();
    let p = x.abs() - half - 0.096;
    let pleat = tile(x / half, 0.24).abs() * 8.33;
    let bellows = fill(x.abs() - half) * fill(y.abs() - 0.269 + 0.038 * pleat);
    let block = rect(p, y, 0.096, 0.301);
    let keys = rect(p, tile(y, 0.079), 0.062, 0.03);
    let studs = oval(tile(p, 0.071), tile(y, 0.08), 0.017, 0.017);
    let control = if x < 0. { studs } else { keys };
    (
        block * 0.78 + bellows * (0.94 - 0.74 * pleat),
        block * control + bellows * (1. - pleat) * 0.57,
    )
}

pub(super) fn bells(x: f32, y: f32, t: f32) -> Ink {
    let u = tile(x, 0.316);
    let k = x - u;
    let h = 0.387 + 0.12 * (8. * k).cos();
    let (p, q) = turn(u, y + 0.396, 0.145 * (2.7 * t + 8. * k).sin());
    let thread = line(p, 0.007) * fill(q - h + 0.14) * fill(-q);
    let v = q - h;
    let bell = fill(p.abs() - 0.079 - 0.38 * v) * fill(v.abs() - 0.13);
    let clapper = oval(
        p + 0.036 * (2.7 * t + 8. * k).cos(),
        v - 0.156,
        0.036,
        0.042,
    );
    let mouth = oval(p, v - 0.122, 0.132, 0.028);
    (
        thread + clapper + mouth * 0.88,
        bell * (0.48 + 0.48 * fade(p + 0.029, 0.072)) + mouth * 0.36 + 0.19 * fade(len(p, v), 0.28),
    )
}

pub(super) fn brass(x: f32, y: f32, t: f32) -> Ink {
    let y = y - 0.063 * (t * 1.61).sin();
    let u = x + 0.108;
    let horn = fill(y.abs() - 0.04 - 0.222 * (x.max(0.) / 0.47).powi(3))
        * fill(x - 0.47)
        * fill(-x - 0.58);
    let bend = line(len((u.abs() - 0.157).max(0.), y - 0.136) - 0.131, 0.023);
    let p = tile(u, 0.126);
    let v = y + 0.254 - 0.102 * wave(3.73 * t + 18. * (u - p));
    let valves =
        (rect(p, v - 0.166, 0.028, 0.166) + rect(p, v, 0.054, 0.018)) * fill(u.abs() - 0.191);
    let sound = fade(tile(len(x - 0.408, y) - 0.177 * t, 0.142), 0.069)
        * fill(0.51 - x)
        * fill(y.abs() - 0.313);
    (
        0.17 * fade(y, 0.41) + horn * 0.75 + bend + valves * 0.63,
        oval(x - 0.472, y, 0.054, 0.262) + valves * 0.68 + sound + 0.37 * horn,
    )
}

pub(super) fn tape(x: f32, y: f32, t: f32) -> Ink {
    let side = x.signum();
    let p = x.abs() - 0.244;
    let v = y + 0.051;
    let shell = rect(x, y, 0.578, 0.363);
    let r = len(p, v);
    let wheel = fill(r - 0.099) * fill(0.048 - r);
    let teeth = wave(6. * (v.atan2(p) + side * 2. * t));
    let spool = line(r - 0.135 - 0.035 * side * (t * 0.72).sin(), 0.034);
    let window = rect(x, v, 0.402, 0.182);
    let tabs = rect(x, y - 0.28, 0.342 + 0.31 * (y - 0.279), 0.064);
    (
        shell * (0.23 + 0.42 * (1. - window)) * (1. - 0.7 * tabs) + spool * 0.67,
        wheel * (0.57 + 0.42 * teeth)
            + spool * 0.35
            + line(r - 0.097, 0.01)
            + tabs * 0.54
            + line(v - 0.113, 0.009) * fill(x.abs() - 0.243),
    )
}

// Objets animés
pub(super) fn book(x: f32, y: f32, t: f32) -> Ink {
    let v = y + 0.118 * (5.9 * x.abs()).sin();
    let cover = rect(x, v - 0.027, 0.594, 0.267);
    let pages = rect(x, v, 0.554, 0.239);
    let phase = t * 1.46;
    let width = 0.553 * phase.cos();
    let f = (x / width.abs().max(0.023)).abs();
    let flying = rect(
        x - width * 0.5,
        y + 0.202 * f * phase.sin().abs(),
        width.abs() * 0.5,
        0.238,
    );
    let text = line(tile(v, 0.071), 0.009) * rect(x.abs() - 0.29, v, 0.179, 0.166);
    (
        cover * (0.93 - 0.66 * pages) + flying * 0.49,
        pages * (0.65 - 0.45 * text) + 0.41 * flying + line(x, 0.008) * cover,
    )
}

pub(super) fn pencil(x: f32, y: f32, t: f32) -> Ink {
    let head = 0.5 * (0.84 * t).sin();
    let stroke = 0.084 + 0.14 * (x * 8. + 0.67 * t).sin();
    let trace = line(y - stroke, 0.017) * fill(x - head);
    let (u, v) = turn(
        x - head,
        y - 0.084 - 0.14 * (head * 8. + 0.67 * t).sin(),
        -0.48,
    );
    let body = rect(u, v + 0.321, 0.073, 0.209);
    let nib = fill(u.abs() + 0.65 * v) * rect(u, v + 0.06, 0.077, 0.056);
    let eraser = rect(u, v + 0.567, 0.073, 0.041);
    (
        body * (0.61 + 0.37 * wave(52. * u)) + nib * 0.67,
        trace
            + 0.17 * fade(y - stroke, 0.39)
            + eraser
            + nib * 0.52
            + 0.25 * fade(y - stroke, 0.15) * fill(x - head),
    )
}

pub(super) fn envelope(x: f32, y: f32, t: f32) -> Ink {
    let open = wave(1.43 * t);
    let (x, y) = turn(x + 0.115 * (t * 0.88).sin(), y, 0.123 * t.sin());
    let v = y - 0.096 + 0.112 * open;
    let mail = rect(x, v, 0.468, 0.274);
    let flap = fill(v + 0.274 - (0.512 - x.abs()) * 0.68) * mail;
    let seam = line(v - 0.211 + 0.82 * x.abs(), 0.012) * mail;
    let page = rect(x, v + 0.277 * open, 0.397, 0.241);
    let text = rect(x, tile(v + 0.277 * open, 0.065), 0.304, 0.009);
    let seal = oval(x, v - 0.061, 0.079, 0.079);
    (
        mail * (0.81 - 0.46 * flap - 0.27 * seam) + page * (1. - mail) * 0.73,
        seal + seam * 0.47 + page * (1. - mail) * (0.58 - 0.53 * text) + flap * 0.32,
    )
}

pub(super) fn kite(x: f32, y: f32, t: f32) -> Ink {
    let (u, v) = turn(
        x - 0.28 * (t * 0.91).sin(),
        y + 0.16 - 0.072 * (1.86 * t).sin(),
        0.39 * (t * 1.19).cos(),
    );
    let diamond = fill(u.abs() + v.abs() * if v < 0. { 1.28 } else { 0.78 } - 0.24);
    let spar = (line(u, 0.009) + line(v, 0.01)) * diamond;
    let p = u + 0.34 * (v - 0.298) * (t * 3. - 9. * v).sin();
    let tail = fill(0.297 - v) * line(p, 0.01);
    let bows = fill(0.3 - v)
        * rect(p, tile(v - 0.137, 0.15), 0.061, 0.029)
        * fill(tile(v - 0.137, 0.15).abs() - 0.56 * p.abs());
    let part = fill(u * v * 5.);
    (
        diamond * (0.26 + 0.73 * part) + spar + tail,
        diamond * (1. - 0.82 * part) + bows + spar * 0.46,
    )
}

pub(super) fn parasol(x: f32, y: f32, t: f32) -> Ink {
    let (u, v) = turn(x - 0.16 * t.sin(), y, 0.28 * (1.35 * t).sin());
    let panels = tile(u, 0.2);
    let canopy = oval(u, v, 0.51, 0.372) * fill(v - 0.041 + 0.63 * panels * panels * 8.);
    let hook = line(len(u - 0.084, v - 0.256) - 0.084, 0.016) * fill(0.256 - v);
    let pole = rect(u, v - 0.124, 0.019, 0.142);
    let dye = wave(15.7 * (u - panels) + 1.6);
    (
        canopy * (0.25 + 0.72 * dye) + hook + pole,
        canopy * (0.93 - 0.66 * dye) + line(panels, 0.006) * canopy + 0.43 * hook,
    )
}

pub(super) fn fan(x: f32, y: f32, t: f32) -> Ink {
    let q = 0.387 - y;
    let r = len(x, q);
    let a = x.atan2(q);
    let spread = 0.84 + 0.42 * (0.95 * t).sin();
    let u = a / spread;
    let pleat = tile(u, 0.1667);
    let paper = fill(r - 0.749) * fill(0.242 - r) * fill(u.abs() - 1.);
    let ribs = fade(pleat * r, 0.045) * fill(r - 0.755) * fill(u.abs() - 1.03);
    (
        paper * (0.49 + 4.2 * pleat.abs()) + ribs * 0.23,
        ribs + paper * (0.11 + 0.68 * line(r - 0.638 - 0.044 * (25. * u).cos(), 0.023))
            + oval(x, q, 0.043, 0.043),
    )
}

pub(super) fn balloons(x: f32, y: f32, t: f32) -> Ink {
    let mut cluster = (0., 0.);
    for i in -1..=1 {
        let k = i as f32;
        let u = 0.335 * k + 0.079 * (1.23 * t + k).sin();
        let v = -0.224 + 0.173 * k.abs() + 0.089 * (1.65 * t + k * 2.).cos();
        let balloon = oval(x - u, y - v, 0.157, 0.191);
        let light = oval(x - u + 0.052, y - v + 0.083, 0.032, 0.049);
        let string = line(segment(x, y - 0.46, u, v - 0.285), 0.007);
        cluster.0 += balloon * (0.54 + 0.38 * k) + light + 0.53 * string;
        cluster.1 += balloon * (0.51 - 0.42 * k) + light + 0.47 * string;
    }
    cluster
}

pub(super) fn hat(x: f32, y: f32, t: f32) -> Ink {
    let (u, v) = turn(x, y - 0.044, 0.21 * t.sin());
    let brim = oval(u, v, 0.443, 0.073);
    let crown = rect(u, v - 0.154, 0.248 + 0.117 * v, 0.163);
    let inside = oval(u, v, 0.239, 0.041);
    let mut sparks = 0.;
    for i in 0..4 {
        let k = i as f32;
        let f = (0.28 * t + 0.25 * k).rem_euclid(1.);
        let p = u - 0.44 * f * (k * 7. + 2. * f).sin();
        let q = v + 0.53 * f;
        sparks += fade(f - 0.5, 0.5).sqrt()
            * (fade(p, 0.037) * fade(q, 0.121) + fade(q, 0.032) * fade(p, 0.132));
    }
    (
        brim * (1. - inside) + crown * 0.61 + sparks * 0.33,
        sparks
            + 0.19 * fade(len(u, v), 0.64)
            + line(v - 0.117, 0.035) * crown
            + 0.28 * fade(v, 0.31) * inside,
    )
}

pub(super) fn tea(x: f32, y: f32, t: f32) -> Ink {
    let (x, y) = turn(x + 0.105 * (0.91 * t).sin(), y, 0.088 * (t * 1.45).sin());
    let v = y - 0.168;
    let cup = oval(x, v + 0.174, 0.323, 0.348) * fill(-v - 0.17);
    let rim = oval(x, v + 0.168, 0.326, 0.07);
    let handle = line(len(x - 0.313, v + 0.04) - 0.109, 0.027);
    let u = x + 0.038 * (14. * y + 2.15 * t + 6. * x).sin();
    let steam =
        fade(tile(u, 0.138), 0.06) * fill(u.abs() - 0.196) * fill(y + 0.039) * fade(y + 0.11, 0.39);
    (
        cup * 0.78 + handle + oval(x, v - 0.188, 0.446, 0.043),
        rim * 0.82 + steam + 0.35 * cup * fade(x + 0.14, 0.132),
    )
}

pub(super) fn ice_cream(x: f32, y: f32, t: f32) -> Ink {
    let u = x - 0.234 * t.sin();
    let cone = fill(u.abs() + 0.54 * y - 0.21) * fill(-y);
    let waffle = line(tile(y + u, 0.09), 0.008) + line(tile(y - u, 0.09), 0.008);
    let scoop = oval(u, y + 0.146, 0.257, 0.246);
    let p = tile(u, 0.142);
    let h = 0.032 + 0.16 * wave(1.8 * t + 28. * (u - p));
    let drips = fill(segment(p, y + 0.057, 0., h) - 0.036) * fill(u.abs() - 0.194);
    let frost = scoop.max(drips);
    (
        frost * (0.84 + 0.16 * wave(17. * u + 9. * y)),
        cone * (0.49 + 0.38 * waffle) * (1. - frost)
            + 0.52 * oval(u + 0.081, y + 0.26, 0.078, 0.041),
    )
}

pub(super) fn candy(x: f32, y: f32, t: f32) -> Ink {
    let (u, v) = turn(x, y + 0.067 * (1.91 * t).sin(), 0.29 * t.sin());
    let r = len(u, v);
    let wrap =
        fill(v.abs() - 0.71 * (u.abs() - 0.17)) * fill(u.abs() - 0.529 - 0.027 * (66. * v).cos());
    let sweet = fill(r - 0.241);
    let stripe = wave(31. * u + 8. * v + 1.83 * t + 5. * r);
    let crease = wave(34. * v / (u.abs() + 0.07) + 1.64 * t);
    (
        sweet * stripe + wrap * (0.23 + 0.55 * crease),
        sweet * (1. - 0.8 * stripe) + wrap * (0.76 - 0.48 * crease),
    )
}

pub(super) fn cake(x: f32, y: f32, t: f32) -> Ink {
    let (x, y) = turn(x + 0.072 * t.sin(), y + 0.066, 0.084 * (1.38 * t).sin());
    let v = y - 0.18;
    let body = rect(x, v, 0.426, 0.165);
    let glaze = fill(v + 0.094 - 0.043 * (24. * x + t).sin()) * body;
    let p = tile(x, 0.219);
    let w = x - p;
    let candle = rect(p, y + 0.094, 0.032, 0.128) * fill(x.abs() - 0.304);
    let fire = oval(
        p - 0.017 * (4.3 * t + 22. * w).sin(),
        y + 0.301,
        0.042,
        0.068 + 0.027 * (3.8 * t + 14. * w).cos(),
    ) * fill(x.abs() - 0.304);
    let shine = fade(len(p, y + 0.301), 0.154) * fill(x.abs() - 0.31) * wave(3. * t + 19. * w);
    (
        body * (0.55 + 0.44 * glaze)
            + candle * (0.58 + 0.37 * wave(y * 65. + 22. * p))
            + fire * 0.37,
        fire + glaze * 0.85
            + body * line(v - 0.047, 0.018) * 0.69
            + shine * 0.75
            + oval(x, v - 0.195, 0.536, 0.037),
    )
}
