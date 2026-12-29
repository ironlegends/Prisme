//! Profils et règles locales. Aucune option d’activation physique n’est persistée.
use super::*;
fn summary(l: &Look) -> String {
    let n = l.layers.len();
    let name = l.scene.name();
    if n == 0 {
        format!("{name}   ·   {} %", l.level)
    } else {
        format!(
            "{name}   ·   {} %   ·   {n} calque{}",
            l.level,
            if n > 1 { "s" } else { "" }
        )
    }
}
fn profile_card(l: &Look, chosen: bool) -> Kind {
    let thumb = (0..40 * 20)
        .map(|i| {
            let x = (i % 40) as f32 / 39.;
            let y = (i / 40) as f32 / 19.;
            l.shade(x, y, 1.7)
        })
        .collect();
    Kind::Profile(summary(l), thumb, chosen)
}
pub(super) fn example(l: &Look, id: u32) -> (&'static str, Look) {
    let mut look = l.clone();
    look.grade = Default::default();
    look.motion = Default::default();
    look.layers.clear();
    look.overlay = None;
    look.vertical = false;
    let name = match id {
        879 => {
            look.scene = Scene::Screen;
            look.grade.bars = true;
            look.level = 70;
            look.smoothing = Some(65);
            "Cinéma"
        }
        880 => {
            look.scene = Scene::Solid;
            look.first = [255, 174, 97];
            look.level = 28;
            "Lecture"
        }
        _ => {
            look.scene = Scene::Aurora;
            look.first = [28, 219, 139];
            look.second = [153, 90, 255];
            look.level = 58;
            look.speed = 23;
            "Soirée"
        }
    };
    (name, look)
}
pub fn profiles(s: &mut Sheet, d: &Desk) {
    if let Some(browser) = &d.studio.packs {
        packs::panel(s, d, browser);
        return;
    }
    let [x, y, w, h] = s.work;
    let sep = (w * 40 / 100).min(506);
    let [l, t, r, b] = s.inspector([x, y, sep, h], 18);
    let renaming = d.studio.renaming;
    let row = |dy, height| [l, t + dy, r, height];
    let editable = !d.look.scene.retired();
    if editable || renaming.is_some() {
        let title = state_label(
            renaming.is_some(),
            "Renommer le profil",
            "Enregistrer la scène",
        );
        s.title([l, t, r, 28], title);
        let hint = renaming.and_then(|i| d.lib.profile(i)).map_or_else(
            || summary(&d.look),
            |p| format!("Nom actuel  ·  {}", p.name),
        );
        s.meta(row(35, 25), hint);
        s.field(206, row(68, 40), "Nom du profil");
        let save = row(118, 36);
        if renaming.is_some() {
            s.btn(592, parts(save, 2, 0, 8), "Renommer");
            s.quiet(593, parts(save, 2, 1, 8), "Annuler");
        } else {
            s.btn(591, save, "Nouveau profil").when(
                !d.lib_error,
                "Profils ou macros illisibles. Fichiers conservés.",
            );
        }
    }
    if editable {
        s.toggle(
            168,
            row(163, 34),
            "Au démarrage de Prisme",
            d.lib.startup.as_deref() == Some(&d.look),
        )
        .explain("Démarrer avec cet aperçu, sans activer les sorties.")
        .when(
            !d.look.scene.needs_consent(),
            "Les sources privées restent manuelles.",
        );
    }
    s.fill(row(210, 1), LINE);
    let count = d.ready().count();
    s.title(row(220, 28), format!("Lecture automatique   ·   {count}"));
    s.slider(
        161,
        row(254, 34),
        "Intervalle",
        Value::new(d.interval as i32, 5, 3600, " s"),
    );
    s.toggle(164, row(293, 33), "Ordre aléatoire", d.shuffle);
    s.toggle(163, row(332, 33), "Lire les profils", d.playlist)
        .when(
            count > 0 || d.playlist,
            "Inclus au moins un profil sans audio dans la lecture.",
        );
    if b >= 512 {
        s.meta(
            row(379, 25),
            "La lecture suit les profils cochés dans la liste.",
        );
        s.meta(row(402, 25), "Charge un profil pour reprendre la main.");
    }
    if editable {
        s.buttons(row(b - 84, 35), 9, [(166, "Importer…"), (167, "Exporter")]);
    } else {
        s.btn(166, row(b - 84, 35), "Importer…");
    }
    let footer = row(b - 40, 35);
    s.quiet(165, parts(footer, 2, 0, 9), "Ouvrir le dossier");
    s.btn(6000, parts(footer, 2, 1, 9), "Packs d’effets").when(
        renaming.is_none(),
        "Enregistre ou annule la modification en cours.",
    );
    s.bg = BG;
    let (l, r) = (x + sep + GAP, w - sep - GAP);
    let total = d.lib.profiles().count();
    if total > 0 {
        let title = crate::i18n::tr("Mes profils");
        let page = format!("Page {} sur {}", d.collection + 1, d.lib.slots.len() / 3);
        let caption = format!("{title}  ·  {total}   /   {}", crate::i18n::tr(&page));
        s.combo(590, [l, y, r - 105, 36], "Rechercher un profil", caption);
        s.ico(150, [l + r - 93, y, 39, 36], "Page précédente", "\u{E76B}")
            .when(d.collection > 0, "Première page");
        s.ico(
            151,
            [l + r - 44, y, 39, 36],
            "Page suivante ou nouvelle page",
            "\u{E76C}",
        )
        .when(d.lib.can_advance(d.collection), "Cette page est vide.");
    } else {
        s.title(
            [l, y, r, 36],
            state_label(d.lib_error, "Collection illisible", "Mes profils"),
        );
    }
    let start = d.collection * 3;
    if d.lib.slots[start..start + 3].iter().all(Option::is_none) {
        if editable {
            s.hint(
                [l, y + 51, r, 28],
                state_label(
                    d.lib_error,
                    "Le fichier est conservé. Vérifie le dossier des profils.",
                    "Saisis un nom à gauche pour enregistrer tes réglages.",
                ),
            );
            s.btn(153, [l, y + 88, r, 40], "Enregistrer dans cette page")
                .when(
                    !d.lib_error,
                    "Profils ou macros illisibles. Fichiers conservés.",
                );
        }
        s.title([l, y + 161, r, 33], "Points de départ");
        s.meta(
            [l, y + 194, r, 27],
            "Applique un exemple à la scène puis adapte-le à ta pièce.",
        );
        let dy = ((h - 234) / 3).min(119);
        for i in 0..3 {
            let (name, p) = example(&d.look, 879 + i);
            s.add(
                879 + i,
                [l, y + 230 + dy * i as i32, r, dy - 9],
                name,
                profile_card(&p, false),
            )
            .explain("Appliquer ces réglages aux sorties déjà actives. Ctrl + Z pour annuler.");
        }
        return;
    }
    let slot_h = ((h - 48) / 3).min(230);
    let slots =
        (start..start + 3).filter(|&i| !d.lib.profile(i).is_some_and(|p| p.look.scene.retired()));
    for (row, slot) in slots.enumerate() {
        let i = slot - start;
        let load = 152 + i as u32 * 3;
        let sy = y + 48 + slot_h * row as i32;
        let Some(p) = d.lib.profile(slot) else {
            s.fill([l, sy, r, 1], LINE);
            s.meta(
                [l + 10, sy + 13, r - 164, 37],
                format!("Emplacement {} libre", slot + 1),
            );
            if editable {
                s.btn(load + 1, [l + r - 160, sy + 13, 160, 36], "Enregistrer ici")
                    .explain(
                        "Enregistrer la scène actuelle en conservant le numéro de cet emplacement.",
                    );
            }
            continue;
        };
        s.add(
            load,
            [l, sy, r, slot_h - 64],
            p.name.clone(),
            profile_card(&p.look, d.look == p.look),
        )
        .explain(format!("Charger le profil {} · {}", slot + 1, p.name));
        let row = [l, sy + slot_h - 59, r, 36];
        s.toggle(
            876 + i as u32,
            [l, row[1], 119, 36],
            "Lecture",
            d.lib.in_playlist(slot),
        )
        .explain("Inclure ce profil dans la lecture automatique.")
        .when(
            !p.look.scene.needs_consent(),
            "Les sources privées restent manuelles.",
        );
        let row = [l + 128, row[1], r - 128, 36];
        if editable {
            s.btn(load + 1, parts(row, 3, 0, 4), "Remplacer");
        }
        s.quiet(870 + i as u32, parts(row, 3, 1, 4), "Renommer");
        let tab = parts(row, 3, 2, 4);
        let icons = [
            (873 + i as u32, "Exporter ce profil", "\u{E74E}"),
            (load + 2, "Retirer ce profil", "\u{E74D}"),
        ];
        for ((id, title, glyph), area) in columns(tab, 2, icons) {
            s.ico(id, area, title, glyph);
        }
    }
}
mod macros;
pub(in crate::ui) mod packs;
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(super) use macros::layer_presets;
pub use macros::{change, macros};

pub fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    match id {
        6000..=6099 => return packs::click(hwnd, d, v, id),
        560..=574 | 5400..=5599 => return macros::click(hwnd, d, id),
        580 => {
            if d.studio.api.is_some() {
                d.studio.api = None;
                d.note = "API locale arrêtée.".into()
            } else {
                d.studio.api = Some(crate::local_api::Server::start()?);
                d.note = "API active pour la session Windows en cours.".into()
            }
        }
        590 => {
            let list: Vec<_> = d.lib.profiles().collect();
            let names = list
                .iter()
                .map(|(i, p)| {
                    format!(
                        "{}   ·   {}   ·   n° {}",
                        p.name,
                        crate::i18n::tr(p.look.scene.name()),
                        i + 1
                    )
                })
                .collect::<Vec<_>>();
            let current = list.iter().position(|(_, p)| p.look == d.look);
            if let Some(n) = native::menu(hwnd, id, &names, current) {
                let i = list[n].0;
                return actions::load_slot(hwnd, d, v, i);
            }
        }
        592 | 593 => {
            let Some(slot) = d.studio.renaming else {
                return Ok(());
            };
            if id == 592 {
                let mut next = d.lib.clone();
                let name = actions::edit(hwnd, 206);
                next.rename(slot, &name)?;
                d.lib.commit(next)?;
                d.note = format!("Profil renommé « {name} ».");
            } else {
                actions::set_edit(hwnd, 206, "");
            }
            d.studio.renaming = None;
        }
        870..=878 => {
            reject_if(
                d.lib_error,
                "Profils ou macros illisibles. Fichiers conservés.",
            )?;
            let slot = d.collection * 3 + ((id - 870) % 3) as usize;
            let p = d.lib.profile(slot).ok_or("Profil absent.")?;
            if p.look.scene.retired() {
                return Ok(());
            }
            match id {
                870..=872 => {
                    d.studio.renaming = Some(slot);
                    actions::set_edit(hwnd, 206, &p.name);
                }
                873..=875 => {
                    let path = p.export(&studio::folder(true)?)?;
                    d.note = format!("Profil exporté dans le dossier des profils · {path}");
                }
                _ => {
                    let mut next = d.lib.clone();
                    next.toggle_playlist(slot)?;
                    d.lib.commit(next)?;
                    if d.ready().next().is_none() {
                        d.playlist = false
                    }
                    d.note = state_label(
                        d.lib.in_playlist(slot),
                        "Profil inclus dans la lecture.",
                        "Profil retiré de la lecture.",
                    )
                    .into();
                }
            }
        }
        879..=881 => {
            let (name, p) = example(&d.look, id);
            actions::choose(hwnd, d, v, p, true)?;
            d.studio.renaming = None;
            actions::set_edit(hwnd, 206, name);
            d.note = format!("{name} · Enregistre le profil pour le conserver.");
        }
        591 if !d.look.scene.retired() => {
            reject_if(
                d.lib_error,
                "Profils ou macros illisibles. Fichiers conservés.",
            )?;
            let name = actions::edit(hwnd, 206);
            reject_if(name.is_empty(), "Saisis un nom avant d’enregistrer.")?;
            reject_if(
                d.rules.invalid,
                "Profils ou macros illisibles. Fichiers conservés.",
            )?;
            actions::save_new(d, &name, d.look.clone())?;
            d.note = format!("Profil « {name} » enregistré.");
        }
        _ => (),
    }
    Ok(())
}

#[cfg(test)]
mod rules_tests;
