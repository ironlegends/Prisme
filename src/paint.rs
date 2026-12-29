//! Édition des couleurs sur les points adressables de chaque sortie.
use crate::{
    balance::WhitePoint,
    engine::{Color, Frame, dim},
    hardware, studio, usb,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Paint {
    zones: BTreeMap<String, Layer>,
}
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Layer {
    pixels: BTreeMap<usize, Color>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    trims: BTreeMap<usize, WhitePoint>,
    reversed: bool,
    off: bool,
    order: usize,
}
pub const ORDERS: [&str; 6] = ["RGB", "RBG", "GRB", "GBR", "BRG", "BGR"];

/// Nombre de points du flux, indépendamment de la surface du canevas.
pub fn count(key: &str) -> usize {
    match key {
        "ram89" | "ram91" | "govee" => 10,
        "gpu" => 4,
        _ => hardware::MODELS
            .iter()
            .find_map(|&(device, _)| {
                hardware::keys(device)
                    .iter()
                    .position(|&k| k == key)
                    .map(|channel| usb::points(device, channel).len())
            })
            .unwrap_or(0),
    }
}

/// Centres normalisés, dans l’ordre des points échantillonnés par le moteur.
pub fn keyboard_positions() -> Vec<[f32; 2]> {
    let keyboard = usb::Device::Keyboard;
    let [w, h] = usb::size(keyboard, 0).map(f32::from);
    usb::points(keyboard, 0)
        .into_iter()
        .map(|[x, y]| [(f32::from(x) + 0.5) / w, (f32::from(y) + 0.5) / h])
        .collect()
}

// Le profil sauvegardé peut viser une autre lampe que celle associée aujourd’hui.
pub fn limit(key: &str) -> usize {
    if key == "govee" {
        crate::govee::MAX_SEGMENTS
    } else {
        count(key)
    }
}

impl Paint {
    pub fn valid(&self) -> bool {
        self.zones.iter().all(|(key, layer)| {
            let n = limit(key);
            n > 0
                && layer.order < ORDERS.len()
                && layer.pixels.keys().all(|&i| i < n)
                && layer.trims.iter().all(|(&i, p)| i < n && p.valid())
        })
    }

    fn edit(&mut self, key: &str, update: impl FnOnce(&mut Layer, usize)) {
        let n = limit(key);
        if n == 0 {
            return;
        }
        let layer = self.zones.entry(key.into()).or_default();
        update(layer, n);
        if *layer == Layer::default() {
            self.reset(key);
        }
    }

    pub fn edited(&self, key: &str, n: usize) -> usize {
        self.zones.get(key).map_or(0, |layer| {
            layer.pixels.range(..n).count()
                + layer
                    .trims
                    .range(..n)
                    .filter(|(i, _)| !layer.pixels.contains_key(i))
                    .count()
        })
    }

    pub fn color(&self, key: &str, i: usize) -> Option<Color> {
        self.zones.get(key)?.pixels.get(&i).copied()
    }

    pub fn set(&mut self, key: &str, i: usize, color: Option<Color>) {
        self.edit(key, |layer, n| {
            if i >= n {
                return;
            }
            if let Some(rgb) = color {
                layer.pixels.insert(i, rgb);
            } else {
                layer.pixels.remove(&i);
            }
        });
    }

    pub fn fill(&mut self, key: &str, points: usize, color: Option<Color>) {
        self.edit(key, |layer, n| {
            let n = points.min(n);
            layer.pixels.clear();
            if let Some(rgb) = color {
                layer.pixels.extend((0..n).map(|i| (i, rgb)));
            }
        });
    }

    pub fn gradient(&mut self, key: &str, points: usize, first: Color, second: Color) {
        self.edit(key, |layer, n| {
            let n = points.clamp(1, n);
            let span = (n - 1).max(1) as f32;
            layer.pixels = (0..n)
                .map(|i| (i, studio::mix(first, second, i as f32 / span)))
                .collect();
        });
    }

    pub fn trim(&self, key: &str, i: usize) -> WhitePoint {
        self.zones
            .get(key)
            .and_then(|layer| layer.trims.get(&i))
            .copied()
            .unwrap_or_default()
    }
    pub fn set_trim(&mut self, key: &str, i: usize, point: WhitePoint) {
        self.edit(key, |layer, n| {
            if i < n && point.valid() {
                if point == WhitePoint::default() {
                    layer.trims.remove(&i);
                } else {
                    layer.trims.insert(i, point);
                }
            }
        });
    }
    pub fn reset(&mut self, key: &str) {
        self.zones.remove(key);
    }
    pub fn reversed(&self, key: &str) -> bool {
        self.zones.get(key).is_some_and(|layer| layer.reversed)
    }
    pub fn set_reversed(&mut self, key: &str, value: bool) {
        self.edit(key, |layer, _| layer.reversed = value);
    }
    pub fn off(&self, key: &str) -> bool {
        self.zones.get(key).is_some_and(|layer| layer.off)
    }
    pub fn set_off(&mut self, key: &str, value: bool) {
        self.edit(key, |layer, _| layer.off = value);
    }
    pub fn order(&self, key: &str) -> usize {
        self.zones.get(key).map_or(0, |layer| layer.order)
    }
    pub fn set_order(&mut self, key: &str, order: usize) {
        if order < ORDERS.len() {
            self.edit(key, |layer, _| layer.order = order);
        }
    }

    /// Les échantillons sont déjà atténués par Layout. Seule la peinture
    /// reçoit ici les deux niveaux de luminosité, avec le même arrondi.
    pub fn apply(&self, frame: &mut Frame, pc: u8, govee: u8, level: u8) {
        for (key, layer) in &self.zones {
            let Some(pixels) = frame.get_mut(key) else {
                continue;
            };
            if layer.off {
                pixels.fill([0; 3]);
                continue;
            }
            let power = if key == "govee" { govee } else { pc };
            let brightness =
                ((u16::from(power.min(100)) * u16::from(level.min(100)) + 50) / 100) as u8;
            for (&i, &color) in &layer.pixels {
                if let Some(pixel) = pixels.get_mut(i) {
                    *pixel = dim(color, brightness);
                }
            }
        }
    }

    /// L’ordre de câblage s’applique après la correction de teinte en RVB.
    pub fn map_outputs(&self, frame: &mut Frame) {
        for (key, layer) in &self.zones {
            if layer.off || (!layer.reversed && layer.order == 0 && layer.trims.is_empty()) {
                continue;
            }
            let Some(pixels) = frame.get_mut(key) else {
                continue;
            };
            for (&i, point) in &layer.trims {
                if let Some(pixel) = pixels.get_mut(i) {
                    point.process(std::slice::from_mut(pixel));
                }
            }
            if layer.reversed {
                pixels.reverse();
            }
            if layer.order != 0 {
                for pixel in pixels {
                    let [r, g, b] = *pixel;
                    *pixel = match layer.order {
                        1 => [r, b, g],
                        2 => [g, r, b],
                        3 => [g, b, r],
                        4 => [b, r, g],
                        5 => [b, g, r],
                        _ => [r, g, b],
                    };
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_follow_output_points_including_keyboard_gaps() {
        let sizes = [
            112, 1, 15, 40, 40, 40, 40, 40, 40, 40, 40, 40, 1, 10, 10, 4, 10,
        ];
        for ((key, _), n) in studio::ZONES.into_iter().zip(sizes) {
            assert_eq!(count(key), n, "{key}");
            let n = limit(key);
            let mut p = Paint::default();
            p.set(key, n - 1, Some([1, 2, 3]));
            p.set(key, n, Some([4, 5, 6]));
            assert_eq!(p.color(key, n - 1), Some([1, 2, 3]));
            assert_eq!(p.color(key, n), None);
            assert!(p.valid());
        }
        let positions = keyboard_positions();
        assert_eq!(positions.len(), 112);
        assert_eq!(positions[2], [3.5 / 23., 0.5 / 6.]);
        assert_eq!(positions[102], [8.5 / 23., 5.5 / 6.]);
    }
    #[test]
    fn edited_count_unites_trimmed_and_painted_leds_without_duplicates() {
        let mut p = Paint::default();
        let custom = WhitePoint {
            gain: [75, 80, 90],
            gamma: 200,
        };
        p.set_trim("gpu", 1, custom);
        assert_eq!(p.edited("gpu", 4), 1);
        p.set("gpu", 1, Some([1, 2, 3]));
        p.set("gpu", 0, Some([0; 3]));
        assert_eq!(p.edited("gpu", 4), 2);
        p.set("gpu", 1, None);
        assert_eq!(p.edited("gpu", 4), 2);
        p.set_trim("gpu", 1, Default::default());
        assert_eq!(p.edited("gpu", 4), 1);
        assert_eq!(p.edited("keyboard", 112), 0);
    }
    #[test]
    fn a_led_trim_follows_its_sample_through_wiring_and_does_not_lift_black() {
        let mut p = Paint::default();
        let attenuate = crate::balance::WhitePoint {
            gain: [50, 100, 0],
            gamma: 100,
        };
        p.set_trim("gpu", 0, attenuate);
        p.set_trim("gpu", 4, attenuate);
        assert_eq!(p.trim("gpu", 4), Default::default());
        p.set_order("gpu", 2);
        p.set_reversed("gpu", true);
        let mut f = Frame::from([("gpu".into(), vec![[100, 60, 90]; 4])]);
        p.map_outputs(&mut f);
        assert_eq!(f["gpu"][3], [60, 50, 0]);
        assert_eq!(f["gpu"][2], [60, 100, 90]);
        let bytes = serde_json::to_vec(&p).unwrap();
        let loaded = serde_json::from_slice::<Paint>(&bytes).unwrap();
        assert!(loaded.valid());
        assert_eq!(loaded.trim("gpu", 0), attenuate);
        f.get_mut("gpu").unwrap().fill([0; 3]);
        loaded.map_outputs(&mut f);
        assert_eq!(f["gpu"], [[0; 3]; 4]);
        p.set_order("gpu", 0);
        p.set_reversed("gpu", false);
        p.set_trim("gpu", 0, Default::default());
        assert_eq!(p, Paint::default());
    }
    #[test]
    fn invalid_or_unknown_led_trims_fail_validation() {
        for (key, i, gain) in [("gpu", 4, 50), ("unknown", 0, 50), ("gpu", 1, 101)] {
            let payload = serde_json::json!({"zones":{key:{"trims":{i.to_string():{"gain":[gain,100,100],"gamma":100}}}}});
            assert!(!serde_json::from_value::<Paint>(payload).unwrap().valid());
        }
    }
    #[test]
    fn keyboard_indices_skip_empty_report_cells() {
        let mut p = Paint::default();
        p.set("keyboard", 2, Some([11, 22, 33]));
        p.set("keyboard", 102, Some([44, 55, 66]));
        let mut frame = Frame::from([("keyboard".into(), vec![[0; 3]; count("keyboard")])]);
        p.apply(&mut frame, 100, 100, 100);
        let packets =
            usb::frame(usb::Device::Keyboard, &[frame.remove("keyboard").unwrap()]).unwrap();
        // La colonne 2 de la première rangée est un trou. Sur la dernière,
        // la touche de colonne 7 se dessine à la colonne 8 du canevas.
        assert_eq!(&packets[0].data[20..26], &[0, 0, 0, 11, 22, 33]);
        assert_eq!(&packets[5].data[35..38], &[44, 55, 66]);
    }

    #[test]
    fn erase_restores_source_and_paint_respects_both_brightness_settings() {
        let mut p = Paint::default();
        p.fill("gpu", 4, Some([255, 0, 200]));
        p.set("gpu", 1, None);
        p.set("gpu", 2, Some([0; 3]));
        p.fill("govee", 10, Some([255; 3]));
        p.fill("base", 15, Some([255; 3]));
        let mut f = Frame::from([
            ("gpu".into(), vec![[1, 2, 3]; 4]),
            ("govee".into(), vec![[1; 3]; 10]),
            ("pad".into(), vec![[3; 3]]),
        ]);
        p.apply(&mut f, 50, 20, 50);
        assert_eq!(f["gpu"], [[64, 0, 50], [1, 2, 3], [0; 3], [64, 0, 50]]);
        assert_eq!(f["govee"], [[26; 3]; 10]);
        assert_eq!(f["pad"], [[3; 3]]);
        assert!(!f.contains_key("base"));
        p.apply(&mut f, 100, 100, 0);
        assert_eq!(f["gpu"][0], [0; 3]);
        assert_eq!(f["govee"], [[0; 3]; 10]);
    }
    #[test]
    fn gradient_uses_endpoints_and_one_point_uses_first_color() {
        let mut p = Paint::default();
        for key in ["gpu", "board12v", "invalid"] {
            p.gradient(key, count(key), [0, 30, 60], [255, 0, 30]);
        }
        assert_eq!(p.color("board12v", 0), Some([0, 30, 60]));
        assert_eq!(p.color("gpu", 1), Some([85, 20, 50]));
        assert_eq!(p.color("gpu", 3), Some([255, 0, 30]));
        p.fill("gpu", 4, None);
        p.reset("board12v");
        assert_eq!(p, Paint::default());
    }
    #[test]
    fn output_mapping_includes_source_and_off_keeps_edits() {
        let mut p = Paint::default();
        p.set("gpu", 0, Some([7, 8, 9]));
        p.set_reversed("gpu", true);
        p.set_order("gpu", 2);
        p.set_order("gpu", 6);
        p.set_off("gpu", true);
        let original = Frame::from([("gpu".into(), vec![[1, 2, 3]; 4])]);
        let mut f = original.clone();
        p.apply(&mut f, 100, 100, 100);
        p.map_outputs(&mut f);
        assert_eq!(f["gpu"], [[0; 3]; 4]);
        let mut p: Paint = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        p.set_off("gpu", false);
        let mut f = original.clone();
        p.apply(&mut f, 100, 100, 100);
        p.map_outputs(&mut f);
        assert_eq!(f["gpu"], [[2, 1, 3], [2, 1, 3], [2, 1, 3], [8, 7, 9]]);
        p.reset("gpu");
        assert_eq!(p, Paint::default());
    }
    #[test]
    fn mapping_follows_hue_correction() {
        let mut p = Paint::default();
        p.set_order("pad", 2);
        p.fill("pad", 1, Some([255, 0, 0]));
        let mut f = Frame::from([("pad".into(), vec![[0; 3]])]);
        p.apply(&mut f, 100, 100, 100);
        let tint = studio::Tint {
            hue: 120,
            ..Default::default()
        };
        let pixel = &mut f.get_mut("pad").unwrap()[0];
        *pixel = tint.correct(*pixel);
        p.map_outputs(&mut f);
        assert_eq!(f["pad"], [[255, 0, 0]]);
    }

    #[test]
    fn reject_invalid_profile_entries() {
        assert_eq!(
            serde_json::from_str::<Paint>("{}").unwrap(),
            Paint::default()
        );
        for raw in [
            r#"{"zones":{"foreign":{}}}"#,
            r#"{"zones":{"pad":{"pixels":{"1":[0,0,0]}}}}"#,
            r#"{"zones":{"govee":{"order":6}}}"#,
            r#"{"zones":{"gpu":{"unknown":true}}}"#,
        ] {
            assert!(
                !serde_json::from_str::<Paint>(raw).is_ok_and(|p| p.valid()),
                "{raw}"
            );
        }
    }
}
