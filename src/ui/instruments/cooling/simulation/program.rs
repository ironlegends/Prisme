//! Réglages propres à Prisme. Les valeurs d’un profil V289 ne sont jamais réécrites.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Shape {
    #[default]
    Graph,
    Linear,
    Trigger,
    Flat,
    Auto,
}
impl Shape {
    pub fn title(self) -> &'static str {
        match self {
            Self::Graph => "Courbe à points",
            Self::Linear => "Linéaire",
            Self::Trigger => "Déclencheur",
            Self::Flat => "Vitesse fixe",
            Self::Auto => "Auto",
        }
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Wave {
    #[default]
    Step,
    Ramp,
    Pulse,
    History,
}
impl Wave {
    pub const ALL: [Self; 4] = [Self::Step, Self::Ramp, Self::Pulse, Self::History];
    pub fn title(self) -> &'static str {
        match self {
            Self::Step => "Palier",
            Self::Ramp => "Rampe",
            Self::Pulse => "Pic thermique",
            Self::History => "Historique",
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Program {
    pub shape: Shape,
    pub idle: i32,
    pub load: i32,
    pub low: i32,
    pub high: i32,
    pub flat: i32,
    pub step: i32,
    pub band: i32,
    pub interval: i32,
    pub rpm: bool,
    pub low_rpm: i32,
    pub high_rpm: i32,
    pub flat_rpm: i32,
    pub wave: Wave,
    pub window: i32,
    pub offset: i32,
    pub proportional: bool,
    pub sync_offset: i32,
    pub sync_proportional: bool,
}
impl Default for Program {
    fn default() -> Self {
        Self {
            shape: Shape::Graph,
            idle: 35,
            load: 75,
            low: 25,
            high: 90,
            flat: 50,
            step: 5,
            band: 5,
            interval: 2,
            rpm: false,
            low_rpm: 600,
            high_rpm: 1600,
            flat_rpm: 1000,
            wave: Wave::Step,
            window: 1,
            offset: 0,
            proportional: false,
            sync_offset: 0,
            sync_proportional: false,
        }
    }
}

impl Program {
    pub fn valid(self) -> bool {
        (0..self.load).contains(&self.idle)
            && self.load <= 120
            && (0..=self.high).contains(&self.low)
            && self.high <= 100
            && (0..=100).contains(&self.flat)
            && (1..=100).contains(&self.step)
            && (0..=30).contains(&self.band)
            && (1..=60).contains(&self.interval)
            && (0..=self.high_rpm).contains(&self.low_rpm)
            && self.high_rpm <= 30_000
            && (0..=30_000).contains(&self.flat_rpm)
            && (1..=90).contains(&self.window)
            && (-100..=100).contains(&self.offset)
            && (-100..=100).contains(&self.sync_offset)
    }

    pub fn bounds(self) -> [i32; 2] {
        if self.rpm {
            [self.low_rpm, self.high_rpm]
        } else {
            [self.low, self.high]
        }
    }

    pub fn linear(self, temp: i32, high: i32) -> i32 {
        let [low, _] = self.bounds();
        let width = self.load - self.idle;
        low + ((high - low) * (temp - self.idle).clamp(0, width) + width / 2) / width
    }

    pub fn input(self, initial: i32, final_temp: i32, second: i32, seconds: i32) -> i32 {
        let (elapsed, span) = match self.wave {
            Wave::Step | Wave::History => return final_temp,
            Wave::Ramp => (second, seconds),
            Wave::Pulse if second <= (seconds + 1) / 2 => (second, (seconds + 1) / 2),
            Wave::Pulse => (seconds - second, seconds / 2),
        };
        let sum = initial * (span - elapsed) + final_temp * elapsed;
        (sum + sum.signum() * (span / 2)) / span
    }
}

pub(super) fn shifted(value: i32, offset: i32, proportional: bool) -> i32 {
    if proportional {
        (value * (100 + offset) + 50 * value.signum()) / 100
    } else {
        value + offset
    }
}

/// Approximation déterministe du mode Auto. Les deux zones et les délais
/// sont explicites. Ce modèle ne prédit pas la température future du PC.
pub(super) struct Adaptive {
    command: i32,
    last_temp: i32,
    elapsed: i32,
    direction: i32,
    anchor: i32,
}
impl Adaptive {
    pub fn new(command: i32, last_temp: i32) -> Self {
        Self {
            command,
            last_temp,
            elapsed: 0,
            direction: 0,
            anchor: command,
        }
    }

    pub fn next(&mut self, cfg: Program, temp: i32) -> i32 {
        let [low, high] = cfg.bounds();
        let floor = (cfg.load - cfg.band).max(cfg.idle + 1);
        let direction = if temp < floor {
            self.command = Program { load: floor, ..cfg }.linear(temp, self.anchor);
            0
        } else if temp > cfg.load || temp > self.last_temp {
            1
        } else if temp < self.last_temp {
            -1
        } else {
            0
        };
        if direction != self.direction || direction == 0 {
            self.elapsed = 0;
        }
        if direction != 0 {
            self.elapsed += 1;
            let divisor = if direction == -1 { 2 } else { 1 };
            if self.elapsed >= cfg.interval * divisor {
                let step = if cfg.rpm {
                    ((high - low) * cfg.step + 50) / 100
                } else {
                    cfg.step
                };
                self.command = (self.command + direction * ((step + divisor - 1) / divisor).max(1))
                    .clamp(low, high);
                self.elapsed = 0;
            }
        }
        self.direction = direction;
        self.last_temp = temp;
        self.command
    }
}
