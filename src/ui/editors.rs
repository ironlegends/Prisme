//! Réglages de l’image et du mouvement.
use super::*;

pub(super) fn blend(s: &mut Sheet, id: u32, row: Area, mode: u8) {
    let label = fields::BLEND[mode as usize];
    s.combo(id, row, "Mode de fusion", format!("Fusion  ·  {label}"));
}

pub(super) fn colors(
    s: &mut Sheet,
    id: u32,
    row: Area,
    gap: i32,
    [a, b]: [Color; 2],
) -> &mut [Widget] {
    let start = s.controls.len();
    s.color(id, parts(row, 2, 0, gap), "Couleur A", a);
    s.color(id + 1, parts(row, 2, 1, gap), "Couleur B", b);
    &mut s.controls[start..]
}

use crate::motion::Mode as MotionMode;
pub(super) const MODES: [(MotionMode, &str); 3] = [
    (MotionMode::Off, "Aucune"),
    (MotionMode::Halo, "Halo"),
    (MotionMode::Traces, "Traces"),
];

pub fn motion(s: &mut Sheet, d: &Desk) {
    let ([x, y, w, h], right) = s.stage();
    let l = &d.look;
    let m = &l.motion;
    let active = l.scene.uses_screen();
    s.panel([x, y, w, h - 94]);
    s.title(
        [x + 18, y + 10, w - 38, 31],
        format!("Aperçu   ·   {}", l.scene.name()),
    );
    s.art([x + 14, y + 52, w - 28, h - 160], Surface::Live);
    s.hint(
        [x, y + h - 83, w, 30],
        if !active {
            "Choisis d’abord une source."
        } else if l.follows_motion() {
            "L’effet s’estompe quand l’image redevient fixe."
        } else {
            "L’image entière éclaire les appareils."
        },
    );
    s.meta(
        [x, y + h - 51, w, 28],
        "Prisme compare les couleurs de blocs voisins dans le temps.",
    );
    s.meta(
        [x, y + h - 26, w, 24],
        "Traitement local, sans enregistrement ni identification de personnes.",
    );
    let [x, y, w, h] = s.inspector(right, 17);
    let row = |n| [x, y + n, w, 36];
    s.title(row(0), "Source");
    s.tab(806, row(45), "Écran", active);
    s.title(row(87), "Réaction");
    for (i, ((mode, title), a)) in columns(row(128), 4, MODES).enumerate() {
        s.tab(800 + i as u32, a, title, m.mode == mode)
            .when(active, "Choisis d’abord une source.");
    }
    for (property, y) in fields::motion(l).into_iter().zip([175, 220, 265]) {
        property
            .slider(s, row(y))
            .explain_if(property.id == 6106, "Temps de baisse de la lumière.")
            .when(l.follows_motion(), "Choisis Halo ou Traces.");
    }
    s.color(804, parts(row(310), 2, 0, 6), "Centre", m.first);
    s.color(805, parts(row(310), 2, 1, 6), "Contour", m.second);
    s.hint(
        row(354),
        match m.mode {
            MotionMode::Off => "Affichage de la source",
            MotionMode::Halo => "Un halo suit le mouvement.",
            MotionMode::Traces => "Une traînée suit le mouvement.",
        },
    );
    s.quiet(808, row(h - 91), "Réinitialiser");
    s.btn(809, row(h - 39), "Retour à l’éclairage");
}
pub fn grade(s: &mut Sheet, d: &Desk) {
    let ([x, y, w, h], right) = s.stage();
    let l = &d.look;
    let g = l.grade;
    s.art([x, y, w, h - 137], Surface::Grade);
    s.tabs(
        [x, y + h - 125, w, 36],
        6,
        [
            (300, "Recadrer", d.original),
            (301, "Bandes auto", g.bars),
            (302, "Miroir", g.mirror),
            (303, "Renverser", g.flip),
        ],
    );
    let [u, t, r, b] = g.crop;
    s.meta(
        [x, y + h - 83, w, 27],
        if d.original {
            "Glisse sur la source pour recadrer. Clique sur Recadrer pour voir le résultat."
                .to_string()
        } else {
            format!("Cadre  ·  origine {u} %, {t} %    ·    largeur {r} %    ·    hauteur {b} %")
        },
    );
    s.buttons(
        [x, y + h - 46, w, 36],
        7,
        [
            (324, "Image entière"),
            (325, "Réinitialiser"),
            (422, "Calques"),
        ],
    );
    let [x, y, w, h] = s.inspector(right, 16);
    s.title([x, y, w, 27], "Correction de l’image");
    let step = ((h - 98) / 11).clamp(33, 48);
    let row = |i| [x, y + 32 + i * step, w, step - 2];
    for (i, property) in fields::grade(l).into_iter().enumerate() {
        property.slider(s, row(i as i32));
    }
    s.title(row(6), "Superposition de base");
    s.combo(
        316,
        row(7),
        "Motif",
        l.overlay.map_or("Aucun motif", |a| a.name()),
    );
    blend(s, 320, row(8), l.blend_mode);
    for (property, i) in fields::base(l).into_iter().zip([9, 10]) {
        property.slider(s, row(i));
    }
    colors(s, 328, [x, y + h - 37, w, 35], 7, [l.first, l.second]);
}
pub fn source(dc: HDC, a: Area, d: &Desk, v: &View) {
    if d.original && !v.paused && v.raw_preview.len() == crate::engine::PIXELS {
        image(dc, a, &v.raw_preview, 160, 100);
    } else {
        live(dc, a, v);
    }
    if d.original {
        fields::crop(dc, a, d.look.grade.crop, [100, 100], ACCENT);
    }
}

pub fn pointer(d: &mut Desk, s: &Sheet, p: Pt, first: bool) {
    let Some(a) = s.find(Surface::Grade) else {
        return;
    };
    if first {
        if !inside(a, p) {
            return;
        }
        if d.page == 13 && d.original {
            // Le rectangle dépend du cadre logique et peut être préparé en pause.
            d.drag = Some(Drag::Crop(p))
        }
        return;
    }
    match d.drag {
        Some(Drag::Crop(q)) if q != p => d.look.grade.crop = fields::percent(q, p, a),
        _ => return,
    }
    actions::apply(d)
}
