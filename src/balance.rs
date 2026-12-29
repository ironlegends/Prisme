//! White balance and temporary reference patches on one lighting output.
use crate::engine::{Color, Frame, dim};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Gain and gamma are attenuators. A dimmed or disabled source stays that way.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WhitePoint {
    pub gain: Color,
    pub gamma: u16,
}
impl Default for WhitePoint {
    fn default() -> Self {
        Self {
            gain: [100; 3],
            gamma: 100,
        }
    }
}

impl WhitePoint {
    pub fn valid(self) -> bool {
        self.gain.into_iter().all(|v| v <= 100) && (100..=300).contains(&self.gamma)
    }
    pub fn process(self, pixels: &mut [Color]) {
        if self == Self::default() || !self.valid() {
            return;
        }
        // One table per gamma in use. Skip powf entirely on the neutral path.
        use std::sync::OnceLock;
        static CURVES: [OnceLock<[u8; 256]>; 201] = [const { OnceLock::new() }; 201];
        let lut = CURVES[usize::from(self.gamma - 100)].get_or_init(|| {
            std::array::from_fn(|i| {
                if self.gamma == 100 {
                    i as u8
                } else {
                    ((i as f32 / 255.).powf(f32::from(self.gamma) * 0.01) * 255.).round() as u8
                }
            })
        });
        for pixel in pixels {
            for (value, gain) in pixel.iter_mut().zip(self.gain) {
                *value = ((u16::from(lut[*value as usize]) * u16::from(gain) + 50) / 100) as u8;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pattern {
    Start,
    Red,
    Green,
    Blue,
    White,
    Ramp,
}

impl Pattern {
    pub const ALL: [Self; 6] = [
        Self::Start,
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::White,
        Self::Ramp,
    ];
    fn pixel(self, index: usize, count: usize) -> Color {
        match self {
            Self::Start if index > 0 => [0; 3],
            Self::Start | Self::White => [64; 3],
            Self::Red => [64, 0, 0],
            Self::Green => [0, 64, 0],
            Self::Blue => [0, 0, 64],
            Self::Ramp if count <= 1 => [32; 3],
            Self::Ramp => [(index * 64 / (count - 1)) as u8; 3],
        }
    }
}

/// Transient by construction. A patch cannot be saved, imported or used to open an output.
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    pub key: &'static str,
    pub pattern: Pattern,
    until: Instant,
}
impl Patch {
    pub fn new(key: &'static str, pattern: Pattern, now: Instant) -> Self {
        Self {
            key,
            pattern,
            until: now + Duration::from_secs(4),
        }
    }
    pub fn active(self, now: Instant) -> bool {
        now < self.until
    }
    pub fn draw(self, frame: &mut Frame, pc: u8, govee: u8, level: u8) {
        let Some(zone) = frame.get_mut(self.key) else {
            return;
        };
        let power = if self.key == "govee" { govee } else { pc };
        let duty = ((u16::from(power.min(100)) * u16::from(level.min(100)) + 50) / 100) as u8;
        let count = zone.len();
        for (i, pixel) in zone.iter_mut().enumerate() {
            *pixel = dim(self.pattern.pixel(i, count), duty);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::Look;

    #[test]
    fn legacy_scene_and_unknown_channels_never_change_output() {
        let mut scene: Look = serde_json::from_str("{}").unwrap();
        assert!(scene.valid());
        assert!(
            !serde_json::to_string(&scene)
                .unwrap()
                .contains("\"balance\"")
        );
        let mut pixels = Frame::from([("keyboard".into(), vec![[0, 17, 253]])]);
        let before = pixels.clone();
        scene.tune(&mut pixels);
        assert_eq!(pixels, before);
        scene
            .balance
            .insert("unknown".into(), WhitePoint::default());
        assert!(!scene.valid());
        scene.tune(&mut pixels);
        assert_eq!(pixels, before);
    }

    #[test]
    fn combining_channel_ceiling_and_gamma_honors_black_and_white() {
        let mut scene = Look::default();
        let mut point = WhitePoint {
            gain: [100, 75, 50],
            gamma: 200,
        };
        scene.balance.insert("keyboard".into(), point);
        let mut pixels = Frame::from([
            ("keyboard".into(), vec![[0; 3], [255; 3], [128; 3]]),
            ("pad".into(), vec![[42; 3]]),
        ]);
        assert!(scene.valid());
        scene.tune(&mut pixels);
        assert_eq!(pixels["keyboard"], [[0; 3], [255, 191, 128], [64, 48, 32]]);
        assert_eq!(pixels["pad"], [[42; 3]]);
        for gamma in [0, 99, 301, 65535] {
            point.gamma = gamma;
            assert!(!point.valid());
        }
        point.gamma = 100;
        point.gain[1] = 101;
        assert!(!point.valid());
        scene.balance.insert("keyboard".into(), point);
        assert!(!scene.valid());
    }

    #[test]
    fn temporary_patch_accepts_only_the_selected_zone_and_auto_expires() {
        let now = Instant::now();
        let mut frame = Frame::from([
            ("keyboard".into(), vec![[42; 3]; 3]),
            ("govee".into(), vec![[72; 3]; 2]),
        ]);
        let patch = Patch::new("keyboard", Pattern::Start, now);
        patch.draw(&mut frame, 50, 100, 100);
        assert_eq!(frame["keyboard"], [[32; 3], [0; 3], [0; 3]]);
        assert_eq!(frame["govee"], [[72; 3]; 2]);
        assert!(patch.active(now + Duration::from_millis(3999)));
        assert!(!patch.active(now + Duration::from_secs(4)));
        Patch::new("govee", Pattern::Blue, now).draw(&mut frame, 100, 20, 50);
        assert_eq!(frame["govee"], [[0, 0, 6]; 2]);
        Patch::new("govee", Pattern::White, now).draw(&mut frame, 100, 0, 100);
        assert_eq!(frame["govee"], [[0; 3]; 2]);
        Patch::new("no output", Pattern::Red, now).draw(&mut frame, 100, 100, 100);
        assert_eq!(frame.len(), 2);
    }

    #[test]
    fn gamma_can_only_attenuate_and_is_monotonic_for_every_code() {
        for gamma in [100, 115, 200, 300] {
            let point = WhitePoint {
                gain: [100, 50, 0],
                gamma,
            };
            let mut steps = (0..=255).map(|i| [i; 3]).collect::<Vec<_>>();
            point.process(&mut steps);
            for (i, item) in steps.iter().enumerate() {
                assert!(item[0] <= i as u8 && item[1] <= item[0] && item[2] == 0);
                assert!(i == 0 || item.iter().zip(steps[i - 1]).all(|(&a, b)| a >= b));
            }
        }
    }
}
