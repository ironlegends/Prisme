//! Clics de l’éditeur de macros.
use super::*;

fn select_layer(hwnd: HWND, d: &mut Desk, index: usize) {
    actions::disable_rules(hwnd, d);
    d.rules.reset_editor();
    d.rules.layer = index;
    d.rules.index = 0;
}

fn manage(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    let index = d.rules.layer;
    let mut next = std::borrow::Cow::Borrowed(d.rules.layers.as_slice());
    let start = next.len();
    let imported = "Couches importées. Les règles sont désactivées.";
    let (selected, note) = match id {
        563 => {
            next.to_mut().push(Book::default());
            (start, None)
        }
        5419 => {
            let folder = studio::folder(true)?;
            let names = files::names(&folder)?;
            reject_if(
                names.is_empty(),
                "Place un fichier .prisme-macros.json dans le dossier Prisme.",
            )?;
            let Some(i) = native::menu(hwnd, id, &names, None) else {
                return Ok(());
            };
            let books = files::import(&folder, &names[i], &d.lib)?;
            next.to_mut().extend(books);
            (start, Some(imported))
        }
        5423 => {
            let name = actions::edit(hwnd, 5422);
            reject_if(
                !crate::rules::valid_label(&name),
                "Choisis un nom de 1 à 32 caractères.",
            )?;
            next.to_mut()[index].name = name;
            (index, None)
        }
        5424 => {
            if start <= 1
                || !actions::ask(
                    hwnd,
                    "Prisme · Macros",
                    "Supprimer la couche et toutes ses règles ?",
                )
            {
                return Ok(());
            }
            next.to_mut().remove(index);
            (index.saturating_sub(1), None)
        }
        5426 if !cfg!(feature = "studio-lab") => {
            for book in files::signal_layers()? {
                if !next.iter().any(|b| b.name == book.name) {
                    next.to_mut().push(book);
                }
            }
            reject_if(next.len() == start, "Ces couches existent déjà.")?;
            (start, Some("Noms de couches importés sans règles."))
        }
        5436 | 5437 if d.rules.managing && d.rules.editing.is_none() => {
            let Some(book) = presets::pick(hwnd, d, id) else {
                return Ok(());
            };
            next.to_mut().push(book);
            (start, Some(imported))
        }
        _ => return Err("Banc d’essai en lecture seule.".into()),
    };
    reject_if(d.rules.invalid || selected >= next.len(), INVALID)?;
    files::save(&studio::folder(true)?, &next)?;
    d.rules.layers = next.into_owned();
    select_layer(hwnd, d, selected);
    if let Some(note) = note {
        d.note = note.into()
    }
    Ok(())
}

pub fn click(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    let r = &mut d.rules;
    if d.page != 6 || (r.draft.recording().is_some() && !matches!(id, 5411..=5418)) {
        return Ok(());
    }
    match id {
        560 => {
            let names = TRIGGERS.map(|t| t.1);
            if let Some(i) = native::menu(hwnd, id, &names, Some(r.trigger)) {
                r.trigger = i;
            }
        }
        561 => {
            let choices = r.actions(&d.lib);
            let current = r.draft.current().action;
            if let Some(action) =
                native::choose(hwnd, id, &choices, current, |a| action_name(a, &d.lib))
            {
                r.draft.current_mut().action = action;
            }
        }
        562 => {
            let labels = r
                .layers
                .iter()
                .enumerate()
                .map(|(i, b)| layer_name(i, b, &d.lib))
                .collect::<Vec<_>>();
            if let Some(i) = native::menu(hwnd, id, &labels, Some(r.layer))
                && i != r.layer
            {
                select_layer(hwnd, d, i);
            }
        }
        564 => {
            let list: Vec<_> = r.visible_rules(&d.lib).collect();
            let names: Vec<_> = list.iter().map(|(_, rule)| rule_name(rule)).collect();
            let current = list
                .iter()
                .position(|(i, _)| *i == r.index)
                .or((!list.is_empty()).then_some(0));
            if let Some(i) = native::menu(hwnd, id, &names, current) {
                r.index = list[i].0;
            }
        }
        565..=568 => {
            let (trigger, value, draft) = if id == 565 {
                let Some((index, rule)) = r.visible_selected(&d.lib) else {
                    return Ok(());
                };
                let draft = (rule.trigger, rule.value.clone(), Editor::from_rule(rule));
                r.index = index;
                draft
            } else {
                let (_, (trigger, value, action)) = TEMPLATES[(id - 566) as usize];
                let mut draft = Editor::default();
                draft.current_mut().action = action;
                (trigger, value.into(), draft)
            };
            r.trigger = TRIGGERS
                .iter()
                .position(|t| t.0 == trigger)
                .ok_or("Choisis un déclencheur.")?;
            r.editing = (id == 565).then_some(r.index);
            r.draft = draft;
            actions::set_edit(hwnd, 205, &value);
        }
        569 => {
            r.reset_editor();
            r.trigger = 0;
            actions::set_edit(hwnd, 205, "");
        }
        570..=574 => {
            let list: Vec<_> = r.visible_rules(&d.lib).map(|(i, _)| i).collect();
            let current = list.iter().position(|&i| i == r.index).unwrap_or(0);
            if let Some(i) = list.get((current / 5) * 5 + (id - 570) as usize) {
                r.index = *i;
            }
        }
        5400 => {
            let names = r
                .draft
                .steps
                .iter()
                .enumerate()
                .map(|(i, s)| format!("{}   ·   {}", i + 1, step_caption(s, &d.lib)))
                .collect::<Vec<_>>();
            if let Some(i) = native::menu(hwnd, id, &names, Some(r.draft.selected)) {
                r.draft.selected = i;
            }
        }
        5401 => {
            r.draft.insert();
        }
        5402 | 5403 => {
            r.draft.move_by(if id == 5402 { -1 } else { 1 });
        }
        5404 => r.draft.remove(),
        5407 | 5427..=5435 | 5440..=5443 if !r.managing => details::click(hwnd, &mut r.draft, id),
        5409 => r.playback.stop(),
        5410 if !r.draft.configuring && !r.managing => {
            actions::disable_rules(hwnd, d);
            d.rules.draft.record();
        }
        5411..=5416 => {
            let foreground = !hwnd.is_null() && unsafe { GetForegroundWindow() == hwnd };
            if !r
                .draft
                .press(foreground, (id - 5411) as usize, Instant::now())
            {
                return Err("Saisie interrompue. Vérifie le délai et la fenêtre active.".into());
            }
        }
        5417 | 5418 => r.draft.finish(id == 5417),
        5420 => {
            let name = files::export(&studio::folder(true)?, r.book())?;
            d.note = format!("Exporter   ·   %LOCALAPPDATA%\\Prisme\\{name}");
        }
        5421 | 5425 => {
            r.managing = id == 5421;
            actions::set_edit(hwnd, 5422, "");
            let rule = r
                .visible_selected(&d.lib)
                .map(|(_, rule)| rule.name.as_str());
            actions::set_edit(hwnd, 5444, rule.unwrap_or_default());
        }
        5445 if r.managing => {
            // Un nom vide rend à la règle son déclencheur comme titre.
            let name = actions::edit(hwnd, 5444);
            reject_if(
                !name.is_empty() && !crate::rules::valid_label(&name),
                "Choisis un nom de 1 à 32 caractères.",
            )?;
            reject_if(r.invalid, INVALID)?;
            let index = r.visible_selected(&d.lib).ok_or("Règle introuvable.")?.0;
            let mut next = r.layers.clone();
            next[r.layer].rules[index].name = name;
            files::save(&studio::folder(true)?, &next)?;
            r.layers = next;
        }
        563 | 5419 | 5422..=5424 | 5426 | 5436..=5437 => return manage(hwnd, d, id),
        _ => (),
    }
    Ok(())
}
