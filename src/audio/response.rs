//! Réponse de l’éclairage uniquement. Ce module ne connaît aucun périphérique.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    Mix,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Response {
    pub gate: u8,
    pub attack_ms: u16,
    pub release_ms: u16,
    pub channel: Channel,
}
impl Response {
    pub fn neutral(&self) -> bool {
        *self == Self::default()
    }
    pub fn valid(&self) -> bool {
        self.gate <= 50 && self.attack_ms <= 500 && self.release_ms <= 2000
    }
}

#[derive(Default)]
pub struct Envelope {
    levels: [f32; 16],
}
impl Envelope {
    pub fn process(&mut self, response: Response, input: [f32; 16], dt: f32) -> [f32; 16] {
        if !dt.is_finite() || dt < 0. || !response.valid() {
            self.levels.fill(0.);
            return self.levels;
        }
        let gate = f32::from(response.gate) / 100.;
        // Une constante de temps en millisecondes donne le même résultat
        // pour des trames espacées différemment. Zéro conserve le suivi direct.
        let factor = |ms: u16| {
            if ms == 0 {
                1.
            } else {
                -(-1000. * dt / f32::from(ms)).exp_m1()
            }
        };
        let attack = factor(response.attack_ms);
        let release = factor(response.release_ms);
        for (level, raw) in self.levels.iter_mut().zip(input) {
            let target = if raw.is_finite() && raw > gate {
                raw.min(1.)
            } else {
                0.
            };
            let k = if target > *level { attack } else { release };
            *level = if k == 1. {
                target
            } else {
                *level + (target - *level) * k
            };
        }
        self.levels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_response_gate_and_rise_and_fall_times_are_per_band_and_frame_rate_independent() {
        let response = Response {
            gate: 10,
            attack_ms: 100,
            release_ms: 500,
            ..Default::default()
        };
        let mut input = [0.05; 16];
        input[8] = 1.;
        for frames in [1, 2, 6, 24] {
            let mut envelope = Envelope::default();
            for _ in 0..frames {
                envelope.process(response, input, 0.1 / frames as f32);
            }
            assert_eq!(envelope.levels[7], 0.);
            assert!((envelope.levels[8] - 0.63212).abs() < 0.0001);
            for _ in 0..frames {
                envelope.process(response, [0.; 16], 0.5 / frames as f32);
            }
            assert!((envelope.levels[8] - 0.23254).abs() < 0.0001);
        }
    }
    #[test]
    fn audio_neutral_response_preserves_levels_and_rejects_nonfinite_input() {
        let mut env = Envelope::default();
        let input = std::array::from_fn(|i| i as f32 / 15.);
        assert_eq!(env.process(Response::default(), input, 0.016), input);
        assert_eq!(
            env.process(Response::default(), [f32::NAN; 16], 0.016),
            [0.; 16]
        );
        assert_eq!(env.process(Response::default(), input, f32::NAN), [0.; 16]);
    }
}
