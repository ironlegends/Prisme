//! Une règle simple garde exactement ses quatre champs historiques.
use super::{Action, Rule, Trigger};
use serde::{Deserialize, Serialize};

pub const MAX_STEPS: usize = 32;
pub const MAX_REPEAT: u8 = 16;
pub const MAX_DELAY: u32 = 60_000;

pub fn valid_label(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.encode_utf16().count() <= 32
        && !name.chars().any(hidden_control)
}

pub(super) fn hidden_control(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub(super) fn label<'de, D: serde::Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    let name = String::deserialize(input)?;
    if valid_label(&name) {
        Ok(name)
    } else {
        Err(serde::de::Error::custom("Invalid layer name"))
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Condition {
    #[default]
    Always,
    PlaylistOn,
    PlaylistOff,
    BelowHalf,
    AtLeastHalf,
    BrightnessBelow(u8),
    BrightnessAtLeast(u8),
    CounterBelow(u8),
    CounterAtLeast(u8),
    Pass(u8),
}

impl Condition {
    fn valid(self, repeat: u8) -> bool {
        match self {
            Self::BrightnessBelow(n)
            | Self::BrightnessAtLeast(n)
            | Self::CounterBelow(n)
            | Self::CounterAtLeast(n) => (1..=100).contains(&n),
            Self::Pass(n) => (1..=repeat).contains(&n),
            _ => true,
        }
    }
    fn matches(self, playlist: bool, brightness: u8, counter: u8, pass: u8) -> bool {
        match self {
            Self::Always => true,
            Self::PlaylistOn => playlist,
            Self::PlaylistOff => !playlist,
            Self::BelowHalf => brightness < 50,
            Self::AtLeastHalf => brightness >= 50,
            Self::BrightnessBelow(n) => brightness < n,
            Self::BrightnessAtLeast(n) => brightness >= n,
            Self::CounterBelow(n) => counter < n,
            Self::CounterAtLeast(n) => counter >= n,
            Self::Pass(n) => pass == n,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Join {
    And(Condition),
    Or(Condition),
}

impl Join {
    pub fn condition(self) -> Condition {
        match self {
            Self::And(c) | Self::Or(c) => c,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Counter {
    Increment,
    Decrement,
    Set(u8),
    Brightness,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Variable {
    #[default]
    A,
    B,
    C,
    D,
}

impl Variable {
    fn is_default(&self) -> bool {
        *self == Self::A
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub action: Action,
    #[serde(default)]
    pub delay_ms: u32,
    #[serde(default)]
    pub condition: Condition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<Join>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<Counter>,
    #[serde(default, skip_serializing_if = "Variable::is_default")]
    pub variable: Variable,
}

impl Step {
    pub(super) fn accepts(self, playlist: bool, brightness: u8, counter: u8, pass: u8) -> bool {
        let check = |c: Condition| c.matches(playlist, brightness, counter, pass);
        match self.join {
            None => check(self.condition),
            Some(Join::And(c)) => check(self.condition) && check(c),
            Some(Join::Or(c)) => check(self.condition) || check(c),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Program {
    pub repeat: u8,
    pub delay_ms: u32,
    pub condition: Condition,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join: Option<Join>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter: Option<Counter>,
    #[serde(skip_serializing_if = "Variable::is_default")]
    pub variable: Variable,
    pub then: Vec<Step>,
}

impl Default for Program {
    fn default() -> Self {
        Self {
            repeat: 1,
            delay_ms: 0,
            condition: Condition::Always,
            join: None,
            counter: None,
            variable: Variable::A,
            then: vec![],
        }
    }
}

impl Program {
    pub fn plain(&self) -> bool {
        *self == Self::default()
    }
}

impl Rule {
    pub(super) fn sequence(
        trigger: Trigger,
        value: String,
        repeat: u8,
        first: Step,
        then: Vec<Step>,
        enabled: bool,
    ) -> Self {
        Self {
            name: String::new(),
            trigger,
            value,
            action: first.action,
            enabled,
            program: Program {
                repeat,
                delay_ms: first.delay_ms,
                condition: first.condition,
                join: first.join,
                counter: first.counter,
                variable: first.variable,
                then,
            },
        }
    }

    pub(crate) fn retired(&self, lib: &crate::studio::Library) -> bool {
        self.steps().any(|step| step.action.retired(lib))
    }

    /// Une seule étape sur l’image de l’écran ou le son suffit : la règle attend alors en entier.
    pub(crate) fn needs_desktop(&self, lib: &crate::studio::Library) -> bool {
        self.steps().any(|step| match step.action {
            Action::Scene(i) => crate::studio::SCENES
                .get(i)
                .is_some_and(|s| s.uses_screen()),
            Action::Saved(i) => lib.profile(i).is_some_and(|p| p.look.scene.uses_screen()),
            Action::Media(_) => true,
            _ => false,
        })
    }

    pub fn profiles_available(&self, lib: &crate::studio::Library) -> bool {
        self.steps().all(|s| match s.action {
            Action::Saved(slot) => lib.automatic(slot).is_some(),
            _ => true,
        })
    }

    pub fn steps(&self) -> impl Iterator<Item = Step> + '_ {
        std::iter::once(Step {
            action: self.action,
            delay_ms: self.program.delay_ms,
            condition: self.program.condition,
            join: self.program.join,
            counter: self.program.counter,
            variable: self.program.variable,
        })
        .chain(self.program.then.iter().copied())
    }

    pub(super) fn valid_program(&self) -> bool {
        let n = self.program.then.len() + 1;
        let repeat = self.program.repeat;
        if !(1..=MAX_REPEAT).contains(&repeat) || n > MAX_STEPS || n * usize::from(repeat) > 256 {
            return false;
        }
        let mut total = 0;
        for (i, step) in self.steps().enumerate() {
            let ok = match step.action {
                Action::Scene(index) => crate::studio::SCENES
                    .get(index)
                    .is_some_and(|s| !s.needs_consent()),
                Action::Level(level) => level <= 100,
                Action::Media(key) => {
                    self.trigger == Trigger::Shortcut && key <= 3 && self.program.plain()
                }
                Action::Pause => i + 1 == n && repeat == 1,
                _ => true,
            };
            if !ok
                || step.delay_ms > MAX_DELAY
                || !step.condition.valid(repeat)
                || step.join.is_some_and(|j| !j.condition().valid(repeat))
                || matches!(step.counter, Some(Counter::Set(101..)))
            {
                return false;
            }
            total += step.delay_ms;
        }
        total * u32::from(repeat) <= 600_000
    }
}
