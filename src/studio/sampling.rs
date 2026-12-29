//! Color sampling preferences. These fields never select any lighting output.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Quality {
    #[default]
    Standard,
    Fine,
    Adaptive,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Route {
    /// None follows the player, including future source changes.
    pub display: Option<u32>,
    pub delay_ms: u16,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plan {
    /// Only set on a copy en route to the capture worker. Never stored in a scene.
    #[serde(skip)]
    pub permission: Option<(u64, u16)>,
    pub quality: Quality,
    pub hdr: bool,
    pub routes: BTreeMap<String, Route>,
}

impl Plan {
    pub fn allowed(&self, display: u32, epoch: u64) -> bool {
        self.permission
            .is_some_and(|(e, mask)| e == epoch && display < 16 && mask & (1 << display) != 0)
    }
    pub fn neutral(&self) -> bool {
        self.quality == Quality::Standard && !self.hdr && self.routes.is_empty()
    }
    pub fn valid(&self) -> bool {
        self.routes.iter().all(|(key, route)| {
            super::member(key) && route.display.is_none_or(|n| n < 16) && route.delay_ms <= 500
        }) && self
            .routes
            .values()
            .filter_map(|r| r.display)
            .collect::<BTreeSet<_>>()
            .len()
            <= 3
    }
}
