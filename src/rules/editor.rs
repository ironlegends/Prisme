//! Le brouillon conserve les actions elles-mêmes, jamais leur position dans un menu.
use super::{Action, Condition, MAX_DELAY, MAX_STEPS, Rule, Step, Trigger, Variable};
use std::time::Instant;

pub const PAD: [Action; 6] = [
    Action::Next,
    Action::Previous,
    Action::Level(20),
    Action::Level(80),
    Action::Scene(1),
    Action::Scene(3),
];

pub struct Editor {
    pub steps: Vec<Step>,
    pub selected: usize,
    pub repeat: u8,
    pub configuring: bool,
    recording: Option<(Vec<Step>, Option<Instant>)>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            steps: vec![Self::fresh()],
            selected: 0,
            repeat: 1,
            configuring: false,
            recording: None,
        }
    }
}

impl Editor {
    fn fresh() -> Step {
        Step {
            action: Action::Next,
            condition: Condition::Always,
            join: None,
            counter: None,
            variable: Variable::A,
            delay_ms: 0,
        }
    }
    pub fn from_rule(rule: &Rule) -> Self {
        Self {
            steps: rule.steps().collect(),
            repeat: rule.program.repeat,
            configuring: false,
            selected: 0,
            recording: None,
        }
    }
    pub fn rule(&self, trigger: Trigger, value: String) -> Rule {
        Rule::sequence(
            trigger,
            value,
            self.repeat,
            self.steps[0],
            self.steps[1..].to_vec(),
            true,
        )
    }
    pub fn current(&self) -> Step {
        self.steps[self.selected]
    }
    pub fn current_mut(&mut self) -> &mut Step {
        &mut self.steps[self.selected]
    }
    pub fn insert(&mut self) -> bool {
        if self.steps.len() == MAX_STEPS {
            return false;
        }
        self.selected += 1;
        self.steps.insert(self.selected, Self::fresh());
        true
    }
    pub fn remove(&mut self) {
        if self.steps.len() > 1 {
            self.steps.remove(self.selected);
            self.selected = self.selected.min(self.steps.len() - 1);
        }
    }
    pub fn move_by(&mut self, delta: isize) -> bool {
        let Some(i) = self
            .selected
            .checked_add_signed(delta)
            .filter(|&i| i < self.steps.len())
        else {
            return false;
        };
        self.steps.swap(self.selected, i);
        self.selected = i;
        true
    }
    pub fn record(&mut self) {
        self.recording = Some((Vec::new(), None));
    }
    pub fn recording(&self) -> Option<&[Step]> {
        self.recording.as_ref().map(|(list, _)| list.as_slice())
    }
    pub fn press(&mut self, foreground: bool, index: usize, now: Instant) -> bool {
        let Some((list, last)) = &mut self.recording else {
            return false;
        };
        let Some(&action) = PAD.get(index) else {
            return false;
        };
        if !foreground || list.len() >= MAX_STEPS {
            return false;
        }
        let delay = last.map_or(0, |t| now.saturating_duration_since(t).as_millis());
        if delay > u128::from(MAX_DELAY) {
            return false;
        }
        list.push(Step {
            action,
            delay_ms: delay as u32,
            ..Self::fresh()
        });
        *last = Some(now);
        true
    }
    pub fn finish(&mut self, keep: bool) {
        if let Some((list, _)) = self.recording.take()
            && keep
            && !list.is_empty()
        {
            self.steps = list;
            self.selected = 0;
            self.repeat = 1;
        }
    }
}
