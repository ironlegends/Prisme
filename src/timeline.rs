//! Schéma des pistes historiques, lu sans planification ni rendu.
use crate::engine::Color;
use serde::{Deserialize, Serialize};

const MIN_MS: u32 = 100;
const MAX_MS: u32 = 3_600_000;
const MAX_CUES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Transition {
    Hold,
    Linear,
    Smooth,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub ms: u32,
    pub colors: [Color; 2],
    pub transition: Transition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timeline {
    pub cues: Vec<Cue>,
    pub looping: bool,
}

impl Timeline {
    pub fn valid(&self) -> bool {
        (2..=MAX_CUES).contains(&self.cues.len())
            && self
                .cues
                .iter()
                .all(|cue| (MIN_MS..=MAX_MS).contains(&cue.ms))
    }
}
