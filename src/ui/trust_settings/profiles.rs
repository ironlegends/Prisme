//! Profils modifiés depuis le téléphone, avec les limites et les effets de la page Profils du bureau.
use super::{
    app::{ACTION, INVALID, hex, play},
    *,
};
use crate::{
    i18n::text,
    mobile_trust::router::app::{Edit, Seen},
    rules::Action,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const UNREADABLE: &str = "Profils ou macros illisibles. Fichiers conservés.";
const STALE: &str = "Ce profil vient de changer sur le PC.";

// Empreinte de ce que le téléphone affiche : une modification faite entre-temps l’invalide.
pub(super) fn stamp(shown: &impl serde::Serialize) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    serde_json::to_vec(shown)
        .unwrap_or_default()
        .hash(&mut hash);
    format!("{:016x}", hash.finish())
}

pub(super) fn list(d: &Desk) -> Value {
    let list: Vec<_> = d
        .lib
        .profiles()
        .map(|(slot, p)| {
            let look = &p.look;
            let rules = d.rules.layers.iter().flat_map(|book| &book.rules);
            let rules: Vec<_> = rules
                .filter(|r| r.steps().any(|s| s.action == Action::Saved(slot)))
                .map(|r| {
                    if r.name.is_empty() {
                        text(rule_trigger(r))
                    } else {
                        r.name.clone()
                    }
                })
                .collect();
            json!({"slot":slot,"was":stamp(p),"name":p.name,"scene":text(look.scene.name()),
                "i":look.scene.index(),"level":look.level,"colors":look.colors().map(hex),
                "loop":d.lib.in_playlist(slot),"start":d.lib.startup.as_deref() == Some(look),
                "manual":look.scene.needs_consent(),"rules":rules})
        })
        .collect();
    json!({"profiles":list,
        "loop":{"on":d.playlist,"every":d.interval,"shuffle":d.shuffle}})
}

pub(super) fn edit(
    hwnd: HWND,
    d: &mut Desk,
    v: &View,
    of: Option<Seen>,
    edit: Edit,
) -> Result<(), String> {
    match edit {
        Edit::Play { on } => {
            reject_if(on && v.paused, ACTION)?;
            if d.playlist != on {
                actions::playlist(d)?;
            }
            return Ok(());
        }
        Edit::Every { seconds } => {
            reject_if(!(5..=3600).contains(&seconds), INVALID)?;
            d.interval = seconds;
            d.next = Instant::now() + Duration::from_secs(seconds);
            return Ok(());
        }
        Edit::Shuffle { on } => {
            d.shuffle = on;
            return Ok(());
        }
        Edit::Example { index } => {
            reject_if(index > 2, INVALID)?;
            let (_, look) = library::example(&d.look, 879 + index);
            return play(hwnd, d, v, look);
        }
        _ => (),
    }
    reject_if(d.lib_error || d.rules.invalid, UNREADABLE)?;
    let new = matches!(edit, Edit::New { .. });
    let rewrites = matches!(edit, Edit::Replace {} | Edit::Remove {});
    // Comme au bureau, enregistrer la scène, remplacer ou retirer un profil arrête la lecture.
    let stops = rewrites || new && of.is_none();
    let mut next = d.lib.clone();
    let slot = change(&mut next, &d.rules, &d.look, of, edit)?;
    d.lib.commit(next)?;
    d.playlist &= !stops && d.ready().next().is_some();
    if new {
        d.collection = slot / 3;
    }
    if rewrites {
        d.rules.playback.stop();
        d.studio.renaming = None;
    }
    announce(hwnd, d, "Profils modifiés depuis le téléphone.");
    Ok(())
}

/// Prépare la nouvelle collection, sans rien écrire. Rend l’emplacement modifié.
fn change(
    lib: &mut Library,
    rules: &Automation,
    now: &Look,
    of: Option<Seen>,
    edit: Edit,
) -> Result<usize, String> {
    let seen = match of {
        Some(of) => {
            let saved = lib.profile(of.slot).filter(|p| {
                // Un profil devenu invisible sur le téléphone ne se modifie pas de là.
                !p.look.scene.retired() && stamp(p) == of.was
            });
            Some((of.slot, saved.ok_or(STALE)?.clone()))
        }
        None => None,
    };
    if let Edit::New { name } = edit {
        let look = seen.as_ref().map_or(now, |(_, p)| &p.look);
        let slot = actions::new_slot(lib, rules);
        store(lib, slot, &name, look)?;
        // Une copie garde le choix de l’original pour la lecture automatique.
        if let Some((from, _)) = seen
            && lib.in_playlist(slot) != lib.in_playlist(from)
        {
            lib.toggle_playlist(slot)?;
        }
        return Ok(slot);
    }
    let (slot, old) = seen.ok_or(INVALID)?;
    match edit {
        Edit::Rename { name } => store(lib, slot, &name, &old.look)?,
        Edit::Replace {} => store(lib, slot, &old.name, now)?,
        Edit::Remove {} => lib.remove(slot)?,
        Edit::Include { on } => {
            if lib.in_playlist(slot) != on {
                lib.toggle_playlist(slot)?;
            }
        }
        Edit::Startup { on } => {
            reject_if(
                on && old.look.scene.needs_consent(),
                "Les sources privées restent manuelles.",
            )?;
            if on {
                lib.startup = Some(old.look.clone().into());
            } else if lib.startup.as_deref() == Some(&old.look) {
                lib.startup = None;
            }
        }
        _ => return Err(INVALID.into()),
    }
    // Le téléphone règle le démarrage profil par profil : l’aperçu mémorisé suit celui qui change.
    let left = |look: &Look| !lib.profiles().any(|(_, p)| p.look == *look);
    if lib
        .startup
        .as_deref()
        .is_some_and(|s| *s == old.look && left(s))
    {
        lib.startup = lib.automatic(slot).map(|p| p.look.clone().into());
    }
    Ok(slot)
}

fn store(lib: &mut Library, slot: usize, name: &str, look: &Look) -> Result<(), String> {
    reject_if(look.scene.retired(), INVALID)?;
    lib.set(slot, name, look.clone())
        .map_err(|_| "Choisis un nom de 1 à 32 caractères.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Aucun essai n’appelle `commit` : la vraie collection de ce PC reste intacte.
    fn shelf() -> (Library, Automation, Look) {
        let mut lib = Library::default();
        for (i, scene) in [Scene::Aurora, Scene::Neon, Scene::Audio]
            .iter()
            .enumerate()
        {
            lib.set(i, scene.name(), Look::default().with_scene(*scene))
                .unwrap();
        }
        let steps = r#"{"rules":[{"trigger":"Clock","value":"18:30","action":{"Saved":3},"enabled":true}]}"#;
        let rules = Automation {
            layers: vec![serde_json::from_str(steps).unwrap()],
            ..Default::default()
        };
        (lib, rules, Look::default().with_scene(Scene::Ocean))
    }

    fn seen(lib: &Library, slot: usize) -> Option<Seen> {
        let was = stamp(lib.profile(slot).unwrap());
        Some(Seen { slot, was })
    }

    fn name(name: &str) -> String {
        name.into()
    }

    #[test]
    fn a_phone_creates_copies_and_changes_only_the_profile_it_was_shown() {
        let (mut lib, rules, now) = shelf();
        let old = seen(&lib, 1);
        let of = seen(&lib, 1);
        change(
            &mut lib,
            &rules,
            &now,
            of,
            Edit::Rename {
                name: name(" Jeu "),
            },
        )
        .unwrap();
        assert_eq!(lib.profile(1).unwrap().name, "Jeu");
        let late = change(&mut lib, &rules, &now, old, Edit::Remove {});
        assert_eq!(late.unwrap_err(), STALE);
        for bad in ["", "  ", &"x".repeat(33), "a\nb"] {
            let edit = Edit::New { name: name(bad) };
            assert!(change(&mut lib, &rules, &now, None, edit).is_err());
        }
        assert!(change(&mut lib, &rules, &now, None, Edit::Remove {}).is_err());
        // L’emplacement 3 est vide mais une règle le désigne : il n’est jamais réattribué.
        let new = Edit::New { name: name("Mer") };
        assert_eq!(change(&mut lib, &rules, &now, None, new), Ok(4));
        assert_eq!(lib.profile(4).unwrap().look, now);
        let of = seen(&lib, 1);
        change(&mut lib, &rules, &now, of, Edit::Include { on: false }).unwrap();
        let of = seen(&lib, 1);
        let copy = Edit::New {
            name: name("Jeu 2"),
        };
        assert_eq!(change(&mut lib, &rules, &now, of, copy), Ok(5));
        assert_eq!(lib.profile(5).unwrap().look, lib.profile(1).unwrap().look);
        assert!(!lib.in_playlist(5) && lib.in_playlist(4));
    }

    #[test]
    fn the_startup_preview_follows_its_profile_and_never_opens_the_sound() {
        let (mut lib, rules, now) = shelf();
        let go = |lib: &mut Library, slot, edit| {
            let of = seen(lib, slot);
            change(lib, &rules, &now, of, edit)
        };
        assert!(go(&mut lib, 2, Edit::Startup { on: true }).is_err());
        assert!(go(&mut lib, 2, Edit::Include { on: true }).is_err());
        go(&mut lib, 0, Edit::Startup { on: true }).unwrap();
        go(&mut lib, 1, Edit::Startup { on: false }).unwrap();
        assert_eq!(lib.startup.as_deref().unwrap().scene, Scene::Aurora);
        go(&mut lib, 0, Edit::Replace {}).unwrap();
        assert_eq!(lib.startup.as_deref().unwrap().scene, Scene::Ocean);
        assert_eq!(lib.profile(0).unwrap().name, Scene::Aurora.name());
        go(&mut lib, 0, Edit::Remove {}).unwrap();
        assert!(lib.startup.is_none() && lib.profile(0).is_none());
    }

    #[test]
    fn automatic_play_has_the_limits_of_the_desktop() {
        let mut d = Desk::new();
        (d.lib, d.rules, d.look) = shelf();
        let mut v = View::default();
        let mut go = |v: &View, action| edit(null_mut(), &mut d, v, None, action);
        assert!(go(&v, Edit::Every { seconds: 4 }).is_err());
        go(&v, Edit::Every { seconds: 90 }).unwrap();
        go(&v, Edit::Shuffle { on: true }).unwrap();
        go(&v, Edit::Play { on: true }).unwrap();
        go(&v, Edit::Play { on: true }).unwrap();
        v.paused = true;
        assert!(go(&v, Edit::Play { on: true }).is_err());
        assert!(go(&v, Edit::Example { index: 3 }).is_err());
        let list = list(&d);
        assert_eq!(list["loop"], json!({"on":true,"every":90,"shuffle":true}));
        let row = &list["profiles"][2];
        assert_eq!(
            (&row["manual"], &row["loop"], &row["rules"]),
            (&json!(true), &json!(false), &json!([]))
        );
    }
}
