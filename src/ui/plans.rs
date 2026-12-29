//! Plans indépendants des profils d’effets. Aucun plan ne sélectionne une sortie.
use super::*;
use studio::plans::Plans;

#[derive(Default)]
pub struct Editor {
    saved: Plans,
    index: usize,
}
pub fn page(s: &mut Sheet, a: Area, e: &Editor) {
    let [x, y, w, h] = s.inspector(a, 17);
    let row = |off| [x, y + off, w, 36];
    let saved = e.saved.all();
    let plan = saved.get(e.index);
    s.title([x, y, w - 45, 34], format!("Mes plans  ·  {}", saved.len()));
    s.ico(479, [x + w - 36, y, 36, 34], "Fermer les plans", "\u{E711}");
    s.meta(row(36), "Positions, miroirs et intensité");
    s.field(209, row(81), "Nom du plan");
    s.primary(813, row(126), "Enregistrer un nouveau plan")
        .when(saved.len() < 32, "La collection contient déjà 32 plans.");
    s.fill([x, y + 185, w, 1], LINE);
    s.title(row(196), "Plans enregistrés");
    s.combo(
        811,
        row(240),
        "Plan",
        plan.map_or_else(
            || crate::i18n::text("Aucun plan enregistré"),
            |p| p.name.clone(),
        ),
    )
    .when(
        plan.is_some(),
        "Donne un nom au plan actuel pour l’enregistrer.",
    );
    s.meta(
        row(282),
        plan.map_or_else(
            || "Tu pourras le réutiliser avec une autre scène.".into(),
            |p| format!("Intensité enregistrée   ·   {} %", p.level),
        ),
    );
    s.btn(812, row(324), "Charger ce plan")
        .when(plan.is_some(), "Aucun plan enregistré");
    s.btn(814, parts(row(370), 2, 0, 7), "Remplacer")
        .when(plan.is_some(), "Aucun plan enregistré");
    s.danger(815, parts(row(370), 2, 1, 7), "Supprimer")
        .when(plan.is_some(), "Aucun plan enregistré");
    s.quiet(816, row(h - 40), "Retour au placement");
}
pub fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    if id == 816 || (id == 479 && d.studio.plans.is_some()) {
        d.studio.plans = None;
        return Ok(());
    }
    if matches!(id, 403 | 479) {
        if d.studio.plans.is_none() {
            d.studio.plans = Some(Editor {
                saved: Plans::load()?,
                index: 0,
            });
        }
        return Ok(());
    }
    let editor = d.studio.plans.as_mut().ok_or("Commande indisponible.")?;
    let i = editor.index;
    let plan = || editor.saved.all().get(i).ok_or("Choisis un plan.");
    let rename = |s: &str| actions::set_edit(hwnd, 209, s);
    match id {
        811 => {
            let names: Vec<_> = editor.saved.all().iter().map(|p| p.name.as_str()).collect();
            if let Some(next) = native::menu(hwnd, id, &names, Some(i)) {
                editor.index = next;
                rename(names[next]);
            }
        }
        812 => {
            let p = plan()?;
            command(Command::Reference(None));
            p.apply(&mut d.look);
            d.note = format!("Plan « {} » chargé. La scène est conservée.", p.name);
            d.studio.group = Default::default();
            actions::apply(d);
        }
        813..=815 => {
            let mut next = editor.saved.clone();
            let name = actions::edit(hwnd, 209);
            let (j, message) = if id == 815 {
                let old = plan()?;
                if !actions::ask(
                    hwnd,
                    "Prisme · Plans",
                    &format!(
                        "Supprimer le plan « {} » ?\n\nLes profils et la disposition en cours seront conservés.",
                        old.name
                    ),
                ) {
                    return Ok(());
                }
                next.remove(i)?;
                (
                    i.min(next.all().len().saturating_sub(1)),
                    "Plan retiré.".to_string(),
                )
            } else {
                let mut title = name.as_str();
                if id == 814 && title.is_empty() {
                    title = &plan()?.name
                }
                let j = next.put(
                    (id == 814).then_some(i),
                    title,
                    &d.look,
                    v.original.as_deref(),
                    v.original_areas.as_deref(),
                )?;
                if id == 814
                    && !actions::ask(
                        hwnd,
                        "Prisme · Plans",
                        &format!(
                            "Remplacer « {} » par « {} » avec la disposition actuelle ?",
                            plan()?.name,
                            title
                        ),
                    )
                {
                    return Ok(());
                }
                (j, format!("Plan « {title} » enregistré."))
            };
            next.save()?;
            rename(if id == 815 { "" } else { &next.all()[j].name });
            editor.saved = next;
            editor.index = j;
            d.note = message;
        }
        _ => return Err("Commande indisponible.".into()),
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_empty_plan_panel_allows_creation_but_guards_file_actions() {
        let mut d = Desk::new();
        d.page = 2;
        d.studio.plans = Some(Editor::default());
        let page = pages::compose(&d, &View::default(), [MIN_W, MIN_H]);
        for id in [209, 813, 479, 816] {
            assert!(page.control(id).unwrap().enabled)
        }
        for id in [811, 812, 814, 815] {
            assert!(!page.control(id).unwrap().enabled)
        }
        assert!(page.control(440).is_none());
    }
}
