//! Vue des réglages SignalRGB. Les indices sont locaux à l’import et ne sont jamais envoyés à un autre logiciel.
use super::*;
use crate::{
    i18n::{decimal, tr},
    signal_import::{CurveInfo, Reference},
};

const PAGE: usize = 4;

fn name(text: &str, index: usize) -> String {
    format!("{}   {}", tr(text), index + 1)
}
fn num(v: f64) -> String {
    format!("{v:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', decimal())
}
fn ratio(v: f64) -> String {
    if (0.0..=1.0).contains(&v) {
        format!("{} %", num(v * 100.0))
    } else {
        num(v)
    }
}
fn selection(s: &mut Sheet, id: u32, [x, y, w, _]: Area, key: &str, count: usize, selected: usize) {
    let a = [x + 15, y + 15, w - 30, 36];
    if count == 0 {
        s.hint(a, "Aucune correspondance");
        return;
    }
    s.combo(id, a, key, format!("{}  /  {count}", name(key, selected)));
}
pub(super) fn draw(s: &mut Sheet, d: &Desk, data: &Reference) {
    let pref = &d.preferences;
    let [x, y, w, h] = s.work;
    s.link(4251, [x, y, 180, 35], "Cooling", "\u{E72B}");
    s.title([x + 202, y, w - 438, 35], "Référence SignalRGB");
    s.right([x + w - 225, y, 225, 35], "Lecture seule", 14, SKY);
    let left = (w * 38 / 100).min(480);
    let top = y + 51;
    let body = h - 56;
    let r = x + left + 14;
    let width = w - left - 14;
    let fans = [x, top, left, body];
    let curves = [r, top, width, body];
    s.panel(fans);
    s.panel(curves);
    s.bg = PANEL;
    selection(s, 4252, fans, "Contrôle", data.fans.len(), pref.fan);
    s.title([x + 18, top + 63, left - 36, 32], "Sondes et seuils");
    if let Some(fan) = data.fans.get(pref.fan) {
        let yes = fan
            .configured
            .map(|b| tr(if b { "Oui" } else { "Non" }).to_string());
        let rows = [
            ("Configuré", yes),
            ("Courbe", fan.curve.map(|n| name("Courbe", n))),
            ("Sonde", fan.sensor.map(|n| format!("#{n}"))),
            ("Démarrage", fan.start.map(ratio)),
            ("Seuil de blocage", fan.stall.map(ratio)),
            ("Décalage de vitesse", fan.speed_offset.map(num)),
            ("Décalage de température", fan.temp_offset.map(num)),
        ];
        let step = ((body - 150) / 7).min(54);
        for (i, (key, value)) in rows.into_iter().enumerate() {
            let pos = top + 101 + step * i as i32;
            s.fill([x + 18, pos, left - 36, 1], LINE);
            s.hint([x + 18, pos, left - 137, step], key);
            s.right(
                [x + left - 115, pos, 97, step],
                value.unwrap_or_else(|| "—".into()),
                14,
                INK,
            );
        }
    }
    s.meta(
        [x + 18, top + body - 45, left - 36, 32],
        "Pas de liaison matérielle",
    );
    selection(s, 4253, curves, "Courbe", data.curves.len(), pref.curve);
    if let Some(c) = data.curves.get(pref.curve) {
        if c.points.is_empty() {
            s.hint(
                [r + 18, top + 68, width - 36, 26],
                "Courbe sans graphique en pourcentage",
            );
        } else {
            let total = c.points.len().div_ceil(PAGE);
            let index = pref.points_page.min(total - 1);
            let points = page(&c.points, index, PAGE);
            let table = top + body - 192;
            s.art(
                [r + 18, top + 69, width - 36, table - top - 83],
                Surface::Fans,
            );
            let titles = [
                state_label(c.relative, "Position relative", "Position"),
                "Vitesse",
                "Exposant",
            ];
            let step = (width - 36) / 3;
            for (i, key) in titles.into_iter().enumerate() {
                let l = r + 18 + i as i32 * step;
                s.meta([l, table, step - 6, 24], key);
                for (j, pt) in points.iter().enumerate() {
                    let t = table + 25 + j as i32 * 27;
                    let f = if c.relative && i < 2 { ratio } else { num };
                    s.text([l, t, step - 6, 27], f(f64::from(pt[i])), 15, 550, INK);
                }
            }
            s.fill([r + 18, table + 24, width - 36, 1], LINE);
            s.meta(
                [r + 18, table + 142, width - 190, 31],
                "Valeurs enregistrées",
            );
            pager(s, 4254, [r + 16, table + 142, width - 32, 31], index, total);
        }
    }
    s.bg = BG;
}

pub(in crate::ui::instruments) fn plot(dc: HDC, [x, y, w, h]: Area, c: &CurveInfo) {
    let cap = |axis: usize| c.points.iter().map(|p| p[axis]).fold(1.0, f32::max);
    let xmax = cap(0);
    let ymax = cap(1);
    let pos = |pt: &[f32; 3]| {
        [
            x + 7 + ((w - 14) as f32 * pt[0] / xmax).round() as i32,
            y + h - 7 - ((h - 14) as f32 * pt[1] / ymax).round() as i32,
        ]
    };
    for j in 0..=4 {
        let n = y + 7 + (h - 14) * j / 4;
        line(dc, [x, n], [x + w, n], 1, LINE);
    }
    // Les segments relient seulement les points saisis. Aucune consigne n’est dérivée de ce dessin.
    for pair in c.points.windows(2) {
        line(dc, pos(&pair[0]), pos(&pair[1]), 2, ACCENT);
    }
    for pt in &c.points {
        let [l, t] = pos(pt);
        rounded(dc, [l - 5, t - 5, 11, 11], 5, ACCENT);
        rounded(dc, [l - 2, t - 2, 5, 5], 2, INK);
    }
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    if id == 4251 {
        d.preferences.signal_view = false;
        if d.cooler.data.is_none() && !d.cooler.busy {
            d.job(Job::Cooling);
        }
        return Ok(());
    }
    let p = &mut d.preferences;
    let data = p.cooling().ok_or("Profil absent.")?;
    let pick = |key: &str, n: usize, selected: usize| {
        let names = (0..n).map(|i| name(key, i)).collect::<Vec<_>>();
        native::menu(hwnd, id, &names, Some(selected))
    };
    match id {
        4250 => {
            p.signal_view = true;
            actions::navigate(d, 4);
        }
        4252 if !data.fans.is_empty() => {
            if let Some(n) = pick("Contrôle", data.fans.len(), p.fan) {
                let curve = data.fans[n].curve;
                p.fan = n;
                if let Some(curve) = curve {
                    p.curve = curve;
                    p.points_page = 0;
                }
            }
        }
        4253 if !data.curves.is_empty() => {
            if let Some(n) = pick("Courbe", data.curves.len(), p.curve) {
                p.curve = n;
                p.points_page = 0;
            }
        }
        4254 => p.points_page = p.points_page.saturating_sub(1),
        4255 => {
            let last = data
                .curves
                .get(p.curve)
                .map_or(0, |c| c.points.len().div_ceil(PAGE).saturating_sub(1));
            p.points_page = (p.points_page + 1).min(last);
        }
        _ => {}
    }
    Ok(())
}
