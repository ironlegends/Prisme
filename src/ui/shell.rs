//! Navigation commune, onglets d’éclairage et commandes de lecture.
use super::*;
use pages::PAGES;

const MENU: [(u8, &str, &str); 7] = [
    (1, "Découvrir", "\u{E707}"),
    (9, "Bibliothèque", "\u{E8F1}"),
    (0, PAGES[0].title, "\u{E706}"),
    (3, PAGES[3].title, "\u{E765}"),
    (4, PAGES[4].title, "\u{E9CA}"),
    (6, PAGES[6].title, "\u{E8D4}"),
    (5, PAGES[5].title, "\u{E9D9}"),
];

fn parent_page(page: u8) -> u8 {
    PAGES.get(page as usize).map_or(page, |p| p.parent)
}

fn navigation(s: &mut Sheet, d: &Desk) -> i32 {
    let [w, h] = s.dims;
    if d.studio.collapsed && w >= 1150 {
        s.work[0] -= 136;
        s.work[2] += 136;
    }
    let wide = w >= 1150 && !d.studio.collapsed;
    let rail = if wide { 200 } else { 64 };
    s.fill([0, 0, rail, h], RAIL);
    s.fill([rail - 1, 0, 1, h], LINE);
    s.fill([rail - 1, 0, 1, 145], 0xb584c0);
    s.bg = RAIL;
    if wide {
        s.art([13, 6, 34, 34], Surface::Mark);
        s.text([54, 0, 99, 46], "Prisme", 22, 600, INK);
    }
    let (title, glyph) = if w < 1150 {
        ("Navigation", "\u{E700}")
    } else if wide {
        ("Réduire le menu", "\u{E76B}")
    } else {
        ("Développer le menu", "\u{E76C}")
    };
    s.ico(922, [rail - 52, 5, 40, 36], title, glyph);
    let row = |i: usize| [11, 50 + i as i32 * 39, rail - 22, 32];
    let parent = parent_page(d.page);
    for (i, (page, name, glyph)) in MENU.into_iter().enumerate() {
        let id = PAGES[page as usize].keys[0];
        s.add(id, row(i), name, Kind::Nav(glyph, parent == page))
            .explain_if(!wide, name);
    }
    s.add(923, row(MENU.len()), "Outils", Kind::Nav("\u{E712}", false));
    s.add(
        176,
        [11, h - 54, rail - 22, 36],
        "Paramètres",
        Kind::Nav("\u{E713}", d.page == 16),
    )
    .explain_if(!wide, "Paramètres");
    s.bg = BG;
    rail
}

fn status(d: &Desk, v: &View, active: bool, pending: bool) -> (&'static str, u32) {
    if v.restoration.is_some() {
        ("Lampe à vérifier", DANGER)
    } else if v.pending {
        ("Connexion…", GOLD)
    } else if v.reconnecting {
        ("Reconnexion…", GOLD)
    } else if v.lamp_issue.is_some() && active {
        ("PC seul", GOLD)
    } else if v.paused {
        ("En pause", SOFT)
    } else if pending {
        ("À appliquer", GOLD)
    } else if d.lan.active() {
        ("LAN  ·  UDP", SKY)
    } else if active {
        ("Synchronisé", SKY)
    } else if cfg!(prisme_live) && d.page == 4 {
        ("aperçu RGB", SOFT)
    } else {
        ("Aperçu local", SOFT)
    }
}

fn header(s: &mut Sheet, d: &Desk, (state, c): (&str, u32)) {
    let [x, y, width, _] = s.work;
    let center = y / 2;
    let r = x + width;
    let button = |x| [x, center - 17, 34, 34];
    let title = PAGES.get(d.page as usize).unwrap_or(&PAGES[0]).title;
    s.ico(924, button(x - 8), "Retour", "\u{E72B}")
        .when(!d.history_pages.is_empty(), "Pas de page précédente.");
    s.text(
        [x + 33, center - 18, width - 448, 36],
        title,
        if matches!(d.page, 0 | 2) { 16 } else { 21 },
        600,
        INK,
    );
    s.ico(401, button(r - 391), "Annuler  ·  Ctrl+Z", "\u{E7A7}")
        .when(
            !d.studio.undo.back.is_empty(),
            "Aucune modification à annuler",
        );
    s.ico(402, button(r - 356), "Rétablir  ·  Ctrl+Y", "\u{E7A6}")
        .when(
            !d.studio.undo.next.is_empty(),
            "Aucune modification à rétablir",
        );
    let (save, help) = if d.page == 2 {
        ("Mes plans", "Enregistrer le plan  ·  Ctrl+S")
    } else {
        ("Enregistrer", "Enregistrer le profil  ·  Ctrl+S")
    };
    let save = if cfg!(prisme_live) && d.page == 4 {
        format!("{} RGB", crate::i18n::tr(save))
    } else {
        save.to_owned()
    };
    s.link(403, [r - 317, center - 17, 126, 34], save, "\u{E74E}")
        .explain(help);
    s.dot([r - 169, center - 4, 8, 8], c);
    s.text([r - 151, center - 16, 115, 32], state, 14, 550, c);
    s.ico(
        18,
        button(r - 34),
        "Détails du moteur et des appareils",
        "\u{E946}",
    );
}

pub fn compose(s: &mut Sheet, d: &Desk, v: &View) {
    let rail = navigation(s, d);
    let active = v.mode != Mode::default();
    let selected = d.mode != Mode::default() && v.restoration.is_none();
    let pending = active && selected && d.mode != v.mode;
    let resume = selected && v.paused && v.held == d.mode;
    header(s, d, status(d, v, active, pending));
    let [w, h] = s.dims;
    let [x, _, width, _] = s.work;
    let r = x + width;
    s.fill([rail, h - 80, w - rail, 1], LINE);
    s.status = [x, h - 106, width, 25];
    let bottom = h - 40;
    let current = d.look.scene;
    let live = current.uses_screen();
    let source_text = if live {
        format!("Source · Écran {}", d.screen_number(v))
    } else {
        "Source écran".into()
    };
    let [sync_w, source_w, player_w] = if width < 1010 {
        [114, 171, 166]
    } else {
        [130, 193, 207]
    };
    let bright_w = ((width - 750) / 2).clamp(126, 191);
    let action_x = r - sync_w;
    let bright_x = action_x - 10 - bright_w;
    let source_x = bright_x - source_w - 10;
    let stop_x = source_x - 44;
    let mid_x = (x + width / 2).min(stop_x - player_w / 2 - 8);
    let left = mid_x - player_w / 2;
    let tw = (left - x - 6).min(260);
    let i = current.index();
    let sub = if v.paused {
        "En pause".into()
    } else if v.fps_ready {
        format!("{:.1} i/s", v.actual_fps).replace('.', ",")
    } else {
        "Prisme".into()
    };
    s.add(
        925,
        [x, bottom - 29, tw, 58],
        current.name(),
        Kind::Player(i, sub),
    )
    .explain("Choisir un effet");
    let cell = |i| parts([left, bottom - 19, player_w, 38], 5, i, 1);
    s.ico(926, cell(0), "Liste de lecture", "\u{E93C}");
    s.ico(30, cell(1), "Effet précédent", "\u{E892}");
    let name = if resume {
        "Aperçu"
    } else if v.paused {
        "Reprendre"
    } else {
        "Pause"
    };
    s.ico(
        16,
        cell(2),
        name,
        if v.paused { "\u{E768}" } else { "\u{E769}" },
    );
    s.ico(31, cell(3), "Effet suivant", "\u{E893}");
    s.ico(
        927,
        cell(4),
        state_label(
            d.shuffle,
            "Désactiver la lecture aléatoire",
            "Lecture aléatoire",
        ),
        "\u{E8B1}",
    );
    let auxiliary = d.auxiliary_active();
    let stop = (active && !pending) || (auxiliary && d.mode == Mode::default());
    let main = if stop {
        "Arrêter"
    } else if pending {
        "Appliquer"
    } else if resume {
        "Reprendre"
    } else {
        "Synchroniser"
    };
    let primary = if stop { 15 } else { 17 };
    if primary == 17 {
        let (name, icon) = if v.restoration.is_some() && !auxiliary && !active {
            ("Acquitter", "\u{E7BA}")
        } else if active || v.pending || auxiliary {
            ("Arrêter", "\u{E71A}")
        } else {
            ("Actualiser", "\u{E72C}")
        };
        s.ico(15, [stop_x, bottom - 18, 36, 36], name, icon);
    } else {
        s.ico(404, [stop_x, bottom - 18, 36, 36], "Appareils", "\u{E765}");
    }
    s.combo(
        406,
        [source_x, bottom - 18, source_w, 36],
        "Choisir l’écran source",
        source_text,
    )
    .explain("Source principale. Les zones fixes conservent leur écran.");
    s.range(
        400,
        [bright_x, bottom - 18, bright_w, 36],
        "Intensité",
        pct(d.look.level),
    );
    s.primary(primary, [action_x, bottom - 18, sync_w, 36], main)
        .when(
            primary != 17 || (selected && !v.pending && !d.openrgb.holds(v)),
            "Sélectionne une sortie disponible et vérifie les alertes.",
        );
}

pub fn tabs(s: &mut Sheet, [x, y, w, h]: Area) -> Area {
    s.marks.push(Mark::Block([x, y, w, 34], BOX, 7));
    s.bg = BOX;
    s.tabs(
        [x, y, w, 34],
        0,
        [
            (920, "Effet", s.page == 0),
            (22, "Disposition", s.page == 2),
        ],
    );
    s.bg = BG;
    [x, y + 44, w, h - 44]
}

// Une destination fixe ne modifie pas le profil et n’entre pas dans l’historique d’édition.
pub fn destination(id: u32) -> Option<u8> {
    PAGES
        .iter()
        .position(|page| page.keys.contains(&id))
        .map(|i| i as u8)
}

pub fn navigate(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    let page = match id {
        922 if current_sheet().dims[0] >= 1150 => {
            d.studio.collapsed = !d.studio.collapsed;
            return Ok(());
        }
        922 => {
            let choices: Vec<_> = MENU
                .iter()
                .map(|item| item.1)
                .chain(["Outils", "Paramètres"])
                .collect();
            let Some(i) = native::menu(
                hwnd,
                id,
                &choices,
                MENU.iter().position(|m| m.0 == parent_page(d.page)),
            ) else {
                return Ok(());
            };
            if i == MENU.len() {
                return navigate(hwnd, d, 923);
            }
            MENU.get(i).map_or(16, |m| m.0)
        }
        923 => {
            let tools = [14, 13, 17, 15, 18].map(|i| (i, PAGES[i as usize].title));
            let Some(page) = native::choose_pair(hwnd, id, &tools, d.page) else {
                return Ok(());
            };
            page
        }
        924 => {
            actions::back(d);
            return Ok(());
        }
        _ => return Err("Commande indisponible.".into()),
    };
    actions::navigate(d, page);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_navigation_key_has_one_owner() {
        let mut seen = std::collections::HashSet::new();
        for page in PAGES {
            assert!(page.keys.iter().all(|key| seen.insert(key)));
        }
        for (i, ..) in MENU {
            let page = &PAGES[i as usize];
            assert_eq!(Some(i), destination(page.keys[0]));
            assert_eq!(page.parent, i);
        }
    }

    #[test]
    fn editing_and_save_actions_are_not_fixed_navigation_shortcuts() {
        for id in [
            11, 19, 27, 28, 104, 170, 243, 285, 316, 320, 401, 402, 403, 479, 922, 923, 924,
        ] {
            assert_eq!(destination(id), None, "{id}");
        }
        for id in (20..30).filter(|id| !matches!(id, 27 | 28)) {
            assert_eq!(destination(id), Some((id - 20) as u8));
        }
        for (a, b) in [(29, 929), (171, 421), (174, 422), (175, 423)] {
            assert!(destination(a).is_some());
            assert_eq!(destination(a), destination(b));
        }
    }

    #[test]
    fn back_follows_the_actual_device_path_without_reopening_the_last_page() {
        let mut d = Desk::new();
        let v = View::default();
        let active = |d: &Desk| {
            pages::compose(d, &v, [MIN_W, MIN_H])
                .control(924)
                .unwrap()
                .enabled
        };
        assert!(!active(&d));
        for id in [23, 840, 423] {
            fields::click(null_mut(), &mut d, &v, id).unwrap();
        }
        assert_eq!(d.page, 15);
        for page in [2, 3, 0] {
            assert!(active(&d));
            fields::click(null_mut(), &mut d, &v, 924).unwrap();
            assert_eq!(d.page, page);
        }
        assert!(!active(&d));
    }
}
