//! Règles et couches modifiées depuis le téléphone, avec les limites et les effets de la page Macros du bureau.
use super::{app::INVALID, profiles::stamp, *};
use crate::{
    i18n::text,
    mobile_trust::router::app::{Macro, Spot},
    rules::{Book, files, valid_label},
};
use serde_json::{Value, json};

const STALE: &str = "Ces règles viennent de changer sur le PC.";
const NAME: &str = "Choisis un nom de 1 à 32 caractères.";

pub(super) fn title(i: usize, name: &str) -> String {
    if name.is_empty() {
        format!("{} {}", text("Couche"), i + 1)
    } else {
        name.into()
    }
}

/// Les règles partent telles qu’enregistrées : le téléphone les affiche et les modifie avec ses propres mots.
pub(super) fn list(d: &Desk) -> Value {
    let r = &d.rules;
    let layers: Vec<_> = r
        .layers
        .iter()
        .enumerate()
        .map(|(i, book)| {
            let rules: Vec<_> = book
                .rules
                .iter()
                .enumerate()
                .filter(|(_, rule)| !rule.retired(&d.lib))
                .map(|(id, rule)| json!({"id":id,"was":stamp(rule),"rule":rule}))
                .collect();
            json!({"name":title(i, &book.name),"was":stamp(book),"rules":rules})
        })
        .collect();
    let running = r.playback.progress().map(
        |(rule, step, steps, left)| json!({"rule":rule,"step":step,"steps":steps,"left":left}),
    );
    json!({"active":r.active,"invalid":r.invalid,"layer":r.layer,"layers":layers,"running":running})
}

pub(super) fn edit(hwnd: HWND, d: &mut Desk, of: Option<Spot>, edit: Macro) -> Result<(), String> {
    let r = &d.rules;
    reject_if(r.draft.recording().is_some(), "Contrôle indisponible.")?;
    reject_if(r.invalid, "Fichier de macros invalide")?;
    let mut next = r.layers.clone();
    let layer = change(&mut next, r.layer, &d.lib, of, edit)?;
    if next != r.layers {
        files::save(&studio::folder(true)?, &next)?;
    }
    // Comme au bureau, tout changement coupe les automatismes et ferme la règle ouverte dans l’éditeur.
    actions::disable_rules(hwnd, d);
    let r = &mut d.rules;
    r.layers = next;
    r.reset_editor();
    if r.layer != layer {
        r.layer = layer;
        r.index = 0;
    }
    announce(hwnd, d, "Règles modifiées depuis le téléphone.");
    Ok(())
}

/// Prépare les nouvelles couches, sans rien écrire. Rend la couche qui sera en cours.
fn change(
    layers: &mut Vec<Book>,
    now: usize,
    lib: &Library,
    of: Option<Spot>,
    edit: Macro,
) -> Result<usize, String> {
    let Some(Spot { layer, rule, was }) = of else {
        let Macro::Create { name, preset } = edit else {
            return Err(INVALID.into());
        };
        let mut book = match preset {
            Some(i) => library::layer_presets(lib).into_iter().nth(i),
            None => Some(Book::default()),
        }
        .ok_or(INVALID)?;
        // Sans nom, la couche garde celui du modèle ou son numéro.
        if !name.trim().is_empty() {
            book.name = named(&name)?;
        }
        layers.push(book);
        return Ok(layers.len() - 1);
    };
    let seen = layers.get(layer).and_then(|book| match rule {
        Some(i) => book.rules.get(i).filter(|r| !r.retired(lib)).map(stamp),
        None => Some(stamp(book)),
    });
    reject_if(seen != Some(was), STALE)?;
    let book = &mut layers[layer];
    match (edit, rule) {
        (Macro::Save { rule: new }, _) => {
            let mut new = *new;
            reject_if(
                new.retired(lib) || !new.profiles_available(lib),
                "Vérifie les profils de cette couche.",
            )?;
            let name = std::mem::take(&mut new.name);
            let i = actions::save_draft(book, rule, new)?;
            book.rules[i].name = name;
        }
        (Macro::Enable { on }, Some(i)) => book.rules[i].enabled = on,
        (Macro::Remove {}, Some(i)) => drop(book.rules.remove(i)),
        (Macro::Rename { name }, None) => book.name = named(&name)?,
        (Macro::Use {}, None) => return Ok(layer),
        (Macro::Drop {}, None) => {
            reject_if(layers.len() < 2, INVALID)?;
            layers.remove(layer);
            // La couche en cours reste la même. Si c’est elle qui part, la précédente prend sa place.
            return Ok(now.saturating_sub((layer <= now).into()));
        }
        _ => return Err(INVALID.into()),
    }
    Ok(now)
}

fn named(name: &str) -> Result<String, String> {
    let name = name.trim();
    reject_if(!valid_label(name), NAME)?;
    Ok(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{Action, Rule};

    // Aucun essai n’appelle `edit` ni `save` : les vraies macros de ce PC restent intactes.
    fn shelf() -> (Vec<Book>, Library) {
        let mut lib = Library::default();
        for (i, scene) in [Scene::Aurora, Scene::Audio].into_iter().enumerate() {
            lib.set(i, scene.name(), Look::default().with_scene(scene))
                .unwrap();
        }
        let layers = r#"[{"name":"Soir","rules":[
            {"name":"Fin","trigger":"Clock","value":"18:30","action":{"Saved":0},"enabled":false},
            {"trigger":"Clock","value":"20:00","action":{"Scene":13},"enabled":true},
            {"trigger":"Idle","value":"600","action":{"Level":15},"enabled":true}]},
            {"rules":[]}]"#;
        (serde_json::from_str(layers).unwrap(), lib)
    }

    fn spot(layers: &[Book], layer: usize, rule: Option<usize>) -> Option<Spot> {
        let book = &layers[layer];
        let was = rule.map_or_else(|| stamp(book), |i| stamp(&book.rules[i]));
        Some(Spot { layer, rule, was })
    }

    fn save(rule: &str) -> Macro {
        Macro::Save {
            rule: serde_json::from_str::<Box<Rule>>(rule).unwrap(),
        }
    }

    #[test]
    fn a_phone_edits_only_the_rule_it_was_shown() {
        let (mut layers, lib) = shelf();
        let old = spot(&layers, 0, Some(0));
        let of = spot(&layers, 0, Some(0));
        let night = r#"{"name":"Nuit","trigger":"Clock","value":"22:00","action":{"Level":20},"enabled":true,
            "program":{"repeat":2,"then":[{"action":"Next","delay_ms":1500,"condition":{"Pass":2}}]}}"#;
        assert_eq!(change(&mut layers, 1, &lib, of, save(night)), Ok(1));
        let saved = &layers[0].rules[0];
        // L’interrupteur garde sa position : il se change à part.
        assert!(saved.name == "Nuit" && !saved.enabled && saved.program.repeat == 2);
        let late = change(&mut layers, 0, &lib, old, Macro::Remove {});
        assert_eq!(late.unwrap_err(), STALE);
        // La règle d’une source retirée n’apparaît pas sur le téléphone : il ne peut pas l’atteindre.
        let hidden = spot(&layers, 0, Some(1));
        let on = Macro::Enable { on: false };
        assert_eq!(change(&mut layers, 0, &lib, hidden, on).unwrap_err(), STALE);
        let of = spot(&layers, 0, Some(0));
        change(&mut layers, 0, &lib, of, Macro::Enable { on: true }).unwrap();
        assert!(layers[0].rules[0].enabled);
        let of = spot(&layers, 0, Some(2));
        change(&mut layers, 0, &lib, of, Macro::Remove {}).unwrap();
        assert_eq!(layers[0].rules.len(), 2);
    }

    #[test]
    fn the_desktop_limits_hold_for_a_rule_sent_by_a_phone() {
        let (mut layers, lib) = shelf();
        let mut add = |rule: &str| {
            let of = spot(&layers, 0, None);
            change(&mut layers, 0, &lib, of, save(rule))
        };
        for refused in [
            r#"{"trigger":"Clock","value":"25:00","action":"Next","enabled":true}"#,
            r#"{"trigger":"Clock","value":"07:00","action":{"Saved":1},"enabled":true}"#,
            r#"{"trigger":"Clock","value":"07:00","action":{"Saved":9},"enabled":true}"#,
            r#"{"trigger":"Clock","value":"07:00","action":{"Scene":12},"enabled":true}"#,
            r#"{"trigger":"Clock","value":"07:00","action":{"Scene":13},"enabled":true}"#,
            r#"{"trigger":"Clock","value":"07:00","action":{"Media":0},"enabled":true}"#,
            r#"{"trigger":"Idle","value":"600","action":{"Level":15},"enabled":false}"#,
        ] {
            assert!(add(refused).is_err(), "{refused}");
        }
        let ok = r#"{"trigger":"Shortcut","value":"1","action":{"Media":0},"enabled":true}"#;
        assert_eq!(add(ok), Ok(0));
        assert!(layers[0].rules[3].enabled);
    }

    #[test]
    fn layers_are_created_named_chosen_and_dropped_one_at_a_time() {
        let (mut layers, lib) = shelf();
        let new = |name: &str, preset| Macro::Create {
            name: name.into(),
            preset,
        };
        assert!(change(&mut layers, 0, &lib, None, new("x\ny", None)).is_err());
        assert!(change(&mut layers, 0, &lib, None, new("", Some(3))).is_err());
        assert!(change(&mut layers, 0, &lib, None, Macro::Drop {}).is_err());
        assert_eq!(
            change(&mut layers, 0, &lib, None, new(" Jeu ", Some(2))),
            Ok(2)
        );
        let clock = &layers[2];
        assert!(clock.name == "Jeu" && clock.rules.iter().all(|r| !r.enabled));
        assert_eq!(clock.rules[0].action, Action::Saved(0));
        let of = spot(&layers, 1, None);
        let name = Macro::Rename { name: " ".into() };
        assert_eq!(change(&mut layers, 2, &lib, of, name).unwrap_err(), NAME);
        let of = spot(&layers, 1, None);
        assert_eq!(change(&mut layers, 2, &lib, of, Macro::Use {}), Ok(1));
        // Retirer une couche d’avant garde la même en cours.
        let of = spot(&layers, 0, None);
        assert_eq!(change(&mut layers, 2, &lib, of, Macro::Drop {}), Ok(1));
        assert_eq!(layers[1].name, "Jeu");
        let of = spot(&layers, 0, None);
        assert_eq!(change(&mut layers, 0, &lib, of, Macro::Drop {}), Ok(0));
        let of = spot(&layers, 0, None);
        assert!(change(&mut layers, 0, &lib, of, Macro::Drop {}).is_err());
        // Une action de règle ne vise jamais une couche entière.
        let of = spot(&layers, 0, None);
        assert!(change(&mut layers, 0, &lib, of, Macro::Remove {}).is_err());
        assert_eq!(layers.len(), 1);
    }
}
