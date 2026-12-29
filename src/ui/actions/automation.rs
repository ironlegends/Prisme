//! Automatismes dans la fenêtre : raccourcis, édition, essai et exécution des règles, et rotation des profils.
use super::*;
use crate::{
    desktop::{Away, away},
    rules::Trigger,
};

pub(in crate::ui) const PAUSED: &str = "Prisme est en pause. Choisis « Reprendre », puis réessaie.";

pub fn disable_rules(hwnd: HWND, d: &mut Desk) {
    for id in d.rules.registered.drain(..) {
        unsafe {
            UnregisterHotKey(hwnd, id);
        }
    }
    d.rules.matcher = Matcher::default();
    d.rules.playback.stop();
    d.rules.active = false;
}

pub(in crate::ui) fn enable_rules(hwnd: HWND, d: &mut Desk) -> Result<(), String> {
    disable_rules(hwnd, d);
    let active = d
        .rules
        .book()
        .rules
        .iter()
        .filter(|r| r.enabled && !r.retired(&d.lib));
    if d.rules.invalid
        || active
            .clone()
            .any(|r| !r.valid() || !r.profiles_available(&d.lib))
    {
        return Err("Vérifie les profils de cette couche.".into());
    }
    reject_if(
        active.clone().next().is_none(),
        "Ajoute au moins une règle active dans la couche.",
    )?;
    let keys = active
        .filter_map(|r| Some((r.shortcut()?, r.value.clone())))
        .collect::<std::collections::BTreeMap<_, _>>();
    for (k, name) in keys {
        if unsafe {
            RegisterHotKey(
                hwnd,
                i32::from(k),
                MOD_NOREPEAT | MOD_CONTROL | MOD_ALT,
                k as u32,
            )
        } == 0
        {
            disable_rules(hwnd, d);
            return Err(format!("Ctrl + Alt + {name} · Raccourci indisponible."));
        }
        d.rules.registered.push(i32::from(k));
    }
    d.rules.active = true;
    Ok(())
}

pub(in crate::ui) fn save_draft(
    book: &mut Book,
    editing: Option<usize>,
    mut rule: Rule,
) -> Result<usize, String> {
    reject_if(!rule.valid(), "Vérifie le déclencheur et les étapes.")?;
    if book
        .rules
        .iter()
        .enumerate()
        .any(|(i, r)| Some(i) != editing && r.same_steps(&rule))
    {
        return Err("Cette règle existe déjà dans la couche.".into());
    }
    if let Some(i) = editing {
        let current = book.rules.get_mut(i).ok_or("Règle introuvable.")?;
        rule.enabled = current.enabled;
        rule.name.clone_from(&current.name);
        *current = rule;
        Ok(i)
    } else {
        book.rules.push(rule);
        Ok(book.rules.len() - 1)
    }
}

pub(super) fn rule_click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    let r = &mut d.rules;
    reject_if(r.draft.recording().is_some(), "Contrôle indisponible.")?;
    let forwards = id % 2 == 1;
    match id {
        110 | 111 => {
            r.trigger = step(r.trigger, forwards, TRIGGERS.len());
        }
        112 | 113 => {
            let options = r.actions(&d.lib);
            let i = options
                .iter()
                .position(|&a| a == r.draft.current().action)
                .unwrap_or(0);
            r.draft.current_mut().action = options[step(i, forwards, options.len())];
        }
        114 | 118 | 120 => {
            reject_if(r.invalid, "Fichier de macros invalide")?;
            let before = r.book().clone();
            let prev = r.visible_selected(&d.lib).map(|(i, _)| i);
            let layer = r.layer;
            let selected = if id == 114 {
                let new = r.draft.rule(TRIGGERS[r.trigger].0, edit(hwnd, 205));
                reject_if(
                    new.retired(&d.lib) || !new.profiles_available(&d.lib),
                    "Vérifie les profils de cette couche.",
                )?;
                save_draft(&mut r.layers[layer], r.editing, new)?
            } else {
                let Some(prev) = prev else { return Ok(()) };
                let rule = &mut r.layers[layer].rules[prev];
                if id == 118 {
                    rule.enabled = !rule.enabled;
                    prev
                } else {
                    if !ask(
                        hwnd,
                        "Prisme · Macros",
                        "Supprimer cette règle de la couche active ?",
                    ) {
                        return Ok(());
                    }
                    r.layers[layer].rules.remove(prev);
                    prev.saturating_sub(1)
                }
            };
            if let Err(e) = r.save() {
                r.layers[layer] = before;
                return Err(e);
            }
            r.index = selected;
            r.reset_editor();
            disable_rules(hwnd, d);
            d.note = "Règles enregistrées. Active la couche pour les utiliser.".into();
        }
        115 => {
            if r.active {
                disable_rules(hwnd, d)
            } else {
                enable_rules(hwnd, d)?;
            }
        }
        116 | 117 => {
            let indices: Vec<_> = r.visible_rules(&d.lib).map(|(i, _)| i).collect();
            if !indices.is_empty() {
                let pos = indices.iter().position(|i| *i == r.index).unwrap_or(0);
                r.index = indices[step(pos, forwards, indices.len())];
            }
        }
        119 => {
            let Some((index, rule)) = r.visible_selected(&d.lib) else {
                return Ok(());
            };
            if !r.active || !rule.enabled {
                return Err("Active la règle et la couche pour la tester.".into());
            }
            try_rule(hwnd, d, v, index)?;
        }
        121 | 122 => {
            if id == 122 && r.layer == r.layers.len() - 1 {
                reject_if(r.book().rules.is_empty(), "Aucune règle dans cette couche")?;
                r.layers.push(Book::default());
            }
            r.reset_editor();
            r.layer = step(r.layer, id == 122, r.layers.len());
            r.index = 0;
            disable_rules(hwnd, d);
        }
        _ => {}
    }
    Ok(())
}

pub(in crate::ui) fn try_rule(
    hwnd: HWND,
    d: &mut Desk,
    v: &View,
    index: usize,
) -> Result<(), String> {
    if let Some(reason) = halted(d, v) {
        return Err(reason.into());
    }
    let rule = d.rules.book().rules.get(index);
    if rule.ok_or("Règle introuvable.")?.needs_desktop(&d.lib)
        && let Some(away) = away()
    {
        return Err(match away {
            Away::Locked => {
                "Cette règle utilise l’écran ou le son du PC. Déverrouille le PC, puis réessaie."
            }
            Away::Dark => {
                "Cette règle utilise l’écran ou le son du PC. Rallume l’écran, puis réessaie."
            }
        }
        .into());
    }
    d.rules.playback.stop();
    schedule(d, index)?;
    play_step(hwnd, d, v);
    Ok(())
}

fn execute(hwnd: HWND, d: &mut Desk, v: &View, a: Action) -> Result<(), String> {
    if a.retired(&d.lib) {
        return Err(String::new());
    }
    let look = match a {
        Action::Scene(i) => d.look.with_scene(*SCENES.get(i).ok_or("Scène absente")?),
        Action::Saved(i) => d.lib.profile(i).ok_or("Profil retiré")?.look.clone(),
        Action::Next | Action::Previous => {
            let forward = a == Action::Next;
            let mut scene = next_scene(d.look.scene, forward);
            // Sans image du PC, l’ambiance écran figerait les lumières.
            if scene.uses_screen() && away().is_some() {
                scene = next_scene(scene, forward);
            }
            d.look.with_scene(scene)
        }
        Action::Level(n) => {
            d.look.level = n.min(100);
            apply(d);
            return Ok(());
        }
        Action::Pause => {
            stop_playback(d, true);
            return Ok(());
        }
        Action::TogglePlaylist => return playlist(d),
        Action::Media(n) => return media(hwnd, n),
    };
    choose(hwnd, d, v, look, false)
}

pub fn media(hwnd: HWND, n: u8) -> Result<(), String> {
    reject_if(cfg!(feature = "studio-lab"), "Média désactivé sur le banc.")?;
    let op = *[14usize, 12, 11, 8]
        .get(n as usize)
        .ok_or("Commande média inconnue")?;
    // La fenêtre transmet la commande multimédia standard au shell.
    if unsafe { PostMessageW(hwnd, WM_APPCOMMAND, hwnd as usize, (op << 16) as isize) } == 0 {
        return Err("Commande média indisponible.".into());
    }
    Ok(())
}

/// Ce qui arrête toutes les règles, ou rien si elles peuvent jouer.
fn halted(d: &mut Desk, v: &View) -> Option<&'static str> {
    let reason = if v.restoration.is_some() {
        "Vérifie l’état de la lampe puis acquitte l’alerte."
    } else if v.paused {
        PAUSED
    } else if v.pending {
        "Une connexion est déjà en cours."
    } else {
        return None;
    };
    if v.paused || v.restoration.is_some() {
        d.playlist = false;
    }
    d.rules.matcher = Matcher::default();
    d.rules.playback.stop();
    Some(reason)
}

/// PC verrouillé ou écran éteint, une règle de lumière joue encore. Les autres repartent d’un état neuf au réveil.
fn plays(rule: &Rule, lib: &Library, away: Option<Away>) -> bool {
    !rule.retired(lib)
        && away.is_none_or(|away| {
            // L’écran de verrouillage passe devant toutes les applis : ce déclencheur attend aussi.
            !rule.needs_desktop(lib) && (away == Away::Dark || rule.trigger != Trigger::Foreground)
        })
}

pub(super) fn schedule(d: &mut Desk, id: usize) -> Result<(), String> {
    let r = &mut d.rules;
    let rule = r.layers[r.layer]
        .rules
        .get(id)
        .ok_or("Règle introuvable.")?;
    if rule.retired(&d.lib) {
        return Err(String::new());
    }
    reject_if(
        !rule.profiles_available(&d.lib),
        "Vérifie les profils de cette couche.",
    )?;
    if !r.playback.start(r.active, id, rule, Instant::now()) {
        return Err("Séquence déjà en cours ou file pleine.".into());
    }
    if !rule.needs_desktop(&d.lib) {
        r.playback.outlast(id);
    }
    Ok(())
}

fn play_step(hwnd: HWND, d: &mut Desk, v: &View) {
    if away().is_some() {
        d.rules.playback.sleep();
    }
    if let Some(a) = d
        .rules
        .playback
        .take(Instant::now(), d.playlist, d.look.level)
        && let Err(e) = execute(hwnd, d, v, a)
    {
        d.rules.playback.stop();
        d.note = e;
    }
}

pub fn prepare_scan(d: &mut Desk, v: &View) {
    if halted(d, v).is_some() {
        return;
    }
    let state = std::cell::LazyCell::new(away);
    if let Some((scan, reply)) = d
        .rules
        .matcher
        .prepare(&d.rules.layers[d.rules.layer], |rule| {
            plays(rule, &d.lib, *state)
        })
    {
        d.sensors.scan(scan, reply);
    }
}

pub fn advance(hwnd: HWND, d: &mut Desk, v: &View) {
    if d.rules.active && halted(d, v).is_none() {
        play_step(hwnd, d, v);
    }
}

pub fn tick(hwnd: HWND, d: &mut Desk, v: &View, hotkey: Option<usize>) {
    if halted(d, v).is_some() {
        return;
    }
    let away = away();
    if d.rules.active {
        let layer = d.rules.layer;
        let fired = if let Some(id) = hotkey {
            d.rules
                .book()
                .rules
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    r.enabled
                        && r.valid()
                        && plays(r, &d.lib, away)
                        && r.shortcut().map(usize::from) == Some(id)
                })
                .map(|(i, _)| i)
                .collect()
        } else {
            d.rules
                .matcher
                .poll(&d.rules.layers[layer], |rule| plays(rule, &d.lib, away))
        };
        for id in fired {
            if let Err(e) = schedule(d, id) {
                d.note = e;
            }
        }
        play_step(hwnd, d, v);
    }
    if d.playlist && Instant::now() >= d.next {
        let lit = |i| {
            let screen = |p: &studio::Saved| p.look.scene.uses_screen();
            away.is_none() || !d.lib.profile(i).is_some_and(screen)
        };
        let slots: Vec<_> = d.ready().filter(|&i| lit(i)).collect();
        if slots.is_empty() {
            // Rien à lire sans l’image du PC : la lecture reprend au réveil.
            d.playlist = away.is_some();
            return;
        }
        let last = d.playhead.and_then(|i| slots.iter().position(|s| *s == i));
        let index = if d.shuffle && slots.len() > 1 {
            studio::shuffled_index(slots.len(), last).unwrap_or(0)
        } else {
            last.map_or(0, |i| (i + 1) % slots.len())
        };
        d.playhead = Some(slots[index]);
        if let Err(e) = execute(hwnd, d, v, Action::Saved(slots[index])) {
            d.note = e;
            d.playlist = false;
        }
        d.next = Instant::now() + Duration::from_secs(d.interval);
    }
}
