//! Fiche d’une étape de macro : condition, valeur et délai.
use super::*;
use crate::i18n::tr;
use crate::rules::{Step, Variable};
use Condition::*;

const CONDITIONS: [Condition; 10] = [
    Always,
    PlaylistOn,
    PlaylistOff,
    BelowHalf,
    AtLeastHalf,
    BrightnessBelow(40),
    BrightnessAtLeast(60),
    CounterBelow(1),
    CounterAtLeast(1),
    Pass(1),
];

pub(super) fn name(c: Condition) -> String {
    match c {
        Always => "Toujours".into(),
        PlaylistOn => "Liste en lecture".into(),
        PlaylistOff => "Liste à l’arrêt".into(),
        BelowHalf => "Intensité < 50 %".into(),
        AtLeastHalf => "Intensité ≥ 50 %".into(),
        BrightnessBelow(n) => format!("{} < {n} %", tr("Intensité")),
        BrightnessAtLeast(n) => format!("{} ≥ {n} %", tr("Intensité")),
        CounterBelow(n) => format!("{} < {n}", tr("Compteur")),
        CounterAtLeast(n) => format!("{} ≥ {n}", tr("Compteur")),
        Pass(n) => format!("{} = {n}", tr("Passage")),
    }
}

fn numeric(c: Condition) -> Option<Value> {
    match c {
        BrightnessBelow(n) | BrightnessAtLeast(n) => Some(Value::new(n.into(), 1, 100, " %")),
        CounterBelow(n) | CounterAtLeast(n) => Some(Value::new(n.into(), 1, 100, "")),
        Pass(n) => Some(Value::new(n.into(), 1, MAX_REPEAT.into(), "")),
        _ => None,
    }
}

fn number_field(s: &mut Sheet, id: u32, mut a: Area, value: Option<Value>) -> Area {
    if let Some(range) = value {
        a[2] -= 96;
        s.number(id + 1, [a[0] + a[2] + 8, a[1], 88, a[3]], "Valeur", range);
    }
    a
}

fn criterion(s: &mut Sheet, id: u32, a: Area, c: Condition) {
    let area = number_field(s, id, a, numeric(c));
    s.combo(id, area, "Condition", name(c));
}

fn join_name(join: Option<Join>) -> &'static str {
    match join {
        None => "Aucune",
        Some(Join::And(_)) => "ET",
        Some(Join::Or(_)) => "OU",
    }
}

fn counter_name(c: Option<Counter>) -> String {
    let label = tr("Compteur");
    match c {
        None => "Aucune".into(),
        Some(Counter::Increment) => format!("{label} + 1"),
        Some(Counter::Decrement) => format!("{label} − 1"),
        Some(Counter::Set(n)) => format!("{label} = {n}"),
        Some(Counter::Brightness) => format!("{label} = {}", tr("Intensité")),
    }
}

pub(super) fn panel(s: &mut Sheet, d: &Desk, a: Area) {
    let [x, y, w, h] = s.inspector(a, 18);
    let row = |n| [x, y + n * ((h - 36) / 10).min(54), w, 36];
    let e = &d.rules.draft;
    let step = e.current();
    s.title(row(0), step_title(e));
    s.meta(row(1), "Condition");
    criterion(s, 5428, row(2), step.condition);
    s.combo(5430, row(3), "Condition", join_name(step.join));
    if let Some(join) = step.join {
        criterion(s, 5431, row(4), join.condition());
    }
    for (i, value) in d.rules.playback.counters.iter().enumerate() {
        let key = ["A", "B", "C", "D"][i];
        s.tab(
            5440 + i as u32,
            parts(row(5), 4, i as i32, 6),
            format!("{key}  {value}"),
            step.variable as usize == i,
        )
        .explain("Compteur");
    }
    let value = match step.counter {
        Some(Counter::Set(n)) => Some(Value::new(n.into(), 0, 100, "")),
        _ => None,
    };
    let a = number_field(s, 5433, row(6), value);
    s.combo(5433, a, "Compteur", counter_name(step.counter));
    s.hint(row(7), "Le compteur revient à zéro à l’arrêt.");
    s.btn(5435, row(10), "Fermer");
}

fn condition_mut(step: &mut Step, secondary: bool) -> Option<&mut Condition> {
    if secondary {
        let (Join::And(c) | Join::Or(c)) = step.join.as_mut()?;
        Some(c)
    } else {
        Some(&mut step.condition)
    }
}

pub(super) fn click(hwnd: HWND, e: &mut Editor, id: u32) {
    if id == 5427 {
        e.configuring = !e.configuring;
        return;
    }
    if !e.configuring && id != 5407 {
        return;
    }
    let step = e.current_mut();
    match id {
        5407 | 5428 | 5431 => {
            let Some(current) = condition_mut(step, id == 5431) else {
                return;
            };
            let options = CONDITIONS.map(|c| {
                if std::mem::discriminant(&c) == std::mem::discriminant(current) {
                    *current
                } else {
                    c
                }
            });
            if let Some(next) = native::choose(hwnd, id, &options, *current, name) {
                *current = next;
                if id == 5407 && numeric(*current).is_some() {
                    e.configuring = true;
                }
            }
        }
        5430 => {
            let c = step.join.map_or(PlaylistOff, Join::condition);
            let choices = [None, Some(Join::And(c)), Some(Join::Or(c))];
            if let Some(next) = native::choose(hwnd, id, &choices, step.join, join_name) {
                step.join = next;
            }
        }
        5433 => {
            let n = if let Some(Counter::Set(n)) = step.counter {
                n
            } else {
                0
            };
            let choices = [
                None,
                Some(Counter::Increment),
                Some(Counter::Decrement),
                Some(Counter::Set(n)),
                Some(Counter::Brightness),
            ];
            if let Some(next) = native::choose(hwnd, id, &choices, step.counter, counter_name) {
                step.counter = next;
            }
        }
        5435 => e.configuring = false,
        5440..=5443 => {
            step.variable =
                [Variable::A, Variable::B, Variable::C, Variable::D][(id - 5440) as usize]
        }
        _ => (),
    }
}

pub(super) fn change(e: &mut Editor, id: u32, n: i32) -> Result<(), String> {
    let invalid = "Valeur invalide.";
    let step = e.current_mut();
    match id {
        5429 | 5432 => {
            let c = condition_mut(step, id == 5432).ok_or(invalid)?;
            let range = numeric(*c).ok_or(invalid)?;
            if !(range.lo..=range.hi).contains(&n) {
                return Err(invalid.into());
            }
            match c {
                BrightnessBelow(v) | BrightnessAtLeast(v) | CounterBelow(v) | CounterAtLeast(v)
                | Pass(v) => *v = n as u8,
                _ => return Err(invalid.into()),
            }
        }
        5434 if matches!(step.counter, Some(Counter::Set(_))) && (0..=100).contains(&n) => {
            step.counter = Some(Counter::Set(n as u8))
        }
        _ => return Err(invalid.into()),
    }
    Ok(())
}
