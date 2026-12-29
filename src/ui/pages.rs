//! Choix et dessin de la page affichée.
//! Les mêmes régions servent au dessin et aux interactions dans la fenêtre.
use super::*;
type Draw = fn(&mut Sheet, &Desk, &View);

pub(super) struct Page {
    pub title: &'static str,
    pub parent: u8,
    pub keys: &'static [u32],
    draw: Draw,
}

const fn page(title: &'static str, parent: u8, keys: &'static [u32], draw: Draw) -> Page {
    Page {
        title,
        parent,
        keys,
        draw,
    }
}

const RETIRED_PAGE: Page = page("", 0, &[], |_, _, _| {});

// L’index reste le numéro historique de page. Chaque alias ouvre le même panneau.
pub(super) const PAGES: [Page; 20] = [
    page("Éclairage", 0, &[20, 326, 809, 919, 920], lighting),
    page("Découvrir les effets", 1, &[21, 425], |s, d, _| {
        gallery(s, d)
    }),
    page("Éclairage", 0, &[22, 424], devices::placement),
    page("Appareils", 3, &[23, 404], devices::outputs),
    page("Cooling", 4, &[24], |s, d, _| instruments::fans(s, d)),
    page("Suivi matériel", 5, &[25], |s, d, _| {
        instruments::dashboard(s, d)
    }),
    page("Macros", 6, &[26], |s, d, _| library::macros(s, d)),
    RETIRED_PAGE,
    RETIRED_PAGE,
    page(
        "Bibliothèque de profils",
        9,
        &[29, 327, 926, 929],
        |s, d, _| library::profiles(s, d),
    ),
    RETIRED_PAGE,
    RETIRED_PAGE,
    RETIRED_PAGE,
    page("Rendu", 0, &[171, 421], |s, d, _| editors::grade(s, d)),
    page("Calques", 0, &[174, 422], |s, d, _| layers::page(s, d)),
    page("Peinture LED", 0, &[175, 423], devices::paint),
    page("Paramètres", 16, &[176], settings::compose),
    page("Mouvement", 0, &[426], |s, d, _| editors::motion(s, d)),
    page("Audio", 0, &[177], sound::page),
    RETIRED_PAGE,
];

pub fn compose(d: &Desk, v: &View, size: Pt) -> Sheet {
    let mut s = Sheet::new(size, d.page);
    shell::compose(&mut s, d, v);
    let spec = PAGES.get(d.page as usize).unwrap_or(&PAGES[16]);
    (spec.draw)(&mut s, d, v);
    s
}
fn scene_tile([x, y, w, h]: Area, cols: i32, index: usize, gap: i32) -> Area {
    let i = index as i32;
    let top = y + (i / cols) * (h + gap);
    parts([x, top, w, h], cols, i % cols, gap)
}

fn lighting(s: &mut Sheet, d: &Desk, v: &View) {
    let (left, right) = s.workspace();
    lighting_preview(s, d, v, left);
    let l = &d.look;
    let panel = shell::tabs(s, right);
    let [x, y, w, h] = panel;
    let row = |off| [x, y + off, w, 36];
    s.hint([x, y, w - 40, 24], "Effet actuel");
    s.ico(
        929,
        [x + w - 34, y - 3, 34, 28],
        "Profils enregistrés",
        "\u{E8B7}",
    );
    s.combo(
        405,
        row(28),
        "Choisir un effet",
        if l.scene.retired() {
            "Choisir un effet"
        } else {
            l.scene.name()
        },
    );
    scene_controls(s, d, v, panel);
    s.bg = BG;
    if l.scene.uses_screen() {
        s.link(421, parts(row(h - 88), 2, 0, 6), "Rendu", "\u{E9E9}");
        s.tab(
            426,
            parts(row(h - 88), 2, 1, 6),
            "Mouvement",
            l.follows_motion(),
        )
        .explain("Réagir aux déplacements de l’image avec un halo ou une traînée.");
    } else {
        s.link(421, row(h - 88), "Régler le rendu", "\u{E9E9}");
    }
    s.link(422, parts(row(h - 41), 2, 0, 5), "Calques", "\u{E81E}");
    s.quiet(58, parts(row(h - 41), 2, 1, 5), "Réinitialiser")
        .explain("Rétablir les réglages d’origine");
}

fn lighting_preview(s: &mut Sheet, d: &Desk, v: &View, [x, y, w, h]: Area) {
    let l = &d.look;
    let idx = l.scene.index();
    let (strip, shortcut, glyph) = if d.studio.output_preview {
        ((h / 5).clamp(120, 164), "Autres effets", "\u{E8A9}")
    } else {
        ((h / 6).clamp(82, 144), "Mes appareils", "\u{E765}")
    };
    let view_h = (h - strip - 74).min(w * 5 / 8);
    let tiles = y + view_h + 70;
    s.art([x, y, w, view_h], Surface::Live);
    let base = y + view_h + 6;
    s.text([x, base, w - 202, 31], l.scene.name(), 22, 600, INK);
    if !l.scene.retired() {
        s.add(
            420,
            [x + w - 194, base, 34, 34],
            "Favori",
            Kind::Star(d.studio.favorites.contains(idx)),
        )
        .explain("Ajouter ou retirer cet effet des favoris");
    }
    s.link(928, [x + w - 157, base, 157, 34], shortcut, glyph)
        .explain("Alterner entre les effets et les aperçus du clavier et de la lampe");
    let detail = match l.scene {
        Scene::Screen => "Les couleurs de l’écran choisi pilotent tes lumières.",
        Scene::Audio => "Les lumières suivent le son du PC.",
        Scene::Heat => "L’éclairage suit la température de la carte graphique.",
        _ => "Effet local",
    };
    if !l.scene.retired() {
        s.hint([x, base + 31, w - 132, 26], detail);
    }
    s.quiet(425, [x + w - 125, base + 35, 125, 25], "Tous les effets");
    if d.studio.output_preview {
        devices::shortcuts(s, [x, tiles, w, strip], d, v);
    } else {
        let available = y + h - tiles;
        let shown = available.clamp(76, 144);
        let columns = (w / 138).clamp(4, 7);
        let nrows = ((available + 8) / (shown + 8)).clamp(1, 3);
        let items = [
            0, 1, 2, 75, 8, 6, 9, 11, 10, 20, 90, 63, 4, 48, 217, 176, 160, 102, 113, 21, 49, 50,
        ];
        let choices = items.into_iter().filter(|&i| i != idx);
        for (n, i) in choices.take((columns * nrows) as usize).enumerate() {
            let a = scene_tile([x, tiles, w, shown], columns, n, 8);
            let name = SCENES[i].name();
            s.add(1000 + i as u32, a, name, Kind::Quick(i))
                .explain(format!("Appliquer l’effet {}", name));
        }
    }
}

fn scene_source(l: &Look, v: &View) -> String {
    if l.scene.uses_screen() {
        if v.screen[0] > 0 {
            format!("{} × {}   ·   {}", v.screen[0], v.screen[1], v.capture)
        } else {
            "En attente de l’image".into()
        }
    } else if l.scene == Scene::Audio {
        "Sortie audio Windows".into()
    } else if l.scene == Scene::Heat {
        "Capteur de température NVIDIA".into()
    } else {
        "Générateur local".into()
    }
}

fn scene_controls(s: &mut Sheet, d: &Desk, v: &View, [x, y, w, h]: Area) {
    let l = &d.look;
    if l.scene.retired() {
        return;
    }
    let p = d.capture(v);
    let inline = pigments::inline(l.scene);
    let meta = !inline || h >= 552;
    if meta {
        s.meta([x + 2, y + 68, w - 4, 22], scene_source(l, v));
    }
    let fps = p.map_or(v.rate.max(1), |p| p.fps.min(60)) as i32;
    if inline {
        let top = if meta { 96 } else { 70 };
        pigments::panel(s, d, [x, y + top, w, h - 94 - top], fps);
        return;
    }
    let pitch = ((h - 200) / 5).clamp(48, 78);
    let slot = |n: i32| [x, y + 98 + n * pitch, w, pitch - 7];
    let monitor = l.scene.uses_screen();
    let first = i32::from(monitor);
    for i in first..5 {
        s.marks.push(Mark::Block(slot(i), BOX, 6));
    }
    s.bg = BOX;
    let line = |n| {
        let [x, y, w, h] = slot(n);
        [x + 8, y + (h - 36) / 2, w - 16, 36]
    };
    if monitor {
        let num = d.screen_number(v);
        let name = if num == 1 {
            "Écran 1 · Principal".to_owned()
        } else {
            format!("Écran {num}")
        };
        let top = slot(0);
        s.hint([x, top[1], 65, top[3]], "Source");
        let mut a = line(0);
        a[0] = x + 65;
        a[2] = w - 65;
        if l.scene == Scene::Screen {
            a[2] -= 40;
            s.ico(
                5220,
                [x + w - 34, a[1], 34, 36],
                "Écran par zone",
                "\u{E9E9}",
            );
        }
        s.bg = BG;
        s.combo(921, a, "Choisir l’écran source", name);
        s.bg = BOX;
    }
    fields::rate(s, slot(first), fps);
    if l.scene.uses_screen() {
        s.fader(
            412,
            slot(first + 1),
            "Lissage LED",
            pct(p.map_or(0, |p| p.smoothing)),
        );
        s.fader(
            413,
            slot(first + 2),
            "Flou des LED",
            Value::new(p.map_or(0, |p| p.blur) as i32, 0, 20, " px"),
        );
        s.toggle(57, line(4), "Retirer les bandes noires", l.grade.bars);
    } else {
        let (cold, hot) = (i32::from(l.cold), i32::from(l.hot));
        s.fader(416, slot(1), "Froid", Value::new(cold, 0, hot - 1, " °C"));
        s.fader(417, slot(2), "Chaud", Value::new(hot, cold + 1, 120, " °C"));
        fields::lighting(l)[2].fader(s, slot(3));
        editors::colors(s, 56, line(4), 10, l.colors());
    }
}

pub fn rope_name(mode: LampMode) -> &'static str {
    match mode {
        LampMode::Off => "Désactivée",
        LampMode::Solid => "Couleur unique",
        LampMode::Zones => "Zones",
    }
}
fn gallery_grid(s: &Sheet) -> Pt {
    let [_, _, w, h] = s.work;
    [((w + GAP) / 217).clamp(4, 6), ((h - 64) / 135).clamp(3, 5)]
}
pub fn page_size(s: &Sheet) -> usize {
    let [cols, rows] = gallery_grid(s);
    (cols * rows) as usize
}
fn gallery(s: &mut Sheet, d: &Desk) {
    let [x, y, w, h] = s.work;
    let search = (w / 3).clamp(238, 344);
    s.field(207, [x, y, search, 40], "Rechercher une scène");
    let filters = ["Toutes", "Favoris", "Sources", "Animées", "Fixes"];
    let tabs = [x + search + 12, y + 2, w - search - 12, 36];
    for (i, name) in filters.into_iter().enumerate() {
        let tab = parts(tabs, filters.len() as i32, i as i32, 5);
        s.tab(430 + i as u32, tab, name, d.studio.filter == i);
    }
    let items = d.studio.matches();
    let [cols, rows] = gallery_grid(s);
    let count = (cols * rows) as usize;
    let pages = items.len().div_ceil(count).max(1);
    let page = d.gallery.min(pages - 1);
    let row_h = ((h - 104 + GAP) / rows).min(207);
    if items.is_empty() {
        s.title(
            [x, y + 92, w, 33],
            state_label(
                d.studio.filter == 1 && d.studio.query.is_empty(),
                "Aucune scène favorite",
                "Aucune scène trouvée",
            ),
        );
        s.hint(
            [x, y + 131, w, 32],
            "Modifie le filtre ou ouvre toutes les scènes. L’étoile permet de conserver une scène.",
        );
        s.btn(435, [x, y + 182, 180, 37], "Toutes les scènes");
    }
    for (n, &i) in items.iter().skip(page * count).take(count).enumerate() {
        let a = scene_tile([x, y + 55, w, row_h - GAP], cols, n, GAP);
        let scene = SCENES[i];
        s.add(
            1000 + i as u32,
            a,
            scene.name(),
            Kind::Tile(i, scene == d.look.scene, d.studio.favorites.contains(i)),
        )
        .explain(state_label(
            scene.needs_consent(),
            "Une confirmation sera demandée avant l’accès. F pour les favoris.",
            "Cliquer pour appliquer. Étoile ou F pour les favoris.",
        ));
    }
    s.combo(
        436,
        [x, y + h - 41, 219, 36],
        "Collection",
        workbench::SERIES[d.studio.series],
    );
    s.meta(
        [x + 235, y + h - 41, w - 540, 36],
        format!(
            "{} scène{}    ·    Page {} sur {}",
            items.len(),
            if items.len() == 1 { "" } else { "s" },
            page + 1,
            pages
        ),
    );
    s.btn(172, [x + w - 296, y + h - 41, 140, 36], "Précédente")
        .when(page > 0, "Première page");
    s.btn(173, [x + w - 146, y + h - 41, 146, 36], "Suivante")
        .when(page + 1 < pages, "Dernière page");
}

pub fn outline(dc: HDC, points: [Pt; 4], width: i32, c: u32) {
    for i in 0..4 {
        line(dc, points[i], points[(i + 1) % 4], width, c)
    }
}
pub fn corners([x, y, w, h]: Area) -> [Pt; 4] {
    [
        [x, y],
        [x + w - 1, y],
        [x + w - 1, y + h - 1],
        [x, y + h - 1],
    ]
}
pub fn draw(dc: HDC, d: &Desk, v: &View, s: &Sheet) {
    let [w, h] = s.dims;
    block(dc, [0, 0, w + 1, h + 1], BG);
    for m in &s.marks {
        match m {
            Mark::Block(a, c, 0) => block(dc, *a, *c),
            Mark::Block(a, c, r) => rounded(dc, *a, *r, *c),
            Mark::Text(a, t, size, _, c, true) => end(dc, t, *a, *size, *c),
            Mark::Text(a, t, size, weight, c, false) => label(dc, t, *a, *size, *weight, *c),
            Mark::Art(a, surface) => surface.draw(dc, *a, d, v),
        }
    }
    draw_status(dc, d, v, s);
}

impl Surface {
    fn draw(self, dc: HDC, a: Area, d: &Desk, v: &View) {
        match self {
            Self::Mark => logo(dc, a),
            Self::Live => live_round(dc, a, v),
            Self::Placement => devices::board(dc, a, d, v),
            Self::Pack => library::packs::draw(dc, a, d),
            Self::Paint => devices::points(dc, a, d, v),
            Self::Layers => layers::mask(dc, a, d, v),
            Self::Transfer => layers::curve(dc, a, d),
            Self::Grade => editors::source(dc, a, d, v),
            Self::Chart => instruments::chart(dc, a, d),
            Self::Fans => instruments::graph(dc, a, d),
            Self::Sound => sound::draw(dc, a, d, v),
        }
    }
}

fn draw_status(dc: HDC, d: &Desk, v: &View, s: &Sheet) {
    let hover = if let Some(id) = native::keyboard_hint() {
        s.control(id)
    } else if !TRACK.get().is_null() {
        s.control(unsafe { GetDlgCtrlID(TRACK.get()) } as u32)
    } else {
        None
    };
    use crate::i18n::tr;
    use std::borrow::Cow;
    let context = hover.and_then(|b| {
        let number = matches!(b.role, Kind::Number(_));
        if !number && b.range().is_some() {
            Some(tr(
                "Glisse ou utilise les flèches. Clique sur la valeur pour la saisir.",
            ))
        } else {
            (number || !b.help.is_empty()).then_some(Cow::Borrowed(b.help.as_str()))
        }
    });
    let (msg, c) = if let Some(a) = v.restoration.as_ref().or(v.alert.as_ref()) {
        (tr(a), DANGER)
    } else if let Some(t) = hover.filter(|b| matches!(b.role, Kind::Nav(..)) && s.dims[0] < 1150) {
        (Cow::Borrowed(t.title.as_str()), INK)
    } else if !d.note.is_empty() {
        (tr(&d.note), INK)
    } else if let Some(t) = context {
        (t, SOFT)
    } else if (v.lamp_issue.is_some() || v.reconnecting) && v.mode.without_lamp() != Mode::default()
    {
        let why = v.lamp_issue.as_deref().map_or("Reconnexion…", |s| s);
        (
            Cow::Owned(format!(
                "{}  ·  {}",
                tr("La synchronisation du PC continue sans la Govee."),
                tr(why)
            )),
            GOLD,
        )
    } else if let Some(reason) = &v.lamp_issue {
        (tr(reason), GOLD)
    } else if d.mode != v.mode && v.mode != Mode::default() {
        let message = state_label(
            d.mode == Mode::default(),
            "Aucune sortie sélectionnée. Clique sur Arrêter pour libérer les appareils actifs.",
            "Sélection modifiée. Clique sur Appliquer pour changer les sorties actives.",
        );
        (tr(message), GOLD)
    } else if cfg!(prisme_live) && d.page == 4 && v.info == "Aperçu local. Aucune commande envoyée."
    {
        (
            Cow::Owned(format!("{}   ·   {}", tr("Éclairage"), tr("Aperçu local"))),
            SOFT,
        )
    } else {
        (tr(&v.info), SOFT)
    };
    label(dc, &msg, s.status, 13, 400, c);
}
fn logo(dc: HDC, [x, y, _, _]: Area) {
    let p = |a: i32, b: i32| [x + a, y + b];
    for (i, c) in [(0, 0x92e1ff), (1, 0xf4f8ff), (2, 0xef8ecb)] {
        let off = i * 6;
        line(dc, p(1 + off, 28), p(13 + off, 5), 3, c);
        line(dc, p(13 + off, 5), p(19 + off, 18), 3, c);
        line(dc, p(19 + off, 18), p(15 + off, 26), 3, c);
    }
}
fn live_round(dc: HDC, a: Area, v: &View) {
    let Some(_clip) = round_clip(dc, a, 16) else {
        return;
    };
    live(dc, a, v);
}
