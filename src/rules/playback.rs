//! File coopérative du timer Win32. Aucune attente bloquante ni tâche en arrière-plan.
use super::{Action, Counter, Rule, Step};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

struct Run {
    id: usize,
    steps: Vec<Step>,
    left: u8,
    pass: u8,
    current: usize,
    due: Instant,
    lasting: bool,
}

#[derive(Default)]
pub struct Playback {
    pending: VecDeque<Run>,
    pub counters: [u8; 4],
    epoch: Option<u64>,
}

impl Playback {
    pub fn running(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Règle en cours, étape suivante, nombre d’étapes et passages restants.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn progress(&self) -> Option<(usize, usize, usize, u8)> {
        let run = self.pending.front()?;
        Some((run.id, run.current, run.steps.len(), run.left))
    }

    pub fn stop(&mut self) {
        self.pending.clear();
        self.counters = [0; 4];
    }

    /// Cette règle n’utilise que les lumières : elle continue PC verrouillé ou écran éteint.
    pub fn outlast(&mut self, id: usize) {
        if let Some(run) = self.pending.iter_mut().find(|run| run.id == id) {
            run.lasting = true;
        }
    }

    /// Abandonner les règles qui se servent de l’écran ou du son. Les compteurs restent à celles qui continuent.
    pub fn sleep(&mut self) {
        self.pending.retain(|run| run.lasting);
    }

    fn sync_epoch(&mut self) {
        let current = crate::desktop::output_epoch();
        if self.epoch != Some(current) {
            self.sleep();
            self.epoch = Some(current);
        }
    }

    pub fn start(&mut self, active: bool, id: usize, rule: &Rule, now: Instant) -> bool {
        self.sync_epoch();
        if !active
            || !rule.enabled
            || !rule.valid()
            || self.pending.len() >= 32
            || self.pending.iter().any(|r| r.id == id)
        {
            return false;
        }
        self.pending.push_back(Run {
            id,
            steps: rule.steps().collect(),
            left: rule.program.repeat,
            pass: 1,
            current: 0,
            due: now + Duration::from_millis(rule.program.delay_ms.into()),
            lasting: false,
        });
        true
    }

    // Un seul pas par battement pour laisser l’interface traiter « Arrêter ».
    // Même après une longue suspension on ne rattrape pas les délais en rafale.
    pub fn take(&mut self, now: Instant, playlist: bool, brightness: u8) -> Option<Action> {
        self.sync_epoch();
        let index = self.pending.iter().position(|run| run.due <= now)?;
        let mut run = self.pending.remove(index)?;
        let step = run.steps[run.current];
        let counter = &mut self.counters[step.variable as usize];
        let matches = step.accepts(playlist, brightness, *counter, run.pass);
        if matches {
            *counter = match step.counter {
                Some(Counter::Increment) => counter.saturating_add(1).min(100),
                Some(Counter::Decrement) => counter.saturating_sub(1),
                Some(Counter::Set(n)) => n,
                Some(Counter::Brightness) => brightness.min(100),
                None => *counter,
            };
        }
        run.current += 1;
        if run.current == run.steps.len() {
            run.current = 0;
            run.left -= 1;
            run.pass += 1;
        }
        if matches && step.action == Action::Pause {
            self.stop();
        } else if run.left > 0 {
            run.due = now + Duration::from_millis(run.steps[run.current].delay_ms.into());
            self.pending.push_back(run);
        }
        matches.then_some(step.action)
    }
}

#[cfg(test)]
#[test]
fn after_a_lock_during_a_modal_dialog_only_a_light_rule_resumes() {
    let mut p = Playback::default();
    let rule: Rule = serde_json::from_str(
        r#"{"trigger":"Clock","value":"18:30","enabled":true,"action":"Next"}"#,
    )
    .unwrap();
    let now = Instant::now();
    assert!(p.start(true, 0, &rule, now));
    p.epoch = Some(crate::desktop::output_epoch().wrapping_sub(1));
    p.counters = [1, 2, 3, 4];
    assert_eq!(p.take(now, false, 40), None);
    assert!(!p.running());
    assert!(p.start(true, 0, &rule, now));
    p.outlast(0);
    p.epoch = Some(crate::desktop::output_epoch().wrapping_sub(1));
    assert_eq!(p.take(now, false, 40), Some(Action::Next));
    // « Luminosité d’avant » reste connue au réveil.
    assert_eq!(p.counters, [1, 2, 3, 4]);
}
