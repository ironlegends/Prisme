//! Schéma inerte de l’ancien format des événements de jeu.
use crate::engine::Color;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    Off,
    Drop,
    Rise,
    CrossBelow,
    CrossAbove,
    Low,
    High,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Flash,
    Heartbeat,
    Border,
    Wave,
    Sweep,
    Rise,
    Fall,
    Converge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gate {
    None,
    Visible(usize),
    Low(usize),
    High(usize),
}
impl Gate {
    fn valid(self, channel: usize) -> bool {
        match self {
            Self::None => true,
            Self::Visible(i) | Self::Low(i) | Self::High(i) => i < 3 && i != channel,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Meter,
    Canvas,
    Device(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Event {
    pub trigger: Trigger,
    pub gate: Gate,
    pub gate_level: u8,
    pub level: u8,
    pub confirm_ms: u16,
    pub duration_ms: u16,
    pub color: Color,
    pub effect: Effect,
    pub strength: u8,
    pub priority: u8,
    pub target: Target,
}
impl Default for Event {
    fn default() -> Self {
        Self {
            trigger: Trigger::Off,
            gate: Gate::None,
            gate_level: 25,
            level: 25,
            confirm_ms: 100,
            duration_ms: 900,
            color: [255, 100, 48],
            effect: Effect::Flash,
            strength: 85,
            priority: 5,
            target: Target::Meter,
        }
    }
}
impl Event {
    pub(super) fn valid(&self, channel: usize) -> bool {
        (1..=99).contains(&self.level)
            && (2..=99).contains(&self.gate_level)
            && !(matches!(self.trigger, Trigger::Low | Trigger::CrossBelow) && self.level == 1)
            && (50..=1000).contains(&self.confirm_ms)
            && (100..=5000).contains(&self.duration_ms)
            && (1..=100).contains(&self.strength)
            && (1..=9).contains(&self.priority)
            && self.gate.valid(channel)
            && !matches!(self.target,Target::Device(i) if i >= crate::studio::ZONES.len())
    }
}
