//! Les copies nommées sont des archives. Seul le chargement explicite change l’aperçu.
use super::*;
use crate::signal_import::copies::{self, Shelf};

const FULL: &str = "Les 16 emplacements sont occupés.";
const BAD: &str = "Copie SignalRGB invalide ou incompatible.";
const EMPTY: &str = "Aucun profil disponible.";
pub(super) const CONFIRM: &str = "Remplacer la copie de travail SignalRGB ?\n\nLa scène et la disposition importées seront utilisées en aperçu. Les sorties resteront arrêtées.";

#[derive(Default)]
pub(super) struct Manager {
    shelf: Shelf,
    selected: usize,
}

impl Manager {
    pub(super) fn selected_name(&self) -> Option<String> {
        self.shelf.names().get(self.selected).cloned()
    }
    pub(super) fn current(&self) -> Result<Snapshot, String> {
        self.shelf.current(&studio::folder(false)?, self.selected)
    }
    pub(super) fn compose(&self, s: &mut Sheet, pref: &Settings, v: &View) {
        let [x, y, w, h] = s.centered(1100);
        let right = x + w;
        let step = ((h - 134) / 3).clamp(113, 149);
        let saved = pref.imported.is_some();
        let names = self.shelf.names();
        let chosen = names.get(self.selected);
        let ready = chosen.is_some();
        let variants = pref
            .imported
            .as_ref()
            .map_or(&[][..], |r| r.variants.as_slice());
        let effect = variants
            .iter()
            .find(|(_, _, selected)| *selected)
            .map(|(_, scene, _)| scene.name())
            .unwrap_or("Ambiance écran");
        s.title([x, y, w - 185, 38], "Copies locales");
        s.btn(4216, [right - 154, y, 154, 38], "Retour");

        let top = y + 48;
        let mid = top + step / 2;
        let status = if pref.invalid {
            "Copie locale à vérifier.".into()
        } else if saved {
            format!("{effect}  ·  Effets compatibles  ·  {}", variants.len())
        } else {
            "Lecture du profil actif.".into()
        };
        s.title([x, mid - 27, w - 424, 26], "Profil SignalRGB");
        s.hint([x, mid, w - 424, 26], status);
        s.btn(
            4201,
            [right - 412, mid - 20, 195, 40],
            if saved { "Recharger" } else { "Importer" },
        )
        .when(available(v), WAIT);
        s.btn(4908, [right - 205, mid - 20, 205, 40], "Autres effets")
            .when(!variants.is_empty(), EMPTY)
            .when(available(v), WAIT);
        s.fill([x, top + step, w, 1], LINE);

        let next = mid + step;
        let input = w - 424;
        s.hint([x, next - 39, input, 25], "Nom du profil");
        s.field(4901, [x, next - 9, input, 40], "Nom du profil");
        s.btn(
            4903,
            [x + input + 12, next - 9, 195, 40],
            "Enregistrer la copie",
        )
        .when(saved, EMPTY)
        .when(!self.shelf.full(), FULL);
        s.btn(
            4904,
            [right - 205, next - 9, 205, 40],
            "Importer un fichier",
        )
        .when(!self.shelf.full(), FULL);
        s.fill([x, top + step * 2, w, 1], LINE);

        let next = next + step;
        let span = w - 446;
        s.hint(
            [x, next - 39, span, 25],
            format!(
                "Profils enregistrés  ·  {} / {}",
                names.len(),
                copies::CAPACITY
            ),
        );
        s.combo(
            4902,
            [x, next - 9, span, 40],
            "Profils enregistrés",
            chosen.cloned().unwrap_or_else(|| i18n::text(EMPTY)),
        )
        .when(ready, EMPTY);
        for (i, (id, title, kind)) in [
            (4905, "Charger", Kind::Primary),
            (4906, "Exporter", Kind::Button),
            (4907, "Supprimer", Kind::Danger),
        ]
        .into_iter()
        .enumerate()
        {
            s.add(
                id,
                parts([x + span + 12, next - 9, 434, 40], 3, i as i32, 9),
                title,
                kind,
            )
            .when(ready, EMPTY)
            .when(id != 4905 || available(v), WAIT);
        }
        let bottom = y + h - 55;
        s.meta(
            [x, bottom, w - 472, 38],
            if self.shelf.has_invalid() {
                "Profils incompatibles conservés, chargement désactivé"
            } else if self.shelf.full() {
                FULL
            } else if !available(v) {
                WAIT
            } else {
                "L’activation des appareils reste manuelle."
            },
        );
        s.btn(4912, [right - 462, bottom, 176, 38], "Comparer")
            .when(ready, EMPTY);
        s.btn(
            165,
            [right - 276, bottom, 276, 38],
            "Ouvrir les fichiers locaux",
        );
    }
}

fn choose_file(hwnd: HWND) -> Result<Option<Snapshot>, String> {
    let folder = studio::folder(false)?;
    file_dialog::open(
        hwnd,
        &i18n::tr("Importer un fichier"),
        "Prisme · SignalRGB\0*.signalrgb.json;signalrgb.json\0",
        Some(&folder),
        BAD,
    )?
    .map(|path| copies::import(&path))
    .transpose()
}

fn change_effect(hwnd: HWND, d: &mut Desk) -> Result<(), String> {
    let mut snap = signal_import::saved()?.ok_or(BAD)?;
    let variants = snap.variants();
    reject_if(variants.is_empty(), EMPTY)?;
    let names = snap.variant_names();
    let selected = variants.iter().position(|v| v.2);
    if let Some(slot) = native::menu(hwnd, 4908, &names, selected)
        && actions::ask(
            hwnd,
            "Prisme · SignalRGB",
            &format!("{}\n\n{CONFIRM}", names[slot]),
        )
    {
        snap.select(variants[slot].0)?;
        activate(hwnd, d, Some(snap))?;
    }
    Ok(())
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    if id == 4900 {
        d.preferences.manager = Some(Manager {
            shelf: Shelf::read(&studio::folder(false)?)?,
            selected: 0,
        });
        d.preferences.details = false;
        return Ok(());
    }
    reject_if(matches!(id, 4905 | 4908) && !available(v), WAIT)?;
    let manager = d
        .preferences
        .manager
        .as_mut()
        .ok_or("Commande indisponible.")?;
    let slot = manager.selected;
    match id {
        4902 => {
            if let Some(i) = native::menu(hwnd, id, &manager.shelf.names(), Some(slot)) {
                manager.selected = i;
            }
        }
        4903 | 4904 => {
            let name = actions::edit(hwnd, 4901);
            reject_if(
                name.is_empty(),
                "Choisis un nom unique de 1 à 32 caractères.",
            )?;
            let snapshot = if id == 4904 {
                let Some(file) = choose_file(hwnd)? else {
                    return Ok(());
                };
                file
            } else {
                signal_import::saved()?.ok_or(BAD)?
            };
            manager.selected = manager
                .shelf
                .save(&studio::folder(true)?, &name, &snapshot)?;
            d.note = "Copie enregistrée.".into();
            // SAFETY: le champ temporaire appartient à la fenêtre de travail.
            unsafe {
                SetDlgItemTextW(hwnd, 4901, w!(""));
            };
        }
        4905 => {
            let snap = manager.current()?;
            let name = &manager.shelf.names()[slot];
            if actions::ask(
                hwnd,
                "Prisme · SignalRGB",
                &format!("Profil · {name}\n\n{CONFIRM}"),
            ) {
                manager.current()?;
                activate(hwnd, d, Some(snap))?;
            }
        }
        4906 => {
            let file = manager.shelf.export(&studio::folder(true)?, slot)?;
            d.note = format!("Données locales  ·  {file}");
        }
        4907 => {
            let names = manager.shelf.names();
            let name = names.get(slot).ok_or(EMPTY)?;
            if actions::ask(
                hwnd,
                "Prisme · SignalRGB",
                &format!("Retirer « {name} » dans les profils de Prisme ?"),
            ) {
                manager.shelf.delete(&studio::folder(false)?, slot)?;
                manager.selected = slot.min(names.len().saturating_sub(2));
                d.note = "Profil retiré".into();
            }
        }
        4908 => return change_effect(hwnd, d),
        _ => return Err("Commande indisponible.".into()),
    }
    Ok(())
}
