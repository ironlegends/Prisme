//! Declarative layer programs. A program samples the current input once per frame.
//! It cannot request a capture source, a file, a device or an operating system action.
use super::{Tint, layers::Layer, mix};
use crate::engine::{Color, WIDTH};
use serde::{Deserialize, Serialize};

pub const MAX_LINKS: usize = 4;
pub const MAX_KEYS: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Signal {
    Pulse,
    Ramp,
    Triangle,
    Bass,
    Mid,
    Treble,
    Peak,
    Brightness,
    Red,
    Green,
    Blue,
    Timeline,
    Cue,
}
impl Signal {
    pub fn retired(self) -> bool {
        matches!(self, Self::Timeline | Self::Cue)
    }
    pub fn timed(self) -> bool {
        matches!(self, Self::Pulse | Self::Ramp | Self::Triangle)
    }
    pub fn picture(self) -> bool {
        matches!(
            self,
            Self::Brightness | Self::Red | Self::Green | Self::Blue
        )
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Opacity,
    Hue,
    ColorMix,
    Angle,
    RevealX,
    RevealY,
    PositionX,
    PositionY,
}
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Curve {
    #[default]
    Linear,
    Smooth,
    Hold,
}

fn full() -> [u8; 2] {
    [0, 100]
}
fn period() -> u32 {
    4000
}

/// Percent knots, with a transfer range applied after interpolation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub source: Signal,
    pub target: Target,
    #[serde(default = "full")]
    pub range: [u8; 2],
    #[serde(default = "period")]
    pub period_ms: u32,
    #[serde(default)]
    pub phase: u8,
    #[serde(default)]
    pub curve: Curve,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<[u8; 2]>,
}
impl Default for Link {
    fn default() -> Self {
        Self {
            source: Signal::Pulse,
            target: Target::Opacity,
            period_ms: period(),
            range: [12, 100],
            phase: 0,
            curve: Curve::Linear,
            keys: Vec::new(),
        }
    }
}

pub struct Inputs<'a> {
    pub seconds: f32,
    pub levels: Option<&'a [f32; 16]>,
    pub image: [f32; 3],
}
/// Sample a fixed grid over the original graded frame, before any program runs.
pub fn average(frame: &[Color]) -> [f32; 3] {
    let mut total = [0u32; 3];
    let mut count = 0;
    let scale = if frame.len() == crate::engine::FINE_PIXELS {
        2
    } else {
        1
    };
    for band in frame.chunks(WIDTH * scale * scale).skip(4).step_by(8) {
        for line in band.chunks(WIDTH * scale) {
            for cell in line.chunks(scale).skip(4).step_by(8) {
                for pixel in cell {
                    count += 1;
                    for (sum, c) in total.iter_mut().zip(pixel) {
                        *sum += u32::from(*c);
                    }
                }
            }
        }
    }
    total.map(|sum| sum as f32 / (255 * count.max(1)) as f32)
}

impl Link {
    pub fn valid(&self) -> bool {
        (100..=3_600_000).contains(&self.period_ms)
            && self.phase <= 100
            && self.range.iter().all(|&n| n <= 100)
            && (self.keys.is_empty()
                || ((2..=MAX_KEYS).contains(&self.keys.len())
                    && self.keys.first().is_some_and(|p| p[0] == 0)
                    && self.keys.last().is_some_and(|p| p[0] == 100)
                    && self.keys.iter().all(|p| p[1] <= 100)
                    && self.keys.windows(2).all(|p| p[0][0] < p[1][0])))
    }
    pub fn curve_percent(&self, x: f32) -> f32 {
        let x = x.clamp(0., 100.);
        let [[a, b], [c, d]] = self
            .keys
            .windows(2)
            .find(|p| x < f32::from(p[1][0]))
            .map(|p| [p[0], p[1]])
            .or_else(|| self.keys.last().map(|&p| [p, p]))
            .unwrap_or([[0, 0], [100, 100]]);
        let u = ((x - f32::from(a)) / f32::from((c - a).max(1))).clamp(0., 1.);
        let t = match self.curve {
            Curve::Linear => u,
            Curve::Smooth => u * u * (3. - 2. * u),
            Curve::Hold => {
                if u >= 1. {
                    1.
                } else {
                    0.
                }
            }
        };
        (f32::from(b) * (1. - t) + f32::from(d) * t) * 0.01
    }
    pub fn remap(&self, x: f32) -> f32 {
        let y = self.curve_percent(x * 100.);
        let [lo, hi] = self.range.map(|n| f32::from(n) * 0.01);
        (lo + (hi - lo) * y).clamp(0., 1.)
    }
    fn sample(&self, ctx: &Inputs<'_>) -> Option<f32> {
        use Signal::*;
        let raw = match self.source {
            Pulse | Triangle | Ramp => {
                let at = (ctx.seconds * 1000. / self.period_ms as f32
                    + f32::from(self.phase) * 0.01)
                    .rem_euclid(1.);
                match self.source {
                    Pulse => 0.5 - (at * std::f32::consts::TAU).cos() * 0.5,
                    Triangle => 1. - (2. * at - 1.).abs(),
                    _ => at,
                }
            }
            Bass | Mid | Treble | Peak => {
                let bands = ctx.levels?;
                let slice = match self.source {
                    Bass => &bands[..5],
                    Mid => &bands[5..11],
                    Treble => &bands[11..],
                    _ => &bands[..],
                };
                slice
                    .iter()
                    .copied()
                    .filter(|n| n.is_finite())
                    .fold(0., f32::max)
            }
            Brightness => ctx.image[0] * 0.2126 + ctx.image[1] * 0.7152 + ctx.image[2] * 0.0722,
            Red => ctx.image[0],
            Green => ctx.image[1],
            Blue => ctx.image[2],
            // Historical links have no input; keep the existing inactive layer behavior.
            Timeline | Cue => return None,
        };
        Some(self.remap(raw))
    }
    pub fn apply(&self, layer: &mut Layer, ctx: &Inputs<'_>) {
        use Target::*;
        let Some(k) = self.sample(ctx) else {
            // Missing audio and media never fall back to wall time or enable capture.
            layer.opacity = 0;
            return;
        };
        let scaled = |n: u8| (f32::from(n) * k).round() as u8;
        match self.target {
            Opacity => layer.opacity = scaled(layer.opacity),
            Hue => {
                let h = (360. * k).round() as i16;
                let tint = Tint {
                    hue: if h > 180 { h - 360 } else { h },
                    ..Default::default()
                };
                layer.first = tint.correct(layer.first);
                layer.second = tint.correct(layer.second);
            }
            ColorMix => layer.first = mix(layer.first, layer.second, k),
            Angle => layer.angle = (layer.angle + (k * 360.).round() as u16) % 360,
            RevealX | RevealY => {
                let idx = 2 + usize::from(self.target == RevealY);
                let n = scaled(layer.mask[idx]);
                if n == 0 {
                    layer.opacity = 0;
                } else {
                    layer.mask[idx] = n;
                }
            }
            PositionX | PositionY => {
                let idx = usize::from(self.target == PositionY);
                layer.mask[idx] = scaled(100 - layer.mask[idx + 2]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine::PIXELS,
        studio::{Look, Scene},
    };

    #[test]
    fn active_source_required_and_no_cross_source_leak() {
        let mut layer = Layer {
            art: None,
            first: [255; 3],
            opacity: 100,
            ..Default::default()
        };
        layer.links.push(Link {
            source: Signal::Bass,
            range: [0, 100],
            ..Default::default()
        });
        let mut look = Look {
            scene: Scene::Screen,
            layers: vec![layer],
            ..Default::default()
        };
        let mut canvas = vec![[0; 3]; PIXELS];
        let mut bands = [0.; 16];
        bands[0] = 1.;
        look.compose_layers(0., &mut canvas, Some(&bands));
        assert_eq!(canvas[0], [0; 3]);
        look.scene = Scene::Audio;
        look.compose_layers(0., &mut canvas, None);
        assert_eq!(canvas[0], [0; 3]);
        look.compose_layers(0., &mut canvas, Some(&bands));
        assert_eq!(canvas[0], [255; 3]);
        look.layers[0].links[0].source = Signal::Treble;
        canvas.fill([1, 2, 3]);
        look.compose_layers(0., &mut canvas, Some(&bands));
        assert_eq!(canvas[0], [1, 2, 3]);
        assert_eq!(look.scene, Scene::Audio);
    }

    #[test]
    fn transfer_knots_handle_step_edges_and_inversion() {
        let mut link = Link {
            keys: vec![[0, 0], [25, 80], [100, 10]],
            range: [100, 0],
            curve: Curve::Hold,
            ..Default::default()
        };
        assert!(link.valid());
        assert_eq!(link.remap(0.249), 1.);
        assert!((link.remap(0.25) - 0.2).abs() < 0.001);
        assert!((link.remap(1.) - 0.9).abs() < 0.001);
        link.curve = Curve::Smooth;
        assert!((link.remap(0.125) - 0.6).abs() < 0.001);
        link.keys.insert(1, [0, 5]);
        assert!(!link.valid());
        link.keys = vec![[0, 2]];
        assert!(!link.valid());
    }

    #[test]
    fn programs_read_the_base_image_and_are_ordered_within_a_layer() {
        let base = Layer {
            art: None,
            first: [255, 0, 0],
            opacity: 100,
            ..Default::default()
        };
        let link = Link {
            source: Signal::Red,
            range: [0, 100],
            ..Default::default()
        };
        let top = Layer {
            first: [255; 3],
            mask: [0, 0, 50, 100],
            links: vec![
                link.clone(),
                Link {
                    target: Target::PositionX,
                    ..link
                },
            ],
            ..base.clone()
        };
        let look = Look {
            layers: vec![base, top],
            ..Default::default()
        };
        let mut canvas = vec![[0; 3]; PIXELS];
        look.compose_layers(0., &mut canvas, None);
        assert!(canvas.iter().all(|&c| c == [255, 0, 0]));
        canvas.fill([255; 3]);
        look.compose_layers(0., &mut canvas, None);
        assert_eq!(canvas[0], [255, 0, 0]);
        assert_eq!(canvas[WIDTH - 1], [255; 3]);
    }
}
