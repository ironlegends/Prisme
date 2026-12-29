//! Édition des séquences locales et gestion des couches.
use super::*;
use crate::i18n::tr;
use crate::rules::{
    Action, Book, Condition, Counter, Editor, Join, MAX_DELAY, MAX_REPEAT, MAX_STEPS, PAD, Trigger,
    files,
};
use std::time::Instant;

mod details;
mod presets;
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(in crate::ui) use presets::layers as layer_presets;
const FINISH: &str = "Enregistre ou annule la modification en cours.";
const INVALID: &str = "Fichier de macros invalide";

pub fn macros(s: &mut Sheet, d: &Desk) {
    let left = parts(s.work, 2, 0, GAP);
    let right = parts(s.work, 2, 1, GAP);
    let r = &d.rules;
    let first = s.controls.len();
    editor(s, d, left);
    s.bg = BG;
    if let Some(steps) = r.draft.recording() {
        for c in &mut s.controls[first..] {
            c.enabled = false;
        }
        record_panel(s, d, right, steps);
    } else if r.managing {
        layer_panel(s, d, right);
    } else if r.draft.configuring {
        details::panel(s, d, right);
    } else {
        list(s, d, right);
    }
    s.bg = BG;
}

fn step_caption(step: &crate::rules::Step, lib: &Library) -> String {
    let name = action_name(step.action, lib);
    format!("{name}   ·   {} ms", step.delay_ms)
}

fn step_title(e: &Editor) -> String {
    format!("Étape {} sur {}", e.selected + 1, e.steps.len())
}

fn timing(e: &Editor) -> [Binding<Editor>; 2] {
    let delay = e.current().delay_ms as i32;
    [
        Binding {
            id: 5405,
            title: "Délai",
            raw: delay,
            value: Value::new(delay, 0, MAX_DELAY as i32, " ms"),
            write: |e, n| e.current_mut().delay_ms = n as u32,
        },
        bind!(5406, "Répétitions", e.repeat, 1, MAX_REPEAT.into(), " ×"),
    ]
}

fn editor(s: &mut Sheet, d: &Desk, area: Area) {
    let [x, y, w, h] = s.inspector(area, 18);
    let r = &d.rules;
    let e = &r.draft;
    let step = e.current();
    let row = |offset| [x, y + offset, w, 36];
    let gap = ((h - 490) / 10).clamp(0, 10);
    let a = |pos, n| pos + gap * n;
    if let Some(i) = r.editing {
        s.title([x, y, w - 114, 32], format!("Modifier la règle {}", i + 1));
        s.quiet(569, [x + w - 110, y, 110, 32], "Annuler");
    } else {
        s.title(row(0), "Nouvelle règle");
    }
    let field = |i| parts(row(a(57, 1)), 2, i, 10);
    for (i, name) in ["Déclencheur", "Valeur"].into_iter().enumerate() {
        let [l, b, c, _] = field(i as i32);
        s.meta([l, b - 21, c, 20], name);
    }
    s.combo(560, field(0), "Déclencheur", TRIGGERS[r.trigger].1);
    s.field(205, field(1), "Valeur");
    s.meta([x, y + a(95, 1), w, 24], TRIGGERS[r.trigger].2);
    s.fill([x, y + a(124, 2), w, 1], LINE);
    let top = y + a(136, 2);
    s.combo(5400, [x, top, w - 172, 36], "Étape", step_title(e));
    for (i, (label, glyph, ok)) in [
        ("Ajouter une étape", "\u{E710}", e.steps.len() < MAX_STEPS),
        ("Avancer l’étape", "\u{E74A}", e.selected > 0),
        (
            "Reculer l’étape",
            "\u{E74B}",
            e.selected + 1 < e.steps.len(),
        ),
        ("Retirer l’étape", "\u{E74D}", e.steps.len() > 1),
    ]
    .into_iter()
    .enumerate()
    {
        s.ico(
            5401 + i as u32,
            [x + w - 164 + i as i32 * 42, top, 38, 36],
            label,
            glyph,
        )
        .when(ok, label);
    }
    let label = |s: &mut Sheet, offset, name: &str| {
        s.meta([x, y + offset, 88, 36], name);
        [x + 92, y + offset, w - 92, 36]
    };
    let mut action = label(s, a(181, 3), "Action");
    if let Action::Level(n) = step.action {
        action[2] -= 88;
        s.number(5408, [x + w - 80, action[1], 80, 36], "Intensité", pct(n));
    }
    s.combo(561, action, "Action", action_name(step.action, &d.lib));
    let [l, top, width, height] = label(s, a(226, 4), "Condition");
    s.combo(
        5407,
        [l, top, width - 96, height],
        "Condition",
        details::name(step.condition),
    )
    .when(!r.managing, "Ferme la gestion de la couche.");
    let tag = match step.join {
        Some(Join::And(_)) => "ET",
        Some(Join::Or(_)) => "OU",
        None if step.counter.is_some() => "Compteur",
        None => "Détails",
    };
    s.tab(5427, [l + width - 88, top, 88, height], tag, e.configuring)
        .explain("Condition · Compteur")
        .when(!r.managing, "Ferme la gestion de la couche.");
    let [delay, repeat] = timing(e);
    delay.slider(s, row(a(270, 5)));
    repeat.slider(s, row(a(310, 6)));
    let bottom = a(356, 7);
    s.btn(5410, [x, y + bottom, 133, 36], "Saisir les étapes")
        .explain("Seuls ces boutons et leurs délais sont enregistrés.")
        .when(!r.invalid, INVALID)
        .when(!r.managing, "Ferme la gestion de la couche.")
        .when(!e.configuring, "Fermer");
    s.primary(
        114,
        [x + 142, y + bottom, w - 142, 36],
        state_label(
            r.editing.is_some(),
            "Enregistrer les modifications",
            "Ajouter la règle",
        ),
    )
    .when(!r.invalid, INVALID);
    s.fill([x, y + h - 85, w, 1], LINE);
    s.toggle(
        115,
        [x, y + h - 74, w - 108, 36],
        "Activer pour cette session",
        r.active,
    )
    .when(
        r.active || r.visible_rules(&d.lib).any(|(_, rule)| rule.enabled),
        "Ajoute au moins une règle active dans la couche.",
    );
    s.btn(5409, [x + w - 100, y + h - 74, 100, 36], "Arrêter")
        .when(
            r.playback.running() || r.playback.counters != [0; 4],
            "Aucune séquence en cours.",
        );
    s.text(
        [x, y + h - 33, w, 28],
        if r.active {
            let status = state_label(r.playback.running(), "Séquence en cours", "Active");
            let [a, b, c, d] = r.playback.counters;
            format!("{status} · A {a}  B {b}  C {c}  D {d}")
        } else {
            "Une seule couche active à la fois.".to_owned()
        },
        13,
        400,
        if r.playback.running() { SKY } else { SOFT },
    );
}

fn layer_name(i: usize, b: &Book, lib: &Library) -> String {
    let label = if b.name.is_empty() {
        format!("Couche {}", i + 1)
    } else {
        format!("{}  —  {}", i + 1, b.name)
    };
    let count = b.rules.iter().filter(|r| !r.retired(lib)).count();
    format!(
        "{label}   ·   {count} règle{}",
        if count == 1 { "" } else { "s" }
    )
}

type RuleTemplate = (
    (&'static str, &'static str),
    (Trigger, &'static str, Action),
);
const TEMPLATES: [RuleTemplate; 3] = [
    (
        ("Changer de scène le soir", "Tous les jours à 18 h 30"),
        (Trigger::Clock, "18:30", Action::Next),
    ),
    (
        ("Réduire l’intensité", "Après 10 minutes d’inactivité"),
        (Trigger::Idle, "600", Action::Level(30)),
    ),
    (
        ("Passer à la scène suivante", "Raccourci Ctrl + Alt + 1"),
        (Trigger::Shortcut, "1", Action::Next),
    ),
];

fn list(s: &mut Sheet, d: &Desk, [x, y, w, h]: Area) {
    let r = &d.rules;
    let row = |dy, height| [x, y + dy, w, height];
    let list: Vec<_> = r.visible_rules(&d.lib).collect();
    s.combo(
        562,
        [x, y, w - 156, 36],
        "Couche",
        layer_name(r.layer, r.book(), &d.lib),
    )
    .when(r.editing.is_none(), FINISH);
    s.btn(563, [x + w - 148, y, 148, 36], "Nouvelle couche")
        .when(r.editing.is_none(), FINISH)
        .when(!r.invalid, INVALID);
    let tools = [
        (5421, "Gérer la couche"),
        (5419, "Importer…"),
        (5420, "Exporter"),
    ];
    for ((id, label), cell) in columns(row(45, 34), 7, tools) {
        s.quiet(id, cell, label)
            .when(!r.invalid, INVALID)
            .when(id == 5420 || r.editing.is_none(), FINISH);
    }
    if list.is_empty() {
        s.title(
            row(111, 34),
            if r.invalid {
                INVALID
            } else {
                "Aucune règle dans cette couche"
            },
        );
        s.hint(
            row(151, 28),
            state_label(
                r.invalid,
                "Le fichier original est conservé.",
                "Choisis un déclencheur puis une action à gauche.",
            ),
        );
        if !r.invalid {
            s.title(row(205, 33), "Modèles de règle");
            for (i, ((label, caption), _)) in TEMPLATES.into_iter().enumerate() {
                s.add(
                    566 + i as u32,
                    [x, y + 247 + i as i32 * 70, w, 62],
                    label,
                    Kind::Row(caption.into(), false),
                );
            }
            s.meta(
                row(465, 25),
                "Chaque modèle reste modifiable avant l’ajout.",
            );
        }
        return;
    }
    let current = list.iter().position(|(i, _)| *i == r.index).unwrap_or(0);
    let page = (current / 5) * 5;
    let pitch = ((h - 192) / 5).min(85);
    for (i, (index, rule)) in list.iter().copied().skip(page).take(5).enumerate() {
        let sequence = if rule.program.plain() {
            String::new()
        } else {
            format!(
                "   ·   {} × {}",
                rule.program.then.len() + 1,
                rule.program.repeat
            )
        };
        let mut details = format!(
            "{}   ·   {}{}",
            if rule.enabled { "Active" } else { "Inactive" },
            action_name(rule.action, &d.lib),
            sequence
        );
        if !rule.name.is_empty() {
            details = format!("{}   ·   {details}", rule_trigger(rule));
        }
        s.add(
            570 + i as u32,
            [x, y + 91 + i as i32 * pitch, w, pitch - 6],
            rule_name(rule),
            Kind::Row(details, index == list[current].0),
        );
    }
    s.combo(
        564,
        [x, y + h - 91, w - 126, 36],
        "Règle sélectionnée",
        format!("Règle {} sur {}", current + 1, list.len()),
    );
    s.btn(565, [x + w - 119, y + h - 91, 119, 36], "Modifier")
        .when(r.editing.is_none(), FINISH);
    let on = list[current].1.enabled;
    let footer = |i| parts([x, y + h - 42, w, 36], 3, i, 8);
    s.btn(118, footer(0), if on { "Désactiver" } else { "Activer" })
        .when(r.editing.is_none(), FINISH);
    s.btn(119, footer(1), "Tester")
        .when(
            r.active && on,
            "Active la règle et la couche pour la tester.",
        )
        .when(r.editing.is_none(), FINISH);
    s.danger(120, footer(2), "Supprimer")
        .when(r.editing.is_none(), FINISH);
}

fn record_panel(s: &mut Sheet, d: &Desk, area: Area, steps: &[crate::rules::Step]) {
    let [x, y, w, h] = s.inspector(area, 18);
    let row = |dy, height| [x, y + dy, w, height];
    s.title([x, y, w, 34], "Saisir les étapes");
    s.hint(row(46, 26), "Clique sur un bouton ou appuie sur Entrée.");
    s.meta(
        row(73, 25),
        "Seuls ces boutons et leurs délais sont enregistrés.",
    );
    for (i, a) in PAD.into_iter().enumerate() {
        let row = [x, y + 117 + (i / 2) as i32 * 58, w, 49];
        let button = parts(row, 2, (i % 2) as i32, 8);
        s.btn(5411 + i as u32, button, action_name(a, &d.lib))
            .when(steps.len() < MAX_STEPS, "Limite atteinte.");
    }
    s.title(row(304, 28), format!("Étape   {}", steps.len()));
    if let Some(step) = steps.last() {
        s.hint(row(338, 29), step_caption(step, &d.lib));
    }
    s.meta(
        [x, y + h - 85, w, 27],
        "La saisie remplacera les étapes du brouillon.",
    );
    let footer = |i| parts([x, y + h - 47, w, 39], 2, i, 9);
    s.btn(5418, footer(0), "Annuler");
    s.primary(5417, footer(1), "Utiliser les étapes")
        .when(!steps.is_empty(), "Ajouter une étape");
}

fn layer_panel(s: &mut Sheet, d: &Desk, area: Area) {
    let [x, y, w, h] = s.inspector(area, 18);
    let row = |dy, height| [x, y + dy, w, height];
    s.title([x, y, w - 100, 36], "Gérer la couche");
    s.quiet(5425, [x + w - 96, y, 96, 36], "Fermer");
    s.hint(
        row(42, 28),
        layer_name(d.rules.layer, d.rules.book(), &d.lib),
    );
    let name = |s: &mut Sheet, dy, id, label: &str| {
        s.field(id, [x, y + dy, w - 130, 36], label);
        s.btn(id + 1, [x + w - 120, y + dy, 120, 36], "Renommer");
    };
    s.meta(row(76, 22), "Nom de la couche");
    name(s, 100, 5422, "Nom de la couche");
    let layers = [(5436, "Modèles de couche"), (5437, "Combiner les couches")];
    s.buttons(row(146, 36), 8, layers)[1].when(d.rules.layers.len() > 1, "Nouvelle couche");
    if let Some((_, rule)) = d.rules.visible_selected(&d.lib) {
        s.fill(row(194, 1), LINE);
        let trigger = crate::i18n::text(rule_trigger(rule));
        s.meta(
            row(202, 22),
            format!("{}   ·   {trigger}", tr("Nom de la règle")),
        );
        name(s, 226, 5444, "Nom de la règle");
    }
    s.fill(row(274, 1), LINE);
    s.title(row(282, 30), "SignalRGB");
    s.meta(
        row(314, 24),
        "Seuls les noms des couches SignalRGB vides sont repris.",
    );
    s.btn(5426, row(342, 36), "Importer les noms de couches")
        .when(
            !cfg!(feature = "studio-lab"),
            "Banc d’essai en lecture seule.",
        );
    s.danger(5424, [x, y + h - 45, w, 36], "Supprimer cette couche")
        .when(d.rules.layers.len() > 1, "Conserve au moins une couche.");
}

pub fn change(d: &mut Desk, id: u32, n: i32) -> Result<(), String> {
    let e = &mut d.rules.draft;
    reject_if(
        d.page != 6 || e.recording().is_some(),
        "Contrôle indisponible.",
    )?;
    match id {
        5405 | 5406 => {
            let field = timing(e)
                .into_iter()
                .find(|f| f.id == id && (f.value.lo..=f.value.hi).contains(&n))
                .ok_or("Valeur invalide.")?;
            (field.write)(e, n);
        }
        5429 | 5432 | 5434 if e.configuring && !d.rules.managing => {
            return details::change(e, id, n);
        }
        5408 if (0..=100).contains(&n) && matches!(e.current().action, Action::Level(_)) => {
            e.current_mut().action = Action::Level(n as u8)
        }
        _ => return Err("Valeur invalide.".into()),
    }
    Ok(())
}

mod controls;
pub(super) use controls::click;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules_details_edit_the_selected_step_only_and_close_without_activation() {
        let mut d = Desk::new();
        d.rules = Automation {
            layers: vec![serde_json::from_str(r#"{"rules":[{"trigger":"Power","value":"DC","action":"Next","enabled":false,"program":{"condition":{"Pass":1},"join":{"And":{"CounterBelow":4}},"counter":{"Set":2},"then":[{"action":"Previous"}]}}]}"#).unwrap()],
            ..Default::default()
        };
        d.page = 6;
        let v = View::default();
        fields::click(null_mut(), &mut d, &v, 565).unwrap();
        let plan = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(plan.control(5427).is_some());
        fields::click(null_mut(), &mut d, &v, 5427).unwrap();
        let page = pages::compose(&d, &v, [MIN_W, MIN_H]);
        for (id, expected) in [(5429, 1), (5432, 4), (5434, 2)] {
            assert_eq!(page.control(id).unwrap().range().unwrap().current, expected);
        }
        assert!(fields::change(&mut d, &v, 5429, 17).is_err());
        assert!(fields::change(&mut d, &v, 5432, 0).is_err());
        assert!(fields::change(&mut d, &v, 5434, 101).is_err());
        fields::change(&mut d, &v, 5432, 8).unwrap();
        fields::change(&mut d, &v, 5434, 7).unwrap();
        fields::click(null_mut(), &mut d, &v, 5442).unwrap();
        let rule = d.rules.draft.rule(Trigger::Power, "DC".into());
        let data = serde_json::to_value(rule).unwrap();
        assert_eq!(data["program"]["join"]["And"]["CounterBelow"], 8);
        assert_eq!(data["program"]["counter"]["Set"], 7);
        assert_eq!(data["program"]["variable"], "C");
        assert!(data["program"]["then"][0].get("counter").is_none());
        fields::click(null_mut(), &mut d, &v, 5435).unwrap();
        assert!(fields::change(&mut d, &v, 5434, 6).is_err());
        assert!(!d.rules.active);
        assert!(!d.rules.selected().unwrap().enabled);
        fields::click(null_mut(), &mut d, &v, 569).unwrap();
        fields::click(null_mut(), &mut d, &v, 5421).unwrap();
        let page = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(page.control(5436).unwrap().enabled);
    }

    #[test]
    fn rules_details_fit_each_language_and_show_variable_choices_without_overlaps() {
        let mut d = Desk::new();
        d.rules = Automation {
            layers: vec![Default::default()],
            ..Default::default()
        };
        d.page = 6;
        d.rules.draft.configuring = true;
        let s = d.rules.draft.current_mut();
        s.condition = Condition::BrightnessBelow(40);
        s.join = Some(Join::Or(Condition::CounterAtLeast(2)));
        s.counter = Some(Counter::Set(5));
        for (code, _) in crate::i18n::LANGUAGES {
            crate::i18n::test_language(code);
            for size in [[MIN_W, MIN_H], [1344, 836]] {
                let page = pages::compose(&d, &View::default(), size);
                for id in [
                    5427, 5428, 5429, 5430, 5431, 5432, 5433, 5434, 5435, 5440, 5441, 5442, 5443,
                ] {
                    let c = page.control(id).unwrap();
                    layout::assert_fits(c, size, page.page);
                    layout::assert_no_overlap(&page, c, size);
                }
                if *code == "en" {
                    assert_eq!(page.control(5427).unwrap().title, "OR");
                    assert_eq!(page.control(5431).unwrap().title, "Counter ≥ 2");
                }
            }
        }
        crate::i18n::test_language("en");
    }
}
