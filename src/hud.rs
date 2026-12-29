//! Données HUD conservées pour relire les anciens profils, sans moteur.
use crate::engine::{Color, HEIGHT, WIDTH};
use serde::{Deserialize, Serialize};
mod events;
use events::Event;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hud {
    pub zones: [Zone; 3],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Reaction {
    #[default]
    Pulse,
    Solid,
    Border,
    Gauge,
    Ripple,
    Change,
    Spend,
    AlertGauge,
    Silent,
}

impl Reaction {
    fn is_pulse(&self) -> bool {
        *self == Self::Pulse
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zone {
    pub enabled: bool,
    pub rect: [u8; 4],
    pub reference: Color,
    pub tint: Color,
    pub tolerance: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub isolated: bool,
    pub threshold: u8,
    pub below: bool,
    #[serde(default, skip_serializing_if = "Reaction::is_pulse")]
    pub reaction: Reaction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<usize>,
    #[serde(default, skip_serializing_if = "empty_events")]
    pub events: [Event; 3],
}

fn empty_events(events: &[Event; 3]) -> bool {
    *events == [Event::default(); 3]
}

impl Default for Hud {
    fn default() -> Self {
        let preset = |rect, reference, tint, threshold, below| Zone {
            enabled: false,
            rect,
            reference,
            tint,
            tolerance: 40,
            isolated: false,
            threshold,
            below,
            reaction: Reaction::Pulse,
            target: None,
            events: Default::default(),
        };
        Self {
            zones: [
                preset([8, 84, 40, 4], [60, 210, 90], [255, 47, 67], 30, true),
                preset([8, 90, 40, 4], [45, 155, 245], [56, 160, 255], 20, true),
                preset([68, 10, 24, 8], [245, 64, 40], [255, 157, 47], 15, false),
            ],
        }
    }
}
impl Hud {
    pub fn valid(&self) -> bool {
        self.zones.iter().enumerate().all(|(i, zone)| {
            crate::engine::fits_grid(zone.rect, [WIDTH, HEIGHT])
                && (5..=95).contains(&zone.threshold)
                && zone.tolerance <= 100
                && zone.target.is_none_or(|k| k < crate::studio::ZONES.len())
                && zone.events.iter().all(|e| e.valid(i))
        })
    }
}
