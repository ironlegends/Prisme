//! Opt-in comparison against the original scalar blur. Synthetic pixels only.
use super::*;
use std::{hint::black_box, time::Instant};

fn blur_pass(src: &[Color], dest: &mut [Color], r: usize, step: usize, len: usize) {
    let window = (2 * r + 1) as u32;
    for i in 0..src.len() / len {
        let start = if step == 1 { i * len } else { i };
        let mut sum = [0u32; 3];
        for j in 0..=2 * r {
            let p = src[start + j.saturating_sub(r) * step];
            for c in 0..3 {
                sum[c] += p[c] as u32;
            }
        }
        for j in 0..len {
            let p = start + j * step;
            dest[p] = sum.map(|s| ((s + r as u32) / window) as u8);
            let a = src[start + j.saturating_sub(r) * step];
            let b = src[start + (j + r + 1).min(len - 1) * step];
            for c in 0..3 {
                sum[c] = sum[c] + b[c] as u32 - a[c] as u32;
            }
        }
    }
}

fn legacy(pic: &mut Picture, pitch: usize, r: usize) {
    blur_pass(&pic.canvas, &mut pic.scratch, r, 1, pitch);
    blur_pass(
        &pic.scratch,
        &mut pic.canvas,
        r,
        pitch,
        pic.height + 2 * pic.halo,
    );
}

#[test]
#[ignore = "Local CPU benchmark. Run with --release --ignored --nocapture on an idle machine."]
fn compare_screen_filters() {
    for n in [PIXELS, FINE_PIXELS] {
        let mut frames = vec![vec![[0; 3]; n]; 9];
        let mut seed = 12345u32;
        for frame in &mut frames {
            for c in frame.as_flattened_mut() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *c = (seed >> 23) as u8;
            }
        }
        for blur in 0..=20 {
            let mut reference = Picture::new(50, blur);
            let mut current = Picture::new(50, blur);
            for input in &frames {
                reference.update_with(input, legacy);
                current.update(input);
                assert!(
                    reference.pixels() == current.pixels(),
                    "Grid {n}, blur {blur}"
                );
            }
            if blur != 4 {
                continue;
            }
            let mut timings = [[0f64; 2]; 7];
            for (repeat, pair) in timings.iter_mut().enumerate() {
                for pass in 0..2 {
                    let method = (repeat + pass) % 2;
                    let started = Instant::now();
                    for input in frames.iter().cycle().take(40) {
                        if method == 0 {
                            reference.update_with(black_box(input), legacy);
                            black_box(reference.pixels());
                        } else {
                            current.update(black_box(input));
                            black_box(current.pixels());
                        }
                    }
                    pair[method] = started.elapsed().as_secs_f64() * 1000. / 40.;
                }
            }
            let [baseline, optimized] = [0, 1].map(|index| {
                let mut row = timings.map(|pair| pair[index]);
                row.sort_by(f64::total_cmp);
                row[3]
            });
            println!(
                "grid={n} smoothing=50 blur=4 baseline_ms={baseline:.5} optimized_ms={optimized:.5}"
            );
        }
        println!("grid={n} exact={} blur_values=21", frames.len() * 21);
    }
}
