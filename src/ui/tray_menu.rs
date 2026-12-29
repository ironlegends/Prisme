//! Commandes rapides sans ouverture de source privée ni mise en service de sortie.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Quick {
    Show,
    Pause,
    Preview,
    Stop,
    Level(u8),
    Scene(usize),
    Saved(usize),
    Quit,
}
struct Entry {
    label: String,
    action: Option<Quick>,
    checked: bool,
}
fn available(action: Quick, d: &Desk, v: &View) -> bool {
    match action {
        Quick::Show | Quick::Quit => true,
        Quick::Stop => v.pending || v.mode != Mode::default() || d.auxiliary_active(),
        _ if v.restoration.is_some() || v.pending => false,
        Quick::Preview => v.paused && !d.look.scene.retired(),
        _ if v.paused => false,
        Quick::Pause => true,
        Quick::Level(n) => (1..=100).contains(&n),
        Quick::Scene(i) => SCENES
            .get(i)
            .is_some_and(|s| !s.needs_consent() && !s.retired()),
        Quick::Saved(i) => d.lib.automatic(i).is_some_and(|p| !p.look.scene.retired()),
    }
}
fn choices(d: &Desk, v: &View) -> Vec<Entry> {
    let mut items = vec![];
    let mut add = |text: &str, action: Option<Quick>, checked: bool| {
        if action.is_none_or(|a| available(a, d, v)) {
            items.push(Entry {
                label: if matches!(action, Some(Quick::Saved(_))) {
                    text.replace('&', "&&")
                } else {
                    crate::i18n::tr(text).replace('&', "&&")
                },
                action,
                checked,
            });
        }
    };
    add("Ouvrir Prisme", Some(Quick::Show), false);
    if d.lan.active() {
        add("LAN  ·  UDP", None, false);
    }
    if v.restoration.is_some() {
        add("État de la lampe à vérifier", None, false);
        add("Arrêter les sorties", Some(Quick::Stop), false)
    } else if v.pending {
        add("Connexion en cours…", None, false);
        add("Arrêter les sorties", Some(Quick::Stop), false)
    } else {
        add("Mettre en pause", Some(Quick::Pause), false);
        add("Reprendre en aperçu local", Some(Quick::Preview), false);
        add("Arrêter les sorties", Some(Quick::Stop), false);
        if !v.paused {
            add(&format!("Intensité   ·   {} %", d.look.level), None, false);
            for n in [25, 50, 75, 100] {
                add(&format!("{n} %"), Some(Quick::Level(n)), d.look.level == n)
            }
            let favorites = SCENES.iter().enumerate().filter(|&(i, scene)| {
                i == 0
                    || (d.studio.favorites.contains(i)
                        && !scene.needs_consent()
                        && !scene.retired())
            });
            for (n, (i, scene)) in favorites.take(6).enumerate() {
                if n == 0 {
                    add("Écran et favoris", None, false)
                }
                add(scene.name(), Some(Quick::Scene(i)), *scene == d.look.scene);
            }
            for (n, (i, p)) in d.lib.automatic_profiles().take(4).enumerate() {
                if n == 0 {
                    add("Profils", None, false)
                }
                add(&p.name, Some(Quick::Saved(i)), p.look == d.look);
            }
        }
    }
    add("", None, false);
    add("Quitter Prisme", Some(Quick::Quit), false);
    items
}
fn pick(hwnd: HWND, items: &[Entry]) -> Option<Quick> {
    let mut pt = POINT::default();
    // SAFETY: la boucle modale n’emprunte pas Desk. Aucune chaîne ne survit à AppendMenuW.
    unsafe {
        if GetCursorPos(&mut pt) == 0 {
            return None;
        }
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (i, e) in items.iter().enumerate() {
            let mut flags = if e.label.is_empty() {
                MF_SEPARATOR
            } else if e.action.is_none() {
                MF_GRAYED
            } else {
                MF_STRING
            };
            if e.checked {
                flags |= MF_CHECKED
            }
            if AppendMenuW(menu, flags, i + 1, wide(&e.label).as_ptr()) == 0 {
                DestroyMenu(menu);
                return None;
            }
        }
        SetForegroundWindow(hwnd);
        let n = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        items.get((n as usize).checked_sub(1)?)?.action
    }
}
pub fn restore(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
}
pub fn show(hwnd: HWND) {
    if MODAL.replace(true) {
        return;
    }
    let entries = read_desk(|d| choices(d, &snapshot())).unwrap_or_default();
    let picked = pick(hwnd, &entries);
    MODAL.set(false);
    let Some(action) = picked else { return };
    let v = snapshot();
    if read_desk(|d| available(action, d, &v)) != Some(true) {
        return;
    }
    match action {
        Quick::Show => restore(hwnd),
        Quick::Quit => unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        },
        Quick::Pause | Quick::Preview | Quick::Stop => {
            edit_desk(|d| actions::stop_playback(d, action == Quick::Pause))
        }
        _ => edit_desk(|d| {
            let mut before = match action {
                Quick::Level(n) => {
                    let original = d.look.clone();
                    d.look.level = n;
                    actions::apply(d);
                    original
                }
                Quick::Scene(i) => d.look.with_scene(SCENES[i]),
                Quick::Saved(i) => {
                    let Some(p) = d.lib.automatic(i) else { return };
                    p.look.clone()
                }
                _ => return,
            };
            if !matches!(action, Quick::Level(_)) {
                match actions::select(hwnd, d, &v, &mut before, false) {
                    Ok(true) => (),
                    Ok(false) => return,
                    Err(e) => {
                        d.note = e;
                        return;
                    }
                }
            }
            d.note.clear();
            d.playlist = false;
            d.studio.undo.push(before, &d.look);
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translated_tray_preserves_literal_names_and_windows_mnemonics() {
        let mut d = Desk::new();
        d.lib = Library::default();
        d.lib
            .set(0, "Éclairage · Paramètres & Test", Look::default())
            .unwrap();
        let v = View::default();
        let actions = choices(&d, &v)
            .into_iter()
            .map(|e| e.action)
            .collect::<Vec<_>>();
        for &(code, _) in &crate::i18n::LANGUAGES[1..] {
            crate::i18n::test_language(code);
            let items = choices(&d, &v);
            assert_eq!(actions, items.iter().map(|e| e.action).collect::<Vec<_>>());
            assert_ne!(items[0].label, "Ouvrir Prisme");
            assert!(
                items
                    .iter()
                    .any(|entry| entry.action == Some(Quick::Saved(0))
                        && entry.label == "Éclairage · Paramètres && Test")
            );
        }
    }
    #[test]
    fn quick_choices_cannot_reopen_private_sources_or_reactivate_outputs() {
        let mut d = Desk::new();
        d.lib = Library::default();
        let mut v = View::default();
        for (i, s) in [Scene::Camera, Scene::Audio, Scene::Aurora]
            .into_iter()
            .enumerate()
        {
            let mut l = Look::default();
            l.scene = s;
            d.lib.set(i, "Contrôle & test", l).unwrap();
        }
        let actions = choices(&d, &v);
        let list: Vec<_> = actions.iter().filter_map(|e| e.action).collect();
        assert!(!list.contains(&Quick::Saved(0)));
        assert!(!available(Quick::Saved(0), &d, &v));
        assert!(!list.contains(&Quick::Saved(1)));
        assert!(list.contains(&Quick::Saved(2)));
        assert!(!list.contains(&Quick::Stop));
        assert!(list.contains(&Quick::Pause));
        v.paused = true;
        assert!(
            choices(&d, &v)
                .iter()
                .any(|e| e.action == Some(Quick::Preview))
        );
        d.look.scene = Scene::Camera;
        assert!(!available(Quick::Preview, &d, &v));
        d.look.scene = Scene::Screen;
        assert!(!available(Quick::Pause, &d, &v));
        assert!(!available(Quick::Saved(0), &d, &v));
        assert!(!available(Quick::Scene(12), &d, &v));
        assert!(!available(Quick::Scene(13), &d, &v));
        assert!(!available(Quick::Scene(9999), &d, &v));
        v.paused = false;
        v.mode.usb = 3;
        assert!(available(Quick::Stop, &d, &v));
        v.restoration = Some("restauration".into());
        assert!(
            choices(&d, &v)
                .iter()
                .any(|e| e.action == Some(Quick::Stop))
        );
        assert!(!available(Quick::Preview, &d, &v));
        v.mode = Mode::default();
        assert!(!available(Quick::Stop, &d, &v));
    }
}
