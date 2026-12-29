//! Dry run of Output::send delays when all devices change.
//! Only pure encoders are included. No devices are opened.
//! Usage: rustc --edition 2024 -O tools/timing.rs -o timing.exe, then timing.exe
#[path = "../src/usb.rs"]
mod usb;
use std::{
    thread,
    time::{Duration, Instant},
};
use usb::{Device::*, Report};

fn pause(reports: &[Report]) -> f64 {
    let start = Instant::now();
    for r in reports {
        if r.pause_ms > 0 {
            thread::sleep(Duration::from_millis(r.pause_ms));
        }
    }
    start.elapsed().as_secs_f64() * 1000.
}

fn main() {
    let mut init = Vec::new();
    let mut changes = Vec::new();
    for (device, channels) in [(Keyboard, 1), (Pad, 1), (Base, 1), (Argb, 6), (Board, 4)] {
        let values: Vec<_> = (0..channels)
            .map(|i| vec![[1, 2, 3]; usb::points(device, i).len()])
            .collect();
        init.extend(usb::init(device));
        changes.extend(usb::frame(device, &values).expect("profile dimensions"));
    }
    assert!(changes.iter().all(|r| (0..=2).contains(&r.interface)));
    let features = changes.iter().filter(|r| r.feature).count();
    let bytes: usize = changes.iter().map(|r| r.data.len()).sum();
    let delays: u64 = changes.iter().map(|r| r.pause_ms).sum();
    assert_eq!(
        (init.len(), changes.len(), features, bytes, delays),
        (3, 30, 14, 3694, 8)
    );
    let init_ms = pause(&init);
    let mut times: Vec<_> = (0..400).map(|_| pause(&changes)).collect();
    times.sort_by(f64::total_cmp);
    let p50 = (times[199] + times[200]) / 2.;
    let p95 = times[379];
    let slow = times.iter().filter(|x| **x > 50.).count();
    println!(
        r#"{{"frames":400,"usb_writes":0,"reports":{},"bytes":{bytes},"requested_ms":{delays},"init_ms":{init_ms:.3},"median_ms":{p50:.3},"p95_ms":{p95:.3},"over_50_ms":{slow}}}"#,
        changes.len()
    );
}
