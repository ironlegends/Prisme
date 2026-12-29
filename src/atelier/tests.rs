//! Tests des scènes de l’atelier : noms, couleurs et mouvement.
use super::*;
use std::collections::HashSet;

#[test]
fn atelier_patterns_have_distinct_names_and_frames() {
    let mut names = HashSet::new();
    let mut frames = HashSet::new();
    for style in ALL {
        assert!(names.insert(style.name()), "{style:?}");
        let [a, b] = style.palette();
        assert_ne!(a, b);
        let sample = |a, b| {
            (0..256)
                .map(|i| style.color((i % 16) as f32 / 15., (i / 16) as f32 / 15., 2.7, a, b))
                .collect::<Vec<_>>()
        };
        let mask = sample([255, 0, 0], [0, 255, 0]);
        assert!(mask.iter().any(|c| c[0] > 80), "{style:?}");
        assert!(mask.iter().any(|c| c[1] > 80), "{style:?}");
        assert!(frames.insert(mask), "{style:?}");
    }
}

#[test]
fn atelier_patterns_animate_on_a_strip() {
    for style in ALL {
        let [a, b] = style.palette();
        let mut low = [255u8; 16];
        let mut high = [0u8; 16];
        for frame in 0..48 {
            let mut total = 0u32;
            for i in 0..16 {
                let [r, g, b] = style.color(i as f32 / 15., 0.5, frame as f32 * 0.25, a, b);
                let value = r.max(g).max(b);
                low[i] = low[i].min(value);
                high[i] = high[i].max(value);
                total += value as u32;
            }
            assert!(total > 120, "{style:?} at frame {frame}");
        }
        let animated = (0..16).filter(|&i| high[i] - low[i] > 26).count();
        assert!(animated >= 4, "{style:?} on {animated} LEDs");
    }
}
