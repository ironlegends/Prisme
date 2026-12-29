//! Capteurs en lecture et préparation explicite d’une copie de profil.
use super::dashboard as archive;
use super::*;
use crate::history::Metric;
use crate::i18n::{decimal, tr};
use crate::studio::{ChartStyle, Dashboard};

mod apps;
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(super) use apps::name as app_name;
pub(super) use apps::{Line, Panel, draw as draw_line};

// Un tableau ne remplace que les quatre capteurs. Le profil conserve les réglages du tracé.
const PRESETS: [(&str, [Metric; 4]); 6] = {
    use Metric::*;
    [
        ("Général", [Cpu, Ram, Gpu, Temperature]),
        ("Jeu", [Gpu, GpuClock, Cpu, Vram]),
        ("Refroidissement", [Temperature, Fans, Power, Gpu]),
        ("Mémoire", [Ram, Vram, MemoryLoad, MemoryClock]),
        ("Carte mère", [CpuTemperature, CpuRpm, CaseRpm, PumpRpm]),
        ("Prisme", [PrismeCpu, PrismeRam, Cpu, Ram]),
    ]
};

fn preset_index(cfg: &Dashboard) -> Option<usize> {
    PRESETS.iter().position(|(_, items)| *items == cfg.items)
}

fn choose_preset(cfg: &mut Dashboard, index: usize) {
    cfg.limits = PRESETS[index].1.map(|m| {
        cfg.items
            .iter()
            .position(|&old| old == m)
            .map_or(0, |i| cfg.limits[i])
    });
    cfg.items = PRESETS[index].1;
}

const CARDS: Area = [232, 94, 972, 133];

fn top([x, y, w, h]: Area, compact: bool) -> Area {
    [x, y, w, if compact { 82 } else { (h / 3).clamp(134, 217) }]
}
fn compact(d: &Desk, [_, _, _, h]: Area) -> bool {
    d.look.dashboard.compact || d.apps.tall() && h < 450
}
/// Sous les cartes : la courbe et ceux qui en répondent.
fn below(d: &Desk, a @ [x, y, w, h]: Area) -> Area {
    let used = top(a, compact(d, a))[3] + 10;
    [x, y + used, w, h - used]
}
fn plot_of([x, y, w, h]: Area, metric: Metric) -> Area {
    let axis = if matches!(metric.unit(), "MHz" | "RPM" | "MiB") {
        98
    } else {
        68
    };
    [x + axis, y + 58, w - axis - 25, h - 138]
}

pub fn dashboard(s: &mut Sheet, d: &Desk) {
    let [x, y, w, h] = s.work;
    let cfg = &d.look.dashboard;
    let i = d.focus_card;
    let name = preset_index(cfg).map_or("Personnalisé", |i| PRESETS[i].0);
    s.combo(
        830,
        [x, y, 224, 35],
        "Choisir les quatre capteurs du tableau",
        format!("Tableau · {name}"),
    );
    s.toggle(
        348,
        [x + 236, y, 208, 35],
        "Suivi en arrière-plan",
        d.monitor_background,
    );
    s.btn(349, [x + w - 244, y, 152, 35], "Exporter en CSV")
        .explain(
            "Le CSV contient les 14 capteurs matériels. Les mesures de Prisme restent en mémoire.",
        )
        .when(!d.history.is_empty(), "Attends le premier relevé.");
    s.danger(104, [x + w - 84, y, 84, 35], "Effacer")
        .explain("Effacer l’historique en mémoire");

    let chart = [x, y + 46, w, h - 150];
    s.art(chart, Surface::Chart);
    let below = below(d, chart);
    s.bg = PANEL;
    if !d.apps.full() {
        let [cx, cy, cw, _] = apps::split(below).0;
        let width = periods(cw);
        s.tabs(
            [cx + cw - width - 12, cy + 8, width, 32],
            4,
            [(340, "Direct"), (341, "1 h"), (342, "6 h"), (343, "24 h")]
                .map(|(id, title)| (id, title, id == 340 + u32::from(cfg.window))),
        );
    }
    apps::compose(s, d, below);

    s.bg = BG;
    archive::controls(s, d, [x, y + h - 92, w, 36]);
    let row = |left, width| [x + left, y + h - 47, width, 36];
    s.combo(
        540,
        row(0, 184),
        "Capteur de la carte sélectionnée",
        cfg.items[i].title(),
    );
    s.color(546, row(192, 102), "Tracé", cfg.colors[i]);
    s.combo(547, row(302, 132), "Graphique", cfg.styles[i].name());
    s.btn(346, row(446, 83), "Réduire")
        .when(cfg.sizes[i] > 3, "Largeur minimale");
    s.btn(347, row(537, 83), "Élargir")
        .when(cfg.sizes[i] < 6, "Largeur maximale");
    s.meta(
        row(638, w - 756),
        state_label(
            w >= 990,
            "Touches 1 à 4 ou glisser-déposer",
            "Touches 1 à 4",
        ),
    );
    s.quiet(350, row(w - 114, 114), "Par défaut")
        .explain("Rétablir les capteurs, les tracés, les largeurs et la période d’origine.");
}

fn periods(width: i32) -> i32 {
    (width * 42 / 100).clamp(208, 290)
}

fn scaled(from: Area, to: Area, [x, y, w, h]: Area) -> Area {
    let [a, b] = adapt([x, y], from, to);
    let [r, t] = adapt([x + w, y + h], from, to);
    [a, b, r - a, t - b]
}

fn nearest_sample(px: i32, origin: i32, width: i32, count: usize) -> usize {
    if count < 2 || width < 1 {
        return 0;
    }
    let pos = (px - origin).clamp(0, width) as usize;
    (pos * (count - 1) + width as usize / 2) / width as usize
}

fn hover_sample(px: i32, origin: i32, width: i32, values: &[Option<u32>]) -> usize {
    // Sur 24 h, deux minutes peuvent partager un pixel. Ne consulte que la
    // colonne réellement tracée, même si toutes ses valeurs sont absentes.
    if width > 0 && values.len() > width as usize {
        let pos = (px - origin).clamp(0, width) as usize;
        let last = values.len() - 1;
        let start = (pos * last).div_ceil(width as usize);
        let stop = ((pos + 1) * last)
            .div_ceil(width as usize)
            .min(values.len());
        return (start..stop)
            .find(|&i| values[i].is_some())
            .unwrap_or(start);
    }
    nearest_sample(px, origin, width, values.len())
}

fn time_label(age: usize, live: bool) -> String {
    // Le mode direct garde l’ordre des relevés, pas l’heure précise de chaque mesure.
    match (live, age) {
        (true, 0) => "Dernier relevé".into(),
        (true, n) => format!("≈ −{n} s"),
        (false, 0) => "Maintenant".into(),
        (false, n @ 1..60) => format!("−{n} min"),
        (false, n) if n.is_multiple_of(60) => format!("−{} h", n / 60),
        (false, n) => format!("−{} h {:02}", n / 60, n % 60),
    }
}

fn readable(c: Color) -> u32 {
    // Les teintes foncées du nuancier gardent une part de blanc sur le fond sombre.
    let l = luma_milli(c) / 1000;
    if l < 118 {
        rgb(studio::mix(
            c,
            [255; 3],
            (118 - l) as f32 / (255 - l) as f32,
        ))
    } else {
        rgb(c)
    }
}

fn tint(base: u32, ink: u32, amount: f32) -> u32 {
    let [_, r, g, b] = base.to_be_bytes();
    let [_, u, v, w] = ink.to_be_bytes();
    rgb(studio::mix([r, g, b], [u, v, w], amount))
}

// L’anneau part de midi et tourne dans le sens horaire. Une valeur manquante
// laisse la piste vide, sans inventer un relevé à zéro.
fn dial(side: i32, fraction: f32, ink: u32) -> Vec<u32> {
    let radius = side as f32 / 2.;
    let thickness = radius * 0.22;
    let track = tint(PANEL, ink, 0.17);
    let (sin, cos) = (fraction * std::f32::consts::TAU).sin_cos();
    let mut pixels = vec![PANEL; (side * side) as usize];
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let u = (i % side as usize) as f32 + 0.5 - radius;
        let v = (i / side as usize) as f32 + 0.5 - radius;
        let edge = radius - (u * u + v * v).sqrt();
        let cover = (edge.min(thickness - edge) + 0.5).clamp(0., 1.);
        if cover > 0. {
            // Distance signée aux rayons de début et de fin, lissée sur un pixel.
            let end = -u * cos - v * sin;
            let arc = if fraction <= 0. {
                0.
            } else if fraction >= 1. {
                1.
            } else if fraction <= 0.5 {
                u.min(end) + 0.5
            } else {
                u.max(end) + 0.5
            };
            *pixel = tint(PANEL, tint(track, ink, arc), cover);
        }
    }
    pixels
}

// Les interruptions du suivi restent vides, y compris entre deux mesures
// isolées. Le dégradé s’arrête aux points réels de la courbe.
fn curve_heights([x, y, w, h]: Area, points: impl Iterator<Item = Option<Pt>>) -> Vec<i32> {
    let mut heights = vec![h; w as usize];
    let mut last: Option<Pt> = None;
    for point in points {
        if let (Some([l, t]), Some([r, b])) = (last, point) {
            for col in (l.max(x))..r.min(x + w) {
                heights[(col - x) as usize] = t - y + (b - t) * (col - l) / (r - l);
            }
        }
        last = point;
    }
    heights
}

fn under_curve(
    dc: HDC,
    a @ [_, _, w, h]: Area,
    points: impl Iterator<Item = Option<Pt>>,
    ink: u32,
) {
    if w < 1 || h < 1 || w.saturating_mul(h) > 4_000_000 {
        return;
    }
    let heights = curve_heights(a, points);
    let mut pixels = vec![PANEL; (w * h) as usize];
    for (row, line) in pixels.chunks_exact_mut(w as usize).enumerate() {
        let fill = tint(PANEL, ink, 0.025 + 0.23 * (1. - row as f32 / h as f32));
        for (pixel, &start) in line.iter_mut().zip(&heights) {
            if row as i32 >= start {
                *pixel = fill;
            }
        }
    }
    blit(dc, a, &pixels, w, h);
}

fn reading(metric: Metric, value: u32) -> String {
    if metric.divisor() == 10 {
        format!("{}{}{}", value / 10, decimal(), value % 10)
    } else {
        value.to_string()
    }
}

fn card_detail(m: Metric, latest: Option<&crate::monitor::Metrics>, value: Option<u32>) -> String {
    let who = latest
        .and_then(|v| apps::busiest(v, m, 1).pop())
        .map(|(name, part)| format!("{name} {part}"));
    let text = match m {
        Metric::Cpu | Metric::Gpu if who.is_some() => return who.unwrap(),
        Metric::Cpu => "Charge globale",
        Metric::PrismeCpu => "Capacité totale",
        Metric::PrismeRam => "Mémoire résidente",
        Metric::Gpu => "Charge graphique",
        Metric::Power => "Puissance GPU",
        Metric::Temperature => "Capteur NVIDIA",
        Metric::Fans => "Consigne maximale",
        Metric::GpuClock => "Cœur graphique",
        Metric::MemoryClock => "Mémoire vidéo",
        Metric::MemoryLoad => "Contrôleur mémoire",
        // Metric::live ne fournit une valeur que pour un capteur encore frais.
        Metric::CpuTemperature | Metric::CpuRpm | Metric::CaseRpm | Metric::PumpRpm => latest
            .and_then(|v| v.board.as_ref())
            .filter(|_| value.is_some())
            .map_or("En attente du capteur", |b| b.source),
        Metric::Vram | Metric::Ram => {
            let memory = latest.and_then(|v| {
                if m == Metric::Ram {
                    v.used_mib.zip(v.total_mib)
                } else {
                    v.vram_used_mib.zip(v.vram_total_mib)
                }
            });
            let memory = memory.map(|(used, total)| {
                format!(
                    "{:.1} / {:.1} {}",
                    used as f64 / 1024.,
                    total as f64 / 1024.,
                    tr("Gio")
                )
                .replace('.', decimal())
            });
            return memory
                .into_iter()
                .chain(who)
                .collect::<Vec<_>>()
                .join(" · ");
        }
    };
    crate::i18n::text(text)
}

fn draw_cards(dc: HDC, cards: Area, d: &Desk, ts: u64, compact: bool) {
    let cfg = &d.look.dashboard;
    let latest = archive::latest(d, ts);
    let at = std::time::Instant::now();
    let grid = match d.drag {
        Some(Drag::Card((_, grid))) => grid,
        _ => archive::areas(cfg),
    };
    for (i, base) in grid.into_iter().enumerate() {
        let [l, t, r, b] = scaled(CARDS, cards, base);
        let on = i == d.focus_card;
        let m = cfg.items[i];
        let ink = readable(cfg.colors[i]);
        let value = latest.and_then(|v| m.live(v, ts));
        let (edge, text) = if on { (ink, ink) } else { (LINE, INK) };
        frame(dc, [l, t, r, b], 7, PANEL, edge);
        let row = |offset, height| [l + 12, t + offset, r - 24, height];
        label(dc, &tr(m.title()), row(5, 21), 14, 600, INK);
        if let Some(alert) = archive::alert(d, i, ts, at) {
            label(dc, &tr(alert), row(25, 18), 12, 600, DANGER);
            block(dc, row(b - 5, 3), DANGER);
        } else {
            let detail = card_detail(m, latest, value);
            label(dc, &detail, row(25, 18), 12, 400, MUTED);
        }
        let number = value.map_or_else(|| "—".to_owned(), |v| reading(m, v));
        if compact {
            let reading = format!("{number} {}", m.unit());
            label(dc, &reading, row(42, 32), 22, 600, text);
            continue;
        }
        let side = (b - 54).min(r - 22);
        let left = l + r / 2 - side / 2;
        let cy = t + (b + 36) / 2;
        let size = scale(side).clamp(1, 360);
        let fraction = (value.unwrap_or(0) as f32 / m.scale() as f32).min(1.);
        let pixels = dial(size, fraction, ink);
        blit(dc, [left, cy - side / 2, side, side], &pixels, size, size);
        let font_size = (side / 4)
            .clamp(20, 32)
            .min(side * 11 / (10 * number.len() as i32));
        mid(
            dc,
            &number,
            [left, cy - 9 - font_size / 2, side, font_size + 3],
            font_size,
            600,
            INK,
        );
        mid(
            dc,
            m.unit(),
            [left, cy + font_size / 2 - 7, side, 19],
            13,
            500,
            SOFT,
        );
    }
}

fn draw_trace(
    dc: HDC,
    area: Area,
    style: ChartStyle,
    ink: u32,
    points: impl ExactSizeIterator<Item = Option<Pt>>,
) {
    let [_, y, w, h] = area;
    let bw = (w / points.len() as i32 - 1).clamp(1, 20);
    let mut last = None;
    for point in points {
        match (point, style, last) {
            (Some(p), ChartStyle::Line, Some(prev)) => line(dc, prev, p, 2, ink),
            (Some([x, t]), ChartStyle::Bars, _) => {
                block(dc, [x - bw / 2, t, bw, (y + h - t).max(1)], ink)
            }
            (Some([x, t]), _, _) => rounded(dc, [x - 3, t - 3, 6, 6], 3, ink),
            _ => {}
        }
        last = point;
    }
    if let (ChartStyle::Line, Some([x, y])) = (style, last) {
        rounded(dc, [x - 4, y - 4, 8, 8], 4, ink);
    }
}

pub fn chart(dc: HDC, a: Area, d: &Desk) {
    let ts = archive::now();
    let cfg = &d.look.dashboard;
    let small = compact(d, a);
    draw_cards(dc, top(a, small), d, ts, small);
    let below = below(d, a);
    frame(dc, below, 7, PANEL, LINE);
    if d.apps.full() {
        return;
    }
    let curve @ [x, y, w, h] = apps::split(below).0;
    block(dc, [x + w, y + 12, 1, h - 24], LINE);
    let focus = d.focus_card;
    let metric = cfg.items[focus];
    let unit = metric.unit();
    let span = archive::SPANS[cfg.window as usize];
    let live = span == 0;
    let vals = if live {
        let padding = SENSOR_HISTORY_CAPACITY.saturating_sub(d.history.len());
        std::iter::repeat_n(None, padding)
            .chain(d.history.iter().map(|m| metric.value(m)))
            .collect()
    } else {
        d.sensors.log().archive.series(ts, span, metric)
    };
    let (lo, hi, sum, count) = vals
        .iter()
        .flatten()
        .fold((u32::MAX, 0u32, 0., 0usize), |(lo, hi, sum, count), &v| {
            (lo.min(v), hi.max(v), sum + f64::from(v), count + 1)
        });
    let max = metric.scale().max(hi).div_ceil(4) * 4;
    let (time, bucket) = if live {
        ("90 derniers relevés", "relevés")
    } else {
        ("Moyenne par minute", "min")
    };
    let heading = format!("{}   ·   {}", tr(metric.title()), tr(time));
    let width = w - periods(w) - 36;
    label(dc, &heading, [x + 16, y + 6, width, 36], 16, 600, INK);
    let plot @ [x0, y0, cw, ch] = plot_of(curve, metric);
    let ink = readable(cfg.colors[focus]);
    let style = cfg.styles[focus];
    let last = vals.len() - 1;
    let x_at = |i: usize| x0 + (cw as usize * i / last) as i32;
    let y_at = |v: u32| y0 + ch - (u64::from(v) * ch as u64 / u64::from(max)) as i32;
    let points = vals
        .iter()
        .enumerate()
        .map(|(i, n)| n.map(|v| [x_at(i), y_at(v)]));
    let with_unit = |v| format!("{} {unit}", reading(metric, v));
    if style == ChartStyle::Line && count >= 2 {
        under_curve(dc, plot, points.clone(), ink);
    }
    for i in 0..=4 {
        let y = y0 + i * ch / 4;
        line(dc, [x0, y], [x0 + cw, y], 1, BOX);
        end(
            dc,
            &with_unit(max * (4 - i as u32) / 4),
            [x, y - 10, x0 - x - 8, 20],
            12,
            SOFT,
        );
        // Sur une courbe étroite, une heure sur deux.
        if cw < 460 && i % 2 == 1 {
            continue;
        }
        let age = ((vals.len() * (4 - i) as usize + 2) / 4).min(last);
        let tick = x_at(last - age);
        line(dc, [tick, y0 + ch], [tick, y0 + ch + 4], 1, CONTROL_LINE);
        mid(
            dc,
            &tr(&time_label(age, live)),
            [tick - if i == 4 { 94 } else { 55 }, y0 + ch + 6, 110, 22],
            13,
            400,
            SOFT,
        )
    }
    let limit = cfg.limits[focus];
    if (1..=max).contains(&limit) {
        let y = y_at(limit);
        for x in (x0..x0 + cw).step_by(10) {
            line(dc, [x, y], [(x + 5).min(x0 + cw), y], 1, DANGER);
        }
    }
    let detail = if count == 0 {
        mid(dc, &tr("En attente du capteur"), plot, 14, 500, SOFT);
        crate::i18n::text("Aucun relevé sur la période")
    } else {
        draw_trace(dc, plot, style, ink, points);
        // Un relevé par rang quand la courbe est en direct, le plus récent à droite.
        let sample_at = |i: usize| {
            let missing = vals.len() - d.history.len().min(vals.len());
            d.history.get(i.checked_sub(missing)?).filter(|_| live)
        };
        let held = d.apps.held().and_then(|t| {
            (0..vals.len()).find(|&i| sample_at(i).is_some_and(|m| m.sampled_at == Some(t)))
        });
        if let Some(i) = held {
            block(dc, [x_at(i) - 1, y0, 2, ch], ACCENT);
        }
        let over = client_cursor()
            .filter(|&p| inside([x0, y0, cw + 1, ch + 1], p))
            .map(|[px, _]| hover_sample(px, x0, cw, &vals));
        if let Some(i) = over.or(held) {
            let u = x_at(i);
            line(dc, [u, y0], [u, y0 + ch], 1, SOFT);
            let (t, sample) = if let Some(value) = vals[i] {
                let t = y_at(value);
                frame(dc, [u - 5, t - 5, 10, 10], 5, ink, INK);
                (t, with_unit(value))
            } else {
                (y0 + ch, String::from("—"))
            };
            let offset = time_label(last - i, live);
            let txt = format!("{}   ·   {sample}", tr(&offset));
            let who = sample_at(i).map_or_else(Vec::new, |m| apps::busiest(m, metric, 3));
            let left = (u - 120).clamp(x0, x0 + cw - 240);
            let tall = if who.is_empty() {
                34
            } else {
                40 + 20 * who.len() as i32
            };
            let top = if t < y0 + tall + 18 {
                (t + 12).min(y0 + ch - tall)
            } else {
                t - tall - 12
            };
            frame(dc, [left, top, 240, tall], 8, PANEL, CONTROL_LINE);
            mid(dc, &txt, [left, top, 240, 34], 14, 550, INK);
            for (n, (name, part)) in who.iter().enumerate() {
                let row = top + 32 + 20 * n as i32;
                label(dc, name, [left + 12, row, 138, 20], 13, 400, SOFT);
                end(dc, part, [left + 150, row, 78, 20], 13, INK);
            }
        }
        let lo = reading(metric, lo);
        let hi = reading(metric, hi);
        let mean = sum / count as f64 / f64::from(metric.divisor());
        format!(
            "{}   {lo} {unit}        {}   {mean:.1} {unit}        {}   {hi} {unit}",
            tr("Minimum"),
            tr("Moyenne"),
            tr("Maximum")
        )
        .replace('.', decimal())
    };
    block(dc, [x + 16, y + h - 44, w - 32, 1], LINE);
    let wide = w >= 640;
    let room = if wide { w - 192 } else { w - 32 };
    label(dc, &detail, [x + 16, y + h - 39, room, 30], 14, 500, INK);
    if wide {
        let coverage = format!("{count} / {} {}", vals.len(), tr(bucket));
        end(dc, &coverage, [x + w - 176, y + h - 39, 160, 30], 13, SOFT)
    }
}

fn fan_help(c: &Cooler) -> [&'static str; 3] {
    if c.busy {
        return [
            "Import ou opération en cours…",
            "Attends la fin de l’opération avant de modifier la courbe.",
            "Opération en cours",
        ];
    }
    if c.selected().is_none() {
        return [
            "Aucune courbe disponible",
            "Vérifie le profil, puis réimporte-le.",
            "Aucune courbe",
        ];
    }
    if !c.editable() {
        return [
            "Courbe en lecture seule. L’export est désactivé.",
            c.data
                .as_ref()
                .map_or("Courbe protégée.", |data| data.export_reason(c.curve)),
            "Lecture seule",
        ];
    }
    [
        "Glisse un point vers le haut. La courbe grise montre les valeurs d’origine.",
        "L’export crée une copie. Le profil d’origine ne change pas.",
        "Courbe d’origine",
    ]
}

#[cfg(prisme_live)]
mod deck;

#[cfg(prisme_live)]
mod tuning;

#[cfg(prisme_live)]
pub(super) use deck::Deck;

#[cfg(prisme_live)]
pub(super) use tuning::Tuner;

mod cooling;

pub use cooling::fans;

pub(super) use cooling::{Plans, Simulation, local::Workshop};

fn editor(s: &mut Sheet, p: &Cooler, data: &crate::cooling::Cooling) {
    let (left, right) = s.stage();
    let [x, y, w, h] = left;
    let curve = p.selected();
    let title = curve.map_or_else(|| crate::i18n::text("Aucune courbe"), |c| c.name.clone());
    s.combo(541, [x, y, w, 38], "Courbe", title).when(
        !data.curves.is_empty() && !p.busy,
        "Aucune courbe disponible.",
    );
    s.art([x, y + 55, w, h - 266], Surface::Fans);
    let ready = p.editable() && !p.busy;
    let modified = p.modified();
    let y = y + h - 200;
    if let Some([temp, speed]) = p.points.get(p.point) {
        let old = curve
            .and_then(|c| c.points.get(p.point))
            .map_or(0., |p| p[1]);
        s.combo(
            542,
            [x, y, 142, 36],
            "Point",
            format!("{temp:.1} °C").replace('.', decimal()),
        );
        s.slider(
            543,
            [x + 161, y, w - 164, 36],
            "Consigne",
            Value::new(speed.round() as i32, old.ceil() as i32, 100, " %"),
        )
        .when(
            ready && old > 0. && old < 100.,
            "Arrêt ou point protégé par la courbe active.",
        );
    }
    for (i, title) in ["Origine", "+5 points", "+10 points", "+15 points"]
        .into_iter()
        .enumerate()
    {
        s.btn(
            94 + i as u32,
            parts([x, y + 51, w, 35], 4, i as i32, 7),
            title,
        )
        .when(ready, "Courbe protégée.");
    }
    let [help, detail, status] = fan_help(p);
    s.meta([x, y + 99, w, 24], help);
    s.meta([x, y + 122, w, 22], detail);
    s.primary(98, [x + w - 200, y + 153, 200, 38], "Exporter une copie")
        .when(
            ready && modified,
            if ready {
                "Modifie un point admissible avant d’exporter."
            } else {
                help
            },
        );
    let state = if modified && !p.busy {
        "Copie modifiée"
    } else {
        status
    };
    s.text(
        [x, y + 153, w - 214, 38],
        state,
        14,
        600,
        if modified { ACCENT } else { SOFT },
    );
    cooling::curve_details(s, p, data, right);
}

fn plot([x, y, w, h]: Area) -> Area {
    [x + 55, y + 24, w - 79, h - 67]
}

fn graph_point(a: Area, [t, p]: [f32; 2]) -> Pt {
    let [x, y, w, h] = plot(a);
    [
        x + (w as f32 * t.clamp(0., 120.) / 120.).round() as i32,
        y + h - (h as f32 * p / 100.).round() as i32,
    ]
}

fn fan_hit(a: Area, points: &[[f32; 2]], pt: Pt) -> Option<usize> {
    if !inside(a, pt) {
        return None;
    }
    points
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let [x, y] = graph_point(a, v);
            (i, (x - pt[0]).pow(2) + (y - pt[1]).pow(2))
        })
        .min_by_key(|t| t.1)
        .filter(|&(_, dist)| dist <= 22 * 22)
        .map(|(i, _)| i)
}

fn fan_tip_area(a: Area, [px, py]: Pt) -> Area {
    let [x, y, w, h] = plot(a);
    let left = if px < x + w / 2 { px + 18 } else { px - 198 };
    let top = (py - 41).clamp(y, y + (h - 82).max(0));
    [left, top, 180, 82]
}

fn fan_hint(dc: HDC, a: Area, value: [f32; 2], original: f32) {
    let [px, py] = graph_point(a, value);
    let hint @ [left, top, ..] = fan_tip_area(a, [px, py]);
    let [temp, speed] = value;
    frame(dc, [px - 10, py - 10, 20, 20], 10, PANEL, INK);
    rounded(dc, [px - 6, py - 6, 12, 12], 6, ACCENT);
    frame(dc, hint, 6, BOX, ACCENT);
    label(
        dc,
        &format!("{temp:.1} °C").replace('.', decimal()),
        [left + 13, top + 6, 154, 23],
        15,
        600,
        INK,
    );
    for (row, name, pct, color) in [
        (30, "Origine", original, SOFT),
        (52, "Consigne", speed, ACCENT),
    ] {
        label(dc, &tr(name), [left + 13, top + row, 82, 22], 14, 500, INK);
        end(
            dc,
            &format!("{pct} %").replace('.', decimal()),
            [left + 95, top + row, 72, 22],
            14,
            color,
        );
    }
}

fn fan_grid(dc: HDC, [x, y, w, h]: Area) {
    for i in 0..=12 {
        let col = x + w * i / 12;
        let ink = if i % 2 == 0 { SELECTED } else { LINE };
        line(dc, [col, y], [col, y + h], 1, ink);
    }
    for i in 0..=4 {
        let t = y + h * i / 4;
        line(dc, [x, t], [x + w, t], 1, SELECTED);
        let tick = format!("{} %", 100 - i * 25);
        end(dc, &tick, [x - 52, t - 12, 44, 24], 12, SOFT)
    }
    for i in 0..=6 {
        let area = [x + w * i / 6 - 23, y + h + 8, 46, 22];
        mid(dc, &format!("{} °C", i * 20), area, 12, 500, SOFT)
    }
}

pub fn graph(dc: HDC, a: Area, d: &Desk) {
    if d.preferences.signal_view
        && let Some(curve) = d
            .preferences
            .cooling()
            .and_then(|r| r.curves.get(d.preferences.curve))
    {
        cooling::reference::plot(dc, a, curve);
        return;
    }
    let c = &d.cooler;
    let (points, point, original) = match (c.view, &c.data) {
        #[cfg(prisme_live)]
        _ if c.tuner.is_some() => {
            let t = c.tuner.as_ref().unwrap();
            (&t.draft.0[t.group], t.point, Some(&t.original.0[t.group]))
        }
        #[cfg(prisme_live)]
        _ if c.deck.visible() => return c.deck.art(dc, a, c),
        (FanView::Simulation(i) | FanView::TimeAverage(i, _), _) => {
            return cooling::simulation_plot(dc, a, d, i);
        }
        (FanView::Cards, Some(data)) => return cooling::previews(dc, a, c, data),
        (FanView::Local, _) => (&c.local.points, c.local.point, None),
        _ => (&c.points, c.point, c.selected().map(|c| &c.points)),
    };
    frame(dc, a, 7, PANEL, LINE);
    if points.is_empty() {
        mid(
            dc,
            &tr("Courbe sans graphique en pourcentage"),
            a,
            14,
            500,
            SOFT,
        );
        return;
    }
    let plot = plot(a);
    let visible = original.is_some() || c.view == FanView::Local;
    let positions = points.iter().map(|&p| graph_point(a, p));
    if visible {
        under_curve(dc, plot, positions.clone().map(Some), ACCENT);
    }
    fan_grid(dc, plot);
    if !visible {
        mid(dc, &tr("Aucune courbe disponible"), plot, 14, 500, SOFT);
        return;
    }
    for (path, color) in original
        .into_iter()
        .map(|v| (v, 0xa9b0ba))
        .chain(std::iter::once((points, ACCENT)))
    {
        for pair in path.windows(2) {
            let [p, q] = [pair[0], pair[1]].map(|p| graph_point(a, p));
            line(dc, p, q, 2, color)
        }
    }
    for (i, [x, y]) in positions.enumerate() {
        let (r, edge, fill) = if i == point {
            (10, INK, PANEL)
        } else {
            (8, SELECTED, ACCENT)
        };
        let outer = [x - r, y - r, 2 * r, 2 * r];
        rounded(dc, outer, r, edge);
        rounded(dc, inset(outer, 3), r - 3, fill);
    }
    let hovered = if matches!(d.drag, Some(Drag::Graph)) {
        Some(point)
    } else {
        client_cursor().and_then(|pt| fan_hit(a, points, pt))
    };
    if let Some(i) = hovered
        && let Some(&value) = points.get(i)
    {
        let old = original.and_then(|p| p.get(i)).map_or(value[1], |v| v[1]);
        fan_hint(dc, a, value, old);
    }
}

pub fn click(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    if (6600..=6659).contains(&id) {
        apps::click(d, id);
        return Ok(());
    }
    #[cfg(prisme_live)]
    if (6500..=6575).contains(&id) {
        return deck::click(hwnd, &mut d.cooler, id);
    }
    #[cfg(prisme_live)]
    if matches!(id,4190..=4199|4260..=4267)
        || d.cooler.tuner.is_some() && d.page == 4 && !d.preferences.signal_view
    {
        return tuning::click(&mut d.cooler, id);
    }
    if matches!(d.cooler.view, FanView::TimeAverage(..)) {
        return cooling::click(hwnd, d, id);
    }
    let cfg = &mut d.look.dashboard;
    let i = d.focus_card;
    match id {
        830 => {
            let names = PRESETS.map(|(name, items)| {
                let items = items.map(|m| crate::i18n::text(m.title())).join(", ");
                format!("{}    ·    {items}", tr(name))
            });
            if let Some(index) = native::menu(hwnd, id, &names, preset_index(cfg)) {
                choose_preset(cfg, index);
            }
        }
        540 => {
            if let Some(m) = native::choose(hwnd, id, &Metric::ALL, cfg.items[i], Metric::title) {
                archive::set_metric(cfg, i, m);
            }
        }
        546 => {
            if let Some(c) = actions::pick(hwnd, cfg.colors[i]) {
                cfg.colors[i] = c;
                if readable(c) != rgb(c) {
                    d.note = "Le tracé est éclairci pour rester lisible sur le fond sombre.".into();
                }
            }
        }
        547 => {
            if let Some(style) =
                native::choose(hwnd, id, &ChartStyle::ALL, cfg.styles[i], ChartStyle::name)
            {
                cfg.styles[i] = style;
            }
        }
        _ => return cooling::click(hwnd, d, id),
    }
    Ok(())
}

pub fn change(d: &mut Desk, id: u32, n: i32) -> Result<(), String> {
    let c = &mut d.cooler;
    #[cfg(prisme_live)]
    if (6530..=6535).contains(&id) {
        return c.deck.manual((id - 6530) as usize, n);
    }
    let average = matches!(c.view, FanView::TimeAverage(..));
    if !average && matches!(id, 4452 | 4453) {
        cooling::local::change(c, id, n);
    } else if !c.busy {
        if average || matches!(id, 4180..=4189 | 4700..=4899) {
            return cooling::change(c, id, n);
        }
        match id {
            4340..=4345 | 4400..=4405 | 4500..=4645 => return cooling::inline_change(c, id, n),
            543 => c.set_point(n as f32),
            _ => (),
        }
    }
    Ok(())
}

pub fn pointer(d: &mut Desk, s: &Sheet, pt: Pt, first: bool) {
    if let Some(a) = s.find(Surface::Chart) {
        let cards = top(a, compact(d, a));
        if !first || inside(cards, pt) {
            archive::pointer(d, adapt(pt, cards, CARDS), first);
            if first && d.drag.is_some() {
                d.apps.focus();
            }
        } else if !d.apps.full() && d.look.dashboard.window == 0 {
            // Un clic sur la courbe fige l’instant visé : la liste montre qui en répondait.
            let metric = d.look.dashboard.items[d.focus_card];
            let plot = plot_of(apps::split(below(d, a)).0, metric);
            if inside(plot, pt) {
                let i = nearest_sample(pt[0], plot[0], plot[2], SENSOR_HISTORY_CAPACITY);
                let missing = SENSOR_HISTORY_CAPACITY - d.history.len();
                if let Some(m) = i.checked_sub(missing).and_then(|i| d.history.get(i)) {
                    d.apps.hold(m);
                }
            }
        }
        return;
    }
    if d.preferences.signal_view {
        return;
    }
    let Some(a) = s.find(Surface::Fans) else {
        return;
    };
    let c = &mut d.cooler;
    #[cfg(prisme_live)]
    if let Some(t) = &mut c.tuner {
        return t.pointer(&mut d.drag, a, pt, first);
    }
    #[cfg(prisme_live)]
    if c.deck.visible() {
        return;
    }
    match c.view {
        FanView::Local => cooling::local::pointer(d, a, pt, first),
        FanView::Editor if !c.busy => {
            if first {
                if let Some(i) = fan_hit(a, &c.points, pt) {
                    c.point = i;
                    d.drag = Some(Drag::Graph)
                }
            } else if matches!(d.drag, Some(Drag::Graph)) {
                let [_, y, _, h] = plot(a);
                c.set_point(100. - 100. * (pt[1] - y) as f32 / h as f32)
            }
        }
        _ => (),
    }
}

#[cfg(test)]
mod tests;
