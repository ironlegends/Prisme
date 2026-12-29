//! Calques de la toile, du fond vers le premier plan.
use super::{
    mix,
    modulation::{Inputs, Link, MAX_LINKS},
};
use crate::{
    art::Art,
    engine::{Color, HEIGHT, WIDTH},
};
use serde::{Deserialize, Serialize};

pub const MAX_LAYERS: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub enabled: bool,
    pub art: Option<Art>,
    pub first: Color,
    pub second: Color,
    pub speed: u8,
    pub angle: u16,
    /// Gauche, haut, largeur et hauteur en pourcentage de la toile.
    pub mask: [u8; 4],
    pub blend_mode: u8,
    pub opacity: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

impl Default for Layer {
    fn default() -> Self {
        let art = Art::Plasma;
        let [first, second] = art.palette();
        Self {
            enabled: true,
            art: Some(art),
            first,
            second,
            speed: 50,
            angle: 0,
            mask: [0, 0, 100, 100],
            blend_mode: 0,
            opacity: 50,
            links: Vec::new(),
        }
    }
}

impl Layer {
    pub(crate) fn valid(&self) -> bool {
        self.speed <= 100
            && self.angle < 360
            && self.blend_mode <= 3
            && self.opacity <= 100
            && self.links.len() <= MAX_LINKS
            && self.links.iter().all(Link::valid)
            && crate::engine::fits_grid(self.mask, [100, 100])
    }

    pub(crate) fn visible(&self) -> bool {
        self.enabled && self.opacity != 0
    }

    pub(crate) fn animates(&self) -> bool {
        self.visible()
            && ((self.art.is_some() && self.speed != 0)
                || self.links.iter().any(|p| p.source.timed()))
    }

    pub(super) fn draw_program(&self, ctx: &Inputs<'_>, canvas: &mut [Color]) {
        if !self.visible() {
            return;
        }
        if self.links.is_empty() {
            return self.draw(ctx.seconds, canvas, false);
        }
        let mut frame = Self {
            links: Vec::new(),
            ..*self
        };
        for link in &self.links {
            link.apply(&mut frame, ctx);
            if frame.opacity == 0 {
                return;
            }
        }
        frame.draw(ctx.seconds, canvas, false);
    }

    pub(super) fn draw(&self, seconds: f32, canvas: &mut [Color], transpose: bool) {
        if !self.visible() {
            return;
        }
        if canvas.len() == crate::engine::FINE_PIXELS {
            self.draw_grid::<2>(seconds, canvas, transpose);
        } else {
            self.draw_grid::<1>(seconds, canvas, transpose);
        }
    }
    fn draw_grid<const SCALE: usize>(&self, seconds: f32, canvas: &mut [Color], transpose: bool) {
        // Evaluate each effect once on its native grid. Blend it into each
        // underlying sample without averaging away fine screen detail.
        let [left, top, width, height] = self.mask.map(usize::from);
        let x0 = left * WIDTH / 100;
        let x1 = (left + width) * WIDTH / 100;
        let y0 = top * HEIGHT / 100;
        let y1 = (top + height) * HEIGHT / 100;
        let t = seconds * f32::from(self.speed) / 50.;
        let alpha = f32::from(self.opacity) / 100.;
        let (sin, cos) = f32::from(self.angle).to_radians().sin_cos();
        let aspect = WIDTH as f32 / HEIGHT as f32;
        for (row, band) in canvas
            .chunks_exact_mut(WIDTH * SCALE * SCALE)
            .enumerate()
            .take(y1)
            .skip(y0)
        {
            let y = row as f32 / (HEIGHT - 1) as f32;
            for col in x0..x1 {
                let src = if let Some(art) = self.art {
                    let x = col as f32 / (WIDTH - 1) as f32;
                    let (x, y) = if transpose {
                        // Le profil 0.2 échange les axes sans rotation.
                        (y, x)
                    } else if self.angle == 0 {
                        (x, y)
                    } else {
                        // Rotation autour du centre de la toile, masque fixe.
                        let (u, v) = ((x - 0.5) * aspect, y - 0.5);
                        (0.5 + (u * cos + v * sin) / aspect, 0.5 + v * cos - u * sin)
                    };
                    art.color(x, y, t, self.first, self.second)
                } else {
                    self.first
                };
                for line in band.chunks_exact_mut(WIDTH * SCALE) {
                    for dst in &mut line[col * SCALE..(col + 1) * SCALE] {
                        let fused = std::array::from_fn(|j| {
                            let (a, b) = (u16::from(dst[j]), u16::from(src[j]));
                            match self.blend_mode {
                                1 => (a + b).min(255) as u8,
                                2 => (a * b / 255) as u8,
                                3 => (255 - (255 - a) * (255 - b) / 255) as u8,
                                _ => src[j],
                            }
                        });
                        *dst = mix(*dst, fused, alpha);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        engine::{PIXELS, WIDTH},
        studio::{Look, Saved},
    };
    use serde_json::{Value, json};

    fn decode(layers: Value) -> Result<Saved, String> {
        Saved::decode(
            &serde_json::to_vec(&json!({
                "name": "Concert", "look": {"layers": layers}
            }))
            .unwrap(),
        )
    }

    fn solid() -> Value {
        json!({
            "enabled": true, "art": null, "first": [200, 100, 0], "second": [2, 4, 7],
            "speed": 50, "angle": 0, "mask": [0, 0, 100, 100],
            "blend_mode": 0, "opacity": 100
        })
    }

    #[test]
    fn imports_up_to_eight_layers_and_rejects_invalid_fields_even_when_disabled() {
        let saved = decode(json!(vec![solid(); 8])).unwrap();
        let bytes = serde_json::to_vec(&saved).unwrap();
        assert_eq!(Saved::decode(&bytes).unwrap().look, saved.look);
        assert!(decode(json!(vec![solid(); 9])).is_err());
        for (key, bad) in [
            ("mask", json!([0, 0, 0, 1])),
            ("mask", json!([1, 0, 1, 0])),
            ("mask", json!([99, 0, 2, 1])),
            ("mask", json!([0, 255, 1, 255])),
            ("speed", json!(101)),
            ("angle", json!(360)),
            ("opacity", json!(101)),
            ("blend_mode", json!(4)),
            ("art", json!("Camera")),
            ("first", json!([256, 3, 5])),
            ("script", json!("invalid")),
        ] {
            let mut value = solid();
            value["enabled"] = json!(false);
            value[key] = bad;
            assert!(decode(json!([value])).is_err(), "{value}");
        }
        assert!(decode(json!([{}])).is_err());
    }

    #[test]
    fn hd_masks_and_blends_match_the_four_independent_standard_images() {
        let mut combined = vec![[0; 3]; 4 * PIXELS];
        let mut planes = [
            vec![[112, 104, 97]; PIXELS],
            vec![[9, 2, 7]; PIXELS],
            vec![[32, 64, 198]; PIXELS],
            vec![[213, 99, 75]; PIXELS],
        ];
        let at = |i: usize, offset: usize| {
            (i / WIDTH) * 4 * WIDTH + (i % WIDTH) * 2 + (offset / 2) * 2 * WIDTH + offset % 2
        };
        for (offset, plane) in planes.iter().enumerate() {
            for (i, c) in plane.iter().enumerate() {
                combined[at(i, offset)] = *c;
            }
        }
        for blend_mode in 0..4 {
            let layer = Layer {
                angle: 15,
                mask: [13, 7, 87, 93],
                opacity: 61,
                blend_mode,
                ..Default::default()
            };
            layer.draw(1.2, &mut combined, blend_mode % 2 == 0);
            for (offset, plane) in planes.iter_mut().enumerate() {
                layer.draw(1.2, plane, blend_mode % 2 == 0);
                for (i, c) in plane.iter().enumerate() {
                    assert_eq!(combined[at(i, offset)], *c);
                }
            }
        }
    }
    #[test]
    fn programs_change_rendered_pixels_without_changing_the_saved_layer() {
        let mut v = solid();
        v["links"] = json!([{"source":"Ramp","target":"Opacity","period_ms":2000}]);
        let saved = decode(json!([v])).unwrap();
        let look = saved.look;
        let orig = look.clone();
        assert!(look.layers[0].animates());
        assert_eq!(render(&look, 0.)[0], [100, 200, 255]);
        assert_eq!(
            render(&look, 1.)[0],
            mix([100, 200, 255], [200, 100, 0], 0.5)
        );
        assert_eq!(render(&look, 2.)[0], [100, 200, 255]);
        assert_eq!(orig, look);
    }

    #[test]
    fn inactive_and_unavailable_bindings_are_validated_too() {
        for invalid in [
            json!({"source":"Bass","target":"Opacity","range":[101,10]}),
            json!({"source":"Ramp","target":"Hue","period_ms":99}),
            json!({"source":"Ramp","target":"Hue","keys":[[80,5],[70,20]]}),
            json!({"source":"Cue","target":"RevealX","keys":[[0,0],[5,101],[100,100]]}),
            json!({"source":"Brightness","target":"Opacity","run":"no"}),
            json!({"source":"Camera","target":"Opacity"}),
            json!({"source":"Bass","target":"SelectDevice"}),
        ] {
            let mut v = solid();
            v["enabled"] = json!(false);
            v["links"] = json!([invalid]);
            assert!(decode(json!([v])).is_err());
        }
    }

    fn render(look: &Look, seconds: f32) -> Vec<Color> {
        let mut image = vec![[100, 200, 255]; PIXELS];
        look.overlay(seconds, &mut image);
        image
    }

    #[test]
    fn solid_blends_then_applies_opacity_and_skips_invisible_layers() {
        let mut look = decode(json!([solid()])).unwrap().look;
        for (mode, expected) in [[200, 100, 0], [255; 3], [78, 78, 0], [222, 222, 255]]
            .into_iter()
            .enumerate()
        {
            look.layers[0].blend_mode = mode as u8;
            assert_eq!(render(&look, 0.)[0], expected);
        }
        look.layers[0].blend_mode = 1;
        look.layers[0].opacity = 50;
        assert_eq!(render(&look, 0.)[0], [178, 228, 255]);
        look.layers[0].opacity = 0;
        assert_eq!(render(&look, 0.)[0], [100, 200, 255]);
        look.layers[0].opacity = 100;
        look.layers[0].enabled = false;
        assert_eq!(render(&look, 0.)[0], [100, 200, 255]);
    }

    #[test]
    fn mask_covers_bottom_right_edge_and_reordering_changes_only_overlap() {
        let mut look = decode(json!([solid(), solid()])).unwrap().look;
        look.layers[1].first = [0, 7, 2];
        look.layers[1].mask = [50, 99, 50, 1];
        let image = render(&look, 0.);
        assert!(
            image[..PIXELS - WIDTH / 2]
                .iter()
                .all(|&p| p == [200, 100, 0])
        );
        assert!(image[PIXELS - WIDTH / 2..].iter().all(|&p| p == [0, 7, 2]));
        look.layers.swap(0, 1);
        assert!(render(&look, 0.).iter().all(|&p| p == [200, 100, 0]));
    }

    #[test]
    fn old_profile_preserves_legacy_overlay_below_new_layers() {
        let saved = Saved::decode(
            br#"{"name":"Soir","look":{"overlay":"Dna","opacity":100,"vertical":true}}"#,
        )
        .unwrap();
        let mut look = saved.look;
        assert!(look.layers.is_empty());
        assert!(serde_json::to_value(&look).unwrap().get("layers").is_none());
        let old = render(&look, 1.);
        assert_eq!(
            old[WIDTH - 1],
            Art::Dna.color(0., 1., 1., look.first, look.second)
        );
        look.layers.push(Layer {
            art: None,
            opacity: 100,
            first: [42; 3],
            mask: [0, 0, 100, 1],
            ..Layer::default()
        });
        let new = render(&look, 1.);
        assert_eq!(new[WIDTH - 1], [42; 3]);
        assert_eq!(new[WIDTH..], old[WIDTH..]);
    }

    #[test]
    fn pattern_uses_its_own_palette_speed_and_rotation() {
        let mut look = decode(json!([solid()])).unwrap().look;
        look.speed = 0;
        look.layers[0].art = Some(Art::Bands);
        look.layers[0].speed = 25;
        let original = render(&look, 2.);
        let expected = Art::Bands.color(1., 0., 1., [200, 100, 0], [2, 4, 7]);
        assert_eq!(original[WIDTH - 1], expected);
        assert_ne!(original, render(&look, 0.));
        look.layers[0].angle = 180;
        assert_eq!(render(&look, 2.)[PIXELS - WIDTH], expected);
        look.layers[0].speed = 0;
        assert_eq!(render(&look, 0.), render(&look, 2.));
    }
}
