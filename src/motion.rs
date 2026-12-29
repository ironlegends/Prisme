//! Effets sur les variations locales de l’écran.
use crate::engine::{Color, HEIGHT, PIXELS, WIDTH};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Off,
    Halo,
    Traces,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Motion {
    pub mode: Mode,
    pub sensitivity: u8,
    #[serde(skip_serializing_if = "normal_radius")]
    pub radius: u8,
    #[serde(skip_serializing_if = "normal_fade")]
    pub fade_ms: u16,
    pub first: Color,
    pub second: Color,
}

fn normal_radius(n: &u8) -> bool {
    *n == 100
}
fn normal_fade(n: &u16) -> bool {
    *n == 240
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            sensitivity: 55,
            radius: 100,
            fade_ms: 240,
            first: [35, 230, 255],
            second: [133, 55, 255],
        }
    }
}

impl Motion {
    pub fn valid(&self) -> bool {
        self.sensitivity <= 100
            && (50..=200).contains(&self.radius)
            && (50..=1000).contains(&self.fade_ms)
    }
}

const BLOCK: usize = 4;
const COLS: usize = WIDTH / BLOCK;
const CELLS: usize = COLS * (HEIGHT / BLOCK);

#[derive(Default)]
pub struct Tracker {
    previous: Vec<Color>,
    last: f32,
    center: [f32; 2],
    energy: f32,
    trail: Vec<f32>,
}

impl Tracker {
    pub fn fading(&self) -> bool {
        self.energy >= 0.001
    }

    /// Remplace la source par la lumière. La première image sert de référence.
    pub fn render(&mut self, motion: &Motion, rate: u32, pixels: &mut [Color], seconds: f32) {
        if motion.mode == Mode::Off {
            *self = Self::default();
            return;
        }
        if pixels.len() != PIXELS || !seconds.is_finite() || !motion.valid() {
            *self = Self::default();
            pixels.fill([0; 3]);
            return;
        }
        let dt = seconds - self.last;
        self.last = seconds;
        let current = downsample(pixels);
        pixels.fill([0; 3]);
        // L’interface autorise 1 i/s. Tolérer une période normale avec sa gigue.
        let gap = 0.75_f32.max(1.5 / rate.max(1) as f32);
        if self.previous.is_empty() || !(0.0..=gap).contains(&dt) {
            self.previous = current.to_vec();
            self.energy = 0.;
            self.trail.clear();
            return;
        }

        let movement = detect(&self.previous, &current, motion.sensitivity);
        self.previous.copy_from_slice(&current);
        let decay = (-dt / (f32::from(motion.fade_ms) / 1000.)).exp();
        self.energy *= decay;
        if let Some((target, strength)) = movement {
            let gain = if self.energy < 0.02 {
                1.
            } else {
                1. - (-dt / 0.055).exp()
            };
            for (pos, dest) in self.center.iter_mut().zip(target) {
                *pos += (dest - *pos) * gain;
            }
            self.energy = self.energy.max(strength);
        }
        if self.energy < 0.001 {
            self.trail.clear();
            return;
        }
        let traces = motion.mode == Mode::Traces;
        if traces {
            self.trail.resize(PIXELS, 0.);
        } else {
            self.trail.clear();
        }
        let radius = if traces { 24. } else { 58. } * f32::from(motion.radius) / 100.;
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let dx = (i % WIDTH) as f32 - self.center[0];
            let dy = (i / WIDTH) as f32 - self.center[1];
            let falloff = (1. - (dx * dx + dy * dy) / (radius * radius)).max(0.);
            let mut light = self.energy * falloff * falloff;
            if traces {
                light = light.max(self.trail[i] * decay);
                self.trail[i] = light;
            }
            if light > 0. {
                *pixel = std::array::from_fn(|c| {
                    let hot = f32::from(motion.first[c]);
                    let cool = f32::from(motion.second[c]);
                    ((cool + (hot - cool) * light) * light).round() as u8
                });
            }
        }
    }
}

// Seules les moyennes RVB des blocs persistent entre deux images.
fn downsample(pixels: &[Color]) -> [Color; CELLS] {
    std::array::from_fn(|i| {
        let start = (i / COLS * WIDTH + i % COLS) * BLOCK;
        let mut sums = [0u16; 3];
        for y in 0..BLOCK {
            let row = start + y * WIDTH;
            for color in &pixels[row..row + BLOCK] {
                for (sum, value) in sums.iter_mut().zip(color) {
                    *sum += u16::from(*value);
                }
            }
        }
        sums.map(|v| (v / (BLOCK * BLOCK) as u16) as u8)
    })
}

fn detect(
    previous: &[Color],
    current: &[Color; CELLS],
    sensitivity: u8,
) -> Option<([f32; 2], f32)> {
    // La médiane par canal retire les changements globaux d’exposition ou de balance des blancs.
    let shift: [i16; 3] = std::array::from_fn(|c| {
        let mut diffs: [i16; CELLS] =
            std::array::from_fn(|i| i16::from(current[i][c]) - i16::from(previous[i][c]));
        *diffs.select_nth_unstable(CELLS / 2).1
    });
    // Les variations globales de gain ne sont pas des déplacements.
    let gain: [f32; 3] = std::array::from_fn(|c| {
        if shift[c] == 0 {
            return 1.;
        }
        let mut ratios: [f32; CELLS] =
            std::array::from_fn(|i| f32::from(current[i][c]) / f32::from(previous[i][c].max(1)));
        *ratios.select_nth_unstable_by(CELLS / 2, f32::total_cmp).1
    });
    let threshold = 36. - 0.30 * f32::from(sensitivity);
    let mut mass = 0.;
    let mut changed = 0;
    let mut x = 0.;
    let mut y = 0.;
    for (i, (before, after)) in previous.iter().zip(current).enumerate() {
        let mut peak = 0.0_f32;
        for c in 0..3 {
            let old = f32::from(before[c]);
            let new = f32::from(after[c]);
            let offset_error = (new - old - f32::from(shift[c])).abs();
            let gain_error = (new - (old * gain[c]).min(255.)).abs();
            peak = peak.max(offset_error.min(gain_error));
        }
        let weight = peak - threshold;
        if weight > 0. {
            changed += 1;
            mass += weight;
            x += weight * (i % COLS) as f32;
            y += weight * (i / COLS) as f32;
        }
    }
    // Ignorer les pixels isolés et les coupes franches de la scène.
    if !(3..=CELLS / 2).contains(&changed) {
        return None;
    }
    let center = [x, y].map(|v| (v / mass + 0.5) * BLOCK as f32 - 0.5);
    Some((center, (mass / 3200.).sqrt().min(1.)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(x: usize, value: u8) -> Vec<Color> {
        let mut frame = vec![[20; 3]; PIXELS];
        for row in frame
            .as_chunks_mut::<WIDTH>()
            .0
            .iter_mut()
            .skip(40)
            .take(20)
        {
            row[x..x + 20].fill([value; 3]);
        }
        frame
    }

    fn brightness(frame: &[Color]) -> u8 {
        *frame.iter().flatten().max().unwrap()
    }

    // Le pic reste mesurable même si le halo est tronqué par le bord de la toile.
    fn center_x(frame: &[Color]) -> f32 {
        let peak = brightness(frame);
        let xs: Vec<_> = frame
            .iter()
            .enumerate()
            .filter(|(_, color)| color[2] == peak)
            .map(|(i, _)| i % WIDTH)
            .collect();
        xs.iter().sum::<usize>() as f32 / xs.len() as f32
    }

    #[test]
    fn global_gain_does_not_light_up_stationary_objects() {
        let motion = Motion {
            mode: Mode::Halo,
            ..Motion::default()
        };
        let mut tracker = Tracker::default();
        tracker.render(&motion, 20, &mut scene(32, 100), 0.);
        let mut frame = scene(32, 100);
        for color in &mut frame {
            *color = color.map(|v| v * 2);
        }
        tracker.render(&motion, 20, &mut frame, 0.03);
        assert_eq!(brightness(&frame), 0);
    }
    #[test]
    fn motion_radius_and_fade_change_only_spread_and_persistence() {
        for mode in ["halo", "traces"] {
            let sample = |radius: u8, fade_ms: u16| {
                let motion: Motion = serde_json::from_value(
                    serde_json::json!({"mode":mode,"radius":radius,"fade_ms":fade_ms}),
                )
                .unwrap();
                assert!(motion.valid());
                let mut tracker = Tracker::default();
                tracker.render(&motion, 20, &mut scene(0, 20), 0.);
                let mut active = scene(56, 240);
                tracker.render(&motion, 20, &mut active, 0.05);
                let mut still = scene(56, 240);
                tracker.render(&motion, 20, &mut still, 0.35);
                (
                    active.iter().filter(|&&c| c != [0; 3]).count(),
                    brightness(&still),
                )
            };
            let narrow = sample(50, 80);
            let wide = sample(180, 80);
            let long = sample(50, 800);
            assert!(wide.0 > narrow.0 * 2);
            assert_eq!(long.0, narrow.0);
            assert!(long.1 > narrow.1);
        }
        for bad in [
            r#"{"radius":49}"#,
            r#"{"radius":201}"#,
            r#"{"fade_ms":49}"#,
            r#"{"fade_ms":1001}"#,
        ] {
            assert!(!serde_json::from_str::<Motion>(bad).unwrap().valid());
        }
        let old: Motion = serde_json::from_str("{}").unwrap();
        let data = serde_json::to_value(old).unwrap();
        assert!(data.get("radius").is_none() && data.get("fade_ms").is_none());
    }

    #[test]
    fn settings_are_opt_in_and_strict() {
        let motion: Motion = serde_json::from_str("{}").unwrap();
        assert_eq!(motion.mode, Mode::Off);
        assert!(motion.valid());
        assert!(serde_json::from_str::<Motion>(r#"{"device":0}"#).is_err());
        assert!(serde_json::from_str::<Motion>(r#"{"mode":"webcam"}"#).is_err());
        assert!(
            !Motion {
                sensitivity: 101,
                ..motion
            }
            .valid()
        );
        let mut frame = scene(0, 190);
        Tracker::default().render(&motion, 20, &mut frame, 0.);
        assert_eq!(frame, scene(0, 190));
    }

    #[test]
    fn first_frame_noise_and_global_exposure_are_dark() {
        for mode in [Mode::Halo, Mode::Traces] {
            let motion = Motion {
                mode,
                sensitivity: 100,
                ..Motion::default()
            };
            let mut tracker = Tracker::default();
            for step in 0..4 {
                let mut frame = scene(26, 100);
                for (i, color) in frame.iter_mut().enumerate() {
                    let shift = [0, 80, 80, 0][step];
                    let noise = if step == 2 { (i % 5) as u8 } else { 0 };
                    *color = color.map(|v| v + shift + noise);
                }
                tracker.render(&motion, 20, &mut frame, step as f32 * 0.03);
                assert_eq!(brightness(&frame), 0);
            }
        }
    }

    #[test]
    fn halo_reacts_on_next_frame_follows_and_fades() {
        let motion = Motion {
            mode: Mode::Halo,
            ..Motion::default()
        };
        let mut tracker = Tracker::default();
        tracker.render(&motion, 20, &mut scene(0, 20), 0.);
        let mut first = scene(14, 240);
        tracker.render(&motion, 20, &mut first, 0.03);
        assert!(brightness(&first) > 150);
        assert!((20.0..28.0).contains(&center_x(&first)));
        let mut moving = scene(44, 240);
        tracker.render(&motion, 20, &mut moving, 0.06);
        assert!((24.0..39.0).contains(&center_x(&moving)));
        for i in 1..=8 {
            moving = scene(44 + i * 10, 240);
            tracker.render(&motion, 20, &mut moving, 0.06 + i as f32 * 0.04);
        }
        assert!(center_x(&moving) > 100.);
        let mut still = scene(124, 240);
        tracker.render(&motion, 20, &mut still, 0.55);
        assert!((1..brightness(&moving)).contains(&brightness(&still)));
        for t in [1.1, 1.7, 2.3] {
            still = scene(124, 240);
            tracker.render(&motion, 20, &mut still, t);
        }
        assert_eq!(brightness(&still), 0);
    }

    #[test]
    fn traces_keep_old_light_and_use_the_selected_palette() {
        let motion = Motion {
            mode: Mode::Traces,
            first: [255, 0, 0],
            second: [0, 255, 0],
            ..Motion::default()
        };
        let mut tracker = Tracker::default();
        tracker.render(&motion, 20, &mut scene(0, 20), 0.);
        for (i, x) in [10, 55, 105, 130].into_iter().enumerate() {
            let mut frame = scene(x, 255);
            tracker.render(&motion, 20, &mut frame, (i + 1) as f32 * 0.08);
            if i == 3 {
                assert!(frame[50 * WIDTH + 20][1] > 10);
                assert!(
                    frame[50 * WIDTH + 105..51 * WIDTH]
                        .iter()
                        .any(|c| c[0] > 100)
                );
                assert!(frame.iter().all(|c| c[2] == 0));
            }
        }
        let mut frame = scene(130, 255);
        tracker.render(&motion, 20, &mut frame, 3.);
        assert_eq!(brightness(&frame), 0);
    }

    #[test]
    fn sensitivity_and_contrast_change_the_light() {
        let peak = |sensitivity, value| {
            let motion = Motion {
                mode: Mode::Halo,
                sensitivity,
                ..Motion::default()
            };
            let mut tracker = Tracker::default();
            tracker.render(&motion, 20, &mut scene(0, 20), 0.);
            let mut frame = scene(20, value);
            tracker.render(&motion, 20, &mut frame, 0.03);
            brightness(&frame)
        };
        assert_eq!(peak(0, 40), 0);
        assert!(peak(100, 40) > 0);
        assert!(peak(100, 40) < peak(100, 230));
    }

    #[test]
    fn invalid_input_and_pauses_discard_stale_motion() {
        let motion = Motion {
            mode: Mode::Halo,
            ..Motion::default()
        };
        let mut tracker = Tracker::default();
        for (length, time) in [(10, 0.04), (PIXELS, f32::NAN), (PIXELS, -0.1), (PIXELS, 4.)] {
            tracker.render(&motion, 20, &mut scene(0, 20), 0.);
            tracker.render(&motion, 20, &mut scene(20, 200), 0.03);
            let mut frame = scene(25, 230);
            tracker.render(&motion, 20, &mut frame[..length], time);
            assert_eq!(brightness(&frame[..length]), 0);
        }
    }
}
