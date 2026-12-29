//! Modèles de couches, ajoutés désactivés et prêts à régler.
use super::*;

pub(in crate::ui) fn layers(lib: &Library) -> Vec<Book> {
    let mut books = Vec::new();
    let mut add = |name: &str, pairs: [(Trigger, &str, Action); 2]| {
        let rules = pairs
            .into_iter()
            .map(|(trigger, value, action)| {
                let mut editor = Editor::default();
                editor.current_mut().action = action;
                let mut rule = editor.rule(trigger, value.into());
                rule.enabled = false;
                rule
            })
            .collect();
        books.push(Book {
            name: crate::i18n::text(name),
            rules,
        });
    };
    add(
        "Alimentation",
        [
            (Trigger::Power, "DC", Action::Level(30)),
            (Trigger::Power, "AC", Action::Level(75)),
        ],
    );
    add(
        "Inactivité",
        [
            (Trigger::Idle, "600", Action::Level(20)),
            (Trigger::Resume, "600", Action::Level(80)),
        ],
    );
    let mut slots = lib.automatic_profiles().map(|(i, _)| Action::Saved(i));
    let morning = slots.next().unwrap_or(Action::Scene(1));
    let evening = slots.next().unwrap_or(Action::Scene(9));
    add(
        "Heure locale",
        [
            (Trigger::Clock, "08:00", morning),
            (Trigger::Clock, "18:30", evening),
        ],
    );
    books
}

fn combine(a: &Book, b: &Book) -> Book {
    let mut book = Book::default();
    for rule in a.rules.iter().chain(&b.rules) {
        if !book.rules.iter().any(|other| other.same_steps(rule)) {
            let mut disabled = rule.clone();
            disabled.enabled = false;
            book.rules.push(disabled);
        }
    }
    book
}

pub(super) fn pick(hwnd: HWND, d: &Desk, id: u32) -> Option<Book> {
    if id == 5436 {
        let options = layers(&d.lib);
        let names = options.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
        return native::menu(hwnd, id, &names, None).map(|i| options[i].clone());
    }
    let r = &d.rules;
    let options = r
        .layers
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != r.layer)
        .collect::<Vec<_>>();
    let names = options
        .iter()
        .map(|(i, b)| layer_name(*i, b, &d.lib))
        .collect::<Vec<_>>();
    if options.is_empty() {
        return None;
    }
    native::menu(hwnd, id, &names, None).map(|i| combine(r.book(), options[i].1))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combine_matches_the_editor_for_exe_case_and_keeps_distinct_steps() {
        let mut editor = Editor::default();
        editor.current_mut().action = Action::TogglePlaylist;
        let one = editor.rule(Trigger::Foreground, "Draw.exe".into());
        let mut two = one.clone();
        two.value = "draw.exe".into();
        two.enabled = !one.enabled;
        let mut other = two.clone();
        other.action = Action::Pause;
        let a = Book {
            name: String::new(),
            rules: vec![one],
        };
        let b = Book {
            name: String::new(),
            rules: vec![two, other],
        };
        let result = combine(&a, &b);
        assert_eq!(result.rules.len(), 2);
        assert_eq!(result.rules[0].value, "Draw.exe");
        assert_eq!(result.rules[1].action, Action::Pause);
        assert!(result.rules.iter().all(|r| !r.enabled));
    }
    #[test]
    fn rules_presets_skip_sensitive_slots_and_combining_leaves_both_originals_alone() {
        let mut lib = Library::default();
        lib.slots.push(None);
        for (i, scene) in [Scene::Audio, Scene::Camera, Scene::Aurora, Scene::Ocean]
            .into_iter()
            .enumerate()
        {
            let mut look = Look::default();
            look.scene = scene;
            lib.set(i, &format!("Profile {i}"), look).unwrap();
        }
        let mut books = layers(&lib);
        for book in &books {
            assert!(
                book.rules
                    .iter()
                    .all(|r| r.valid() && !r.enabled && r.profiles_available(&lib))
            );
        }
        let clock = books.pop().unwrap();
        assert_eq!(clock.rules[0].action, Action::Saved(2));
        assert_eq!(clock.rules[1].action, Action::Saved(3));
        let mut extra = books.pop().unwrap();
        extra.rules.push(clock.rules[0].clone());
        extra.rules[2].enabled = true;
        let combined = combine(&clock, &extra);
        assert!(extra.rules[2].enabled);
        assert_eq!(clock.rules.len(), 2);
        assert_eq!(combined.rules.len(), 4);
        assert!(combined.rules.iter().all(|r| !r.enabled));
    }
}
