//! Couleurs d’une scène : calcul d’un point, calques, vignettes et égaliseur.
use super::*;

impl Look {
    pub fn with_scene(&self, scene: Scene) -> Self {
        Self {
            scene,
            ..self.clone()
        }
    }

    pub fn pair(&self, first: Color, second: Color) -> [Color; 2] {
        if [self.first, self.second] == PALETTES[0].1 {
            [first, second]
        } else {
            [self.first, self.second]
        }
    }

    pub fn colors(&self) -> [Color; 2] {
        let [a, b] = match self.scene {
            Scene::Art(style) => style.palette(),
            Scene::Ocean => [[4, 12, 91], [16, 235, 226]],
            Scene::Flame => [[246, 46, 10], [255, 219, 94]],
            Scene::Aurora => [[23, 244, 183], [123, 39, 250]],
            Scene::Heat => [[22, 135, 250], [255, 50, 38]],
            _ => [self.first, self.second],
        };
        self.pair(a, b)
    }

    pub fn heat(&self, temp: f32) -> Color {
        let [a, b] = self.pair([22, 135, 250], [255, 50, 38]);
        mix(
            a,
            b,
            (temp - f32::from(self.cold)) / f32::from(self.hot - self.cold),
        )
    }

    pub(crate) fn has_visible_layers(&self) -> bool {
        self.overlay.is_some() && self.opacity != 0
            || self.layers.iter().any(layers::Layer::visible)
    }

    #[cfg(test)]
    pub fn overlay(&self, seconds: f32, canvas: &mut [Color]) {
        self.compose_layers(seconds, canvas, None);
    }

    pub fn compose_layers(&self, seconds: f32, canvas: &mut [Color], levels: Option<&[f32; 16]>) {
        let read_image = self
            .layers
            .iter()
            .any(|l| l.visible() && l.links.iter().any(|p| p.source.picture()));
        let inputs = modulation::Inputs {
            seconds,
            levels: if self.scene == Scene::Audio {
                levels
            } else {
                None
            },
            image: if read_image {
                modulation::average(canvas)
            } else {
                [0.; 3]
            },
        };
        if self.overlay.is_some() {
            layers::Layer {
                links: Vec::new(),
                enabled: true,
                art: self.overlay,
                first: self.first,
                second: self.second,
                speed: self.speed,
                angle: 0,
                mask: [0, 0, 100, 100],
                opacity: self.opacity,
                blend_mode: self.blend_mode,
            }
            .draw(seconds, canvas, self.vertical);
        }
        for layer in &self.layers {
            layer.draw_program(&inputs, canvas);
        }
    }

    fn draw_phase(&self, seconds: f32) -> f32 {
        if self.scene.animates() {
            seconds * self.speed as f32 / 50.
        } else {
            0.
        }
    }

    fn uniform_pixel(&self, t: f32) -> Option<Color> {
        match self.scene {
            Scene::Solid => Some(self.first),
            Scene::Breathe => Some(mix(
                [0; 3],
                mix(self.first, self.second, 0.5 + 0.5 * (t * 0.71).sin()),
                0.58 + 0.42 * (t * 1.35).sin(),
            )),
            _ => None,
        }
    }

    fn grid_pixel(&self, t: f32, x: usize, y: usize) -> Color {
        self.shade(
            x as f32 / (WIDTH - 1) as f32,
            y as f32 / (HEIGHT - 1) as f32,
            t,
        )
    }

    pub fn draw(&self, seconds: f32, out: &mut [Color]) {
        let t = self.draw_phase(seconds);
        if let Some(color) = self.uniform_pixel(t) {
            out.fill(color);
            return;
        }
        for (i, rgb) in out.iter_mut().enumerate() {
            *rgb = self.grid_pixel(t, i % WIDTH, i / WIDTH);
        }
    }

    #[cfg(feature = "mobile-trust-router")]
    pub(crate) fn draw_public_thumbnail(&self, seconds: f32) -> [Color; 12 * 6] {
        debug_assert!(crate::local_api::public_scene(self.scene));
        let t = self.draw_phase(seconds);
        if let Some(color) = self.uniform_pixel(t) {
            return [color; 12 * 6];
        }
        std::array::from_fn(|i| {
            self.grid_pixel(t, i % 12 * (WIDTH - 1) / 11, i / 12 * (HEIGHT - 1) / 5)
        })
    }

    /// Vignette animée du téléphone. Une source privée ne donne que l’illustration du moteur.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn illustrate(&self, seconds: f32, w: usize, h: usize, out: &mut Vec<u8>) {
        let t = if self.scene == Scene::Audio {
            seconds
        } else {
            self.draw_phase(seconds)
        };
        let uniform = self.uniform_pixel(t);
        let at = |i: usize, n: usize| i as f32 / (n.max(2) - 1) as f32;
        for y in 0..h {
            for x in 0..w {
                out.extend(uniform.unwrap_or_else(|| self.shade(at(x, w), at(y, h), t)));
            }
        }
    }

    #[cfg(feature = "mobile-studio-remote")]
    pub(crate) fn default_cover(scene: Scene) -> Self {
        Self {
            scene,
            ..Default::default()
        }
    }

    pub(crate) fn cover_pixel(&self, x: f32, y: f32) -> Color {
        if self.scene == Scene::Breathe {
            let phase = (x + (y - 0.5).powi(2) * 0.24) * TAU;
            let tint = mix(self.first, self.second, 0.5 - 0.5 * phase.cos());
            mix([0; 3], tint, 0.58 + 0.42 * (phase * 2.).cos())
        } else {
            self.shade(x, y, 1.7)
        }
    }

    pub fn shade(&self, x: f32, y: f32, t: f32) -> Color {
        let [x, y] = if self.vertical { [y, x] } else { [x, y] };
        let blend = |v: f32| mix(self.first, self.second, v);
        let pulse = |a: f32| 0.5 + 0.5 * a.sin();
        let rainbow = |phase: f32| {
            if [self.first, self.second] == PALETTES[0].1 {
                wheel(phase)
            } else {
                blend(pulse(phase * TAU))
            }
        };
        let light = |c, k| mix([2, 4, 13], c, k);
        let dist = ((x - 0.5).powi(2) * 1.6 + (y - 0.5).powi(2)).sqrt();
        match self.scene {
            Scene::Solid => self.first,
            Scene::Breathe => light(self.first, 0.58 + 0.42 * (t * 1.35).sin()),
            Scene::Art(art) => {
                let [a, b] = self.colors();
                art.color(x, y, t, a, b)
            }
            Scene::Spectrum => rainbow(x + t * 0.105),
            Scene::Gradient => blend(x * 0.8 + y * 0.2),
            Scene::Neon => light(
                rainbow(0.68 + 0.24 * (t * 0.85 + x * 2.3 + y).sin()),
                0.85 + 0.15 * (x * 4. + t).cos(),
            ),
            Scene::Sweep => blend(pulse((x * 1.1 - t * 0.23) * TAU)),
            Scene::Aurora => {
                let a = 0.45 + 0.17 * (x * 5. + t * 0.72).sin() + 0.06 * (x * 11. - t * 0.8).cos();
                let k = (1. - (a - y).abs() * 1.75).max(0.);
                let streaks = 0.84
                    + 0.09 * (19. * x + t + y * 3.).sin()
                    + 0.07 * (54. * x - y * 4. - t).cos();
                let [blue, violet] = self.pair([23, 244, 183], [123, 39, 250]);
                light(
                    mix(blue, violet, pulse(x * 4.3 + t * 0.55 + y * 1.8)),
                    streaks * k * k + 0.085,
                )
            }
            Scene::Ocean => {
                let u = 0.47
                    + 0.23 * (x * 4.8 + t).sin()
                    + 0.16 * (y * 6. + t * 0.6).cos()
                    + 0.14 * (x * 7. - y * 5. + t).sin();
                let [a, b] = self.pair([4, 12, 91], [16, 235, 226]);
                mix(a, b, u)
            }
            Scene::Flame => {
                let a = 0.15
                    + 0.78 * y
                    + 0.17 * (8. * x + t + 2. * y).cos()
                    + 0.12 * (18. * x - 4. * y + t * 1.8).sin();
                let [low, high] = self.pair([246, 46, 10], [255, 219, 94]);
                if a < 0.7 {
                    mix([18, 1, 24], low, a / 0.7)
                } else {
                    mix(low, high, (a - 0.7) * 2.5)
                }
            }
            Scene::Prism => light(
                rainbow(0.53 + dist * 0.8 + t * 0.06),
                0.27 + 0.73 * pulse(19. * dist - 1.65 * t),
            ),
            Scene::Stars => {
                let (u, v) = (x * 19., y * 12.);
                let seed = (u.floor() * 117.3 + v.floor() * 41.9).sin() * 4831.1;
                let dx = u.fract() - 0.5 - 0.27 * seed.cos();
                let dy = v.fract() - 0.5 - 0.31 * seed.sin();
                let halo = (1. - (dx * dx + dy * dy) * 7.).max(0.);
                let point = pulse(seed * 3.1 + t * 1.5).powi(4) * halo * halo;
                mix([7, 10, 36], blend(pulse(seed)), point)
            }
            // Vignettes. Ces sources ne sont ouvertes que par le moteur.
            Scene::Audio => {
                self.audio_color(x, y, pulse((x * 16.).floor() * 2.17 + t) * 0.83 + 0.1)
            }
            Scene::Heat => mix([33, 181, 239], [252, 82, 53], x),
            Scene::Camera | Scene::Game | Scene::Timeline => [0; 3],
            Scene::Screen => light(
                blend(x * 0.68 + y * 0.32),
                0.25 + 0.75 * pulse(5. * x + 3. * y),
            ),
        }
    }

    fn audio_color(&self, x: f32, y: f32, level: f32) -> Color {
        let z = match self.visual % 6 {
            0 => 1. - y,
            1 => (y - 0.5).abs() * 2.,
            2 => y,
            3 => ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() * 1.45,
            4 => ((x * TAU).sin() * 0.14 + 0.5 - y).abs() * 1.5,
            _ => 0.,
        };
        let bar = if self.visual % 6 == 5 {
            level
        } else {
            ((level - z) * 35. + 0.5).clamp(0., 1.) * (level * 30.).min(1.)
        };
        let col = match self.visual / 6 {
            0 => mix(self.first, self.second, z * 0.7 + x * 0.3),
            1 => wheel(x * 0.82 + z * 0.14),
            2 => mix([255, 50, 42], [255, 208, 60], x * 0.45 + z * 0.55),
            _ => mix([20, 134, 241], [52, 241, 169], x),
        };
        mix([0; 3], col, bar)
    }

    pub fn equalizer(&self, mut levels: [f32; 16], out: &mut [Color]) {
        for (i, n) in levels.iter_mut().enumerate() {
            let gain = self.audio_gains[match i {
                0..=4 => 0,
                5..=10 => 1,
                _ => 2,
            }];
            *n *= f32::from(gain) / 100.;
        }
        for (i, pixel) in out.iter_mut().enumerate() {
            let x = (i % WIDTH) as f32 / WIDTH as f32;
            let y = (i / WIDTH) as f32 / HEIGHT as f32;
            let [x, y] = if self.vertical { [y, x] } else { [x, y] };
            let f = x * 15.;
            let n = (f as usize).min(15);
            let l = levels[n] + (levels[(n + 1).min(15)] - levels[n]) * f.fract();
            *pixel = self.audio_color(
                x,
                y,
                (l * (0.5 + f32::from(self.speed) * 0.02)).clamp(0., 1.),
            );
        }
    }
}
