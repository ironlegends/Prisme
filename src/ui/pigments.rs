//! Direct HSV controls for two independent effect colors.
use super::picker::Hsv;
use super::*;
use std::{f32::consts::TAU, sync::LazyLock};

pub(super) fn inline(scene: Scene) -> bool {
    !matches!(scene, Scene::Screen | Scene::Heat)
}
fn selected(d: &Desk, which: usize) -> Hsv {
    let color = d.look.colors()[which];
    d.studio.hues[which]
        .filter(|p| p.to_rgb() == color)
        .unwrap_or_else(|| Hsv::from(color))
}
pub(super) fn change(d: &mut Desk, id: u32, n: i32) -> Result<(), String> {
    let which = ((id - 6200) / 3) as usize;
    if !inline(d.look.scene) || which > 1 || (d.look.scene == Scene::Solid && which == 1) {
        return Err("Réglages invalides".into());
    }
    let mut c = selected(d, which);
    match (id - 6200) % 3 {
        0 if (0..360).contains(&n) => c.h = n as f32 / 360.,
        1 if (0..=100).contains(&n) => c.s = n as f32 / 100.,
        2 if (0..=100).contains(&n) => c.v = n as f32 / 100.,
        _ => return Err("Réglages invalides".into()),
    }
    d.studio.hues[which] = Some(c);
    let mut pair = d.look.colors();
    pair[which] = c.to_rgb();
    [d.look.first, d.look.second] = pair;
    if d.look.scene == Scene::Audio {
        d.look.visual %= 6;
    }
    actions::apply(d);
    Ok(())
}
pub(super) fn panel(s: &mut Sheet, d: &Desk, [x, y, w, h]: Area, rate: i32) {
    let l = &d.look;
    let [mut speed, saturation, exposure] = fields::lighting(l);
    let two = l.scene != Scene::Solid;
    let gap = if h >= 434 { 8 } else { 5 };
    let separate = h >= 402 || !two;
    let slots = if two { 2 } else { 1 };
    let rows = if separate { 2 } else { 1 };
    let available = h - gap * (slots + rows + 1);
    let card_h = ((available - rows * 35 - 2 * 44) / slots).min(131);
    let slide_h = ((available - card_h * slots - 35 * rows) / 2).clamp(44, 73);
    let mut at = y;
    for i in 0..slots {
        color_panel(s, d, i as usize, [x, at, w, card_h]);
        at += card_h + gap;
    }
    let line = |y| [x, y, w, 35];
    let palette = |s: &mut Sheet, a| {
        if l.scene == Scene::Audio {
            s.combo(409, a, "Audio", sound::name(l.visual));
        } else {
            s.combo(407, a, "Palette", fields::palette_label(l));
        }
    };
    let style = |s: &mut Sheet, a| {
        if matches!(l.scene, Scene::Breathe | Scene::Solid) {
            let [x, y, w, h] = a;
            let p = &exposure;
            s.hint([x + 5, y, w - 67, h], p.title);
            s.number(p.id, [x + w - 62, y, 62, h], p.title, p.value)
                .explain("Cliquer pour saisir une valeur, ou utiliser la molette et les flèches.");
        } else {
            fields::axis(s, a, l);
        }
    };
    s.bg = BG;
    if separate {
        for i in 0..2 {
            let row = line(at);
            let [lx, ly, lw, lh] = row;
            let slot = [lx + 99, ly, lw - 99, lh];
            if i == 0 {
                s.hint(
                    [lx + 5, ly, 92, lh],
                    state_label(l.scene == Scene::Audio, "Audio", "Palette"),
                );
                palette(s, slot);
            } else if l.scene == Scene::Solid {
                style(s, parts(row, 2, 0, 6));
                s.btn(57, parts(row, 2, 1, 6), "Permuter");
            } else if l.scene == Scene::Breathe {
                exposure.slider(s, row);
            } else {
                s.hint([lx + 5, ly, 92, lh], "Orientation");
                style(s, slot);
            }
            at += 35 + gap;
        }
    } else {
        palette(s, parts(line(at), 2, 0, 5));
        style(s, parts(line(at), 2, 1, 5));
        at += 35 + gap;
    }
    if l.scene == Scene::Audio {
        speed.title = "Réactivité";
    }
    let parameter = if matches!(l.scene, Scene::Solid | Scene::Gradient) {
        saturation
    } else {
        speed
    };
    parameter.fader(s, [x, at, w, slide_h]);
    at += slide_h + gap;
    fields::rate(s, [x, at, w, slide_h], rate);
}

fn color_panel(s: &mut Sheet, d: &Desk, i: usize, [x, y, w, h]: Area) {
    let name = if i == 0 { "Couleur A" } else { "Couleur B" };
    let id = 6200 + 3 * i as u32;
    let p = selected(d, i);
    let top = if h >= 110 { 34 } else { 28 };
    s.bg = BOX;
    s.marks.push(Mark::Block([x, y, w, h], BOX, 7));
    s.text([x + 12, y + 1, w - 136, top], name, 14, 500, SOFT);
    s.add(
        56 + i as u32,
        [x + w - 122, y + 3, 115, top - 3],
        name,
        Kind::Swatch(p.to_rgb()),
    );
    let side = (h - top - 3).min(82);
    let angle = (p.h * 360.).round() as i32 % 360;
    let at = y + top + (h - top - side) / 2;
    s.add(
        id,
        [x + 8, at, side, side],
        "Teinte",
        Kind::Hue(Value::new(angle, 0, 359, "°")),
    );
    let left = side + 19;
    let height = (h - top - 4) / 2;
    let saturation = [
        Hsv { v: 1., s: 0., ..p }.to_rgb(),
        Hsv { v: 1., s: 1., ..p }.to_rgb(),
    ];
    let light = [[0; 3], Hsv { v: 1., ..p }.to_rgb()];
    for (j, (label, value, tints)) in [("Saturation", p.s, saturation), ("Luminosité", p.v, light)]
        .into_iter()
        .enumerate()
    {
        let position = [x + left, y + top + height * j as i32, w - left - 10, height];
        s.add(
            id + 1 + j as u32,
            position,
            label,
            Kind::Pigment(
                Value::new((value * 100.).round() as i32, 0, 100, " %"),
                tints,
            ),
        );
    }
}
pub(super) fn angle(x: i32, y: i32, side: i32) -> Option<i32> {
    let center = side as f32 * 0.5;
    let dx = x as f32 - center;
    let dy = y as f32 - center;
    if dx.hypot(dy) < center * 0.59 {
        return None;
    }
    Some((dx.atan2(-dy).rem_euclid(TAU) * 360. / TAU).round() as i32 % 360)
}

pub(super) fn wheel(dc: HDC, side: i32, value: Value, active: bool, focus: bool) {
    let emphasis = active || focus;
    static RING: LazyLock<Vec<u32>> = LazyLock::new(|| {
        (0..128 * 128)
            .map(|i| {
                let x = (i % 128) as f32 - 63.5;
                let y = (i / 128) as f32 - 63.5;
                let r = x.hypot(y);
                let h = x.atan2(-y).rem_euclid(TAU) / TAU;
                if (41.0..=55.0).contains(&r) {
                    rgb(Hsv {
                        h,
                        s: 0.86,
                        v: 0.98,
                    }
                    .to_rgb())
                } else {
                    BOX
                }
            })
            .collect()
    });
    blit(dc, [0, 0, side, side], &RING, 128, 128);
    if focus {
        let size = (side * 56 / 100) & !1;
        let offset = (side - size) / 2;
        frame(dc, [offset, offset, size, size], size / 2, BOX, INK);
    }
    let theta = value.current as f32 * TAU / 360.;
    let center = side / 2;
    let dx = (theta.sin() * side as f32 * 0.375).round() as i32;
    let dy = (-theta.cos() * side as f32 * 0.375).round() as i32;
    let rad = if emphasis { 6 } else { 5 };
    frame(
        dc,
        [center + dx - rad, center + dy - rad, rad * 2, rad * 2],
        rad,
        INK,
        BG,
    );
    mid(
        dc,
        &value.show(),
        [0, 0, side, side],
        if side < 69 { 12 } else { 14 },
        600,
        if emphasis { INK } else { SOFT },
    );
}
pub(super) fn channel(
    dc: HDC,
    title: &str,
    w: i32,
    h: i32,
    range: Value,
    tints: [Color; 2],
    active: bool,
) {
    let (start, end) = range.track(w);
    let y = h - 8;
    let at = start + (end - start) * range.current / 100;
    let row: [u32; 96] =
        std::array::from_fn(|i| rgb(studio::mix(tints[0], tints[1], i as f32 / 95.)));
    blit(dc, [start, y - 2, end - start, 4], &row, 96, 1);
    let r = if active { 6 } else { 5 };
    frame(dc, [at - r, y - r, 2 * r, 2 * r], r, INK, BG);
    label(dc, title, [start, 0, end - start, h - 14], 12, 500, SOFT);
    let side = end + 12;
    let height = (h - 5).min(25);
    let area = [side, (h - height) / 2, w - side, height];
    frame(
        dc,
        area,
        5,
        if active { SELECTED } else { PANEL },
        if active { INK } else { BOX },
    );
    mid(dc, &range.show(), area, 13, 550, INK);
}
#[test]
fn wheel_angles_use_the_visible_ring_and_the_center_opens_precise_entry() {
    assert_eq!(angle(40, 40, 80), None);
    assert_eq!(angle(40, 7, 80), Some(0));
    assert_eq!(angle(73, 40, 80), Some(90));
    assert_eq!(angle(40, 73, 80), Some(180));
    assert_eq!(angle(7, 40, 80), Some(270));
}
