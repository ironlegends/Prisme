//! Tests des paysages : noms, couleurs, contraste et mouvement.
use super::*;
use std::collections::HashSet;

#[test]
fn scenes_have_distinct_names_and_shapes_and_use_both_colors() {
    let mut names = HashSet::new();
    let mut frames = HashSet::new();
    for p in ALL {
        assert!(names.insert(p.name()), "{p:?}");
        let image = |a, b| {
            (0..630)
                .map(|n| p.color((n % 35) as f32 / 34., (n / 35) as f32 / 17., 0.33, a, b))
                .collect::<Vec<_>>()
        };
        let (a, b) = ([11, 203, 245], [248, 42, 64]);
        let frame = image(a, b);
        assert!(frame != image(b, b) && frame != image(a, a), "{p:?}");
        assert!(frames.insert(frame), "{p:?}");
    }
}

#[test]
fn black_palette_keeps_highlights_off() {
    for p in ALL {
        for i in 0..256 {
            let x = (i % 16) as f32 / 15.;
            let y = (i / 16) as f32 / 15.;
            assert_eq!(p.color(x, y, 1.3, [0; 3], [0; 3]), [0; 3], "{p:?}");
        }
    }
}

#[test]
fn motion_reaches_a_horizontal_strip() {
    for p in ALL {
        let [a, b] = p.palette();
        let moving = (0..16)
            .filter(|i| {
                let led = |t| p.color((*i as f32 + 0.5) / 16., 0.5, t, a, b);
                [1.65, 3.45].into_iter().any(|t| {
                    led(0.65)
                        .into_iter()
                        .zip(led(t))
                        .any(|(u, v)| u.abs_diff(v) > 16)
                })
            })
            .count();
        assert!(moving >= 2, "{p:?}");
    }
}
