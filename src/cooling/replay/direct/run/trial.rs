//! Private qualification binary. A pulse is always an increase, once per
//! output. The caller restores the saved profile after each short observation.
use super::*;
use std::io::{self, BufRead, Write};

fn send(x: Value) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{x}")
        .and_then(|_| out.flush())
        .map_err(|_| "Closed reader")
}
fn can_raise(s: Sample, i: usize, target: u8) -> bool {
    s.cpu <= 62
        && s.gpu.temp <= 55
        && s.lpc[0].rpm >= 400
        && s.lpc[2].rpm >= 500
        && s.lpc[3].rpm >= 900
        && if i < 4 {
            let f = s.lpc[i];
            f.mode == 0 && (152..=154).contains(&f.command) && f.command == f.duty && f.rpm >= 250
        } else {
            s.gpu.policy[i - 4] == 0 && s.gpu.duty[i - 4] < target && s.gpu.target[i - 4] < target
        }
}

pub(super) fn run() -> Result<()> {
    let hw = Hardware::open()?;
    let mut used = [false; 6];
    let start = Instant::now();
    let first = hw.sample()?;
    let mut curves = Curves::new(first.frame());
    send(json!({"ready":first}))?;
    for line in io::stdin().lock().lines().take(360) {
        if start.elapsed() > Duration::from_secs(300) {
            return Err("Qualification expired");
        }
        let command = line.map_err(|_| "Closed client")?;
        if command == "quit" {
            break;
        }
        let s = hw.sample()?;
        if command == "read" {
            send(json!({"sample":s}))?;
            continue;
        }
        if command == "curves" {
            send(json!({"sample":s,"next":curves.tick(s.frame())}))?;
            continue;
        }
        let i = match command.as_str() {
            "case0" => 0,
            "case" => 1,
            "radiator" => 2,
            "pump" => 3,
            "gpu0" => 4,
            "gpu1" => 5,
            _ => return Err("Unknown trial"),
        };
        if std::mem::replace(&mut used[i], true) {
            return Err("Already tested");
        }
        let target = if i < 4 { 68 } else { 52 };
        let at_target = |r: Reading| r.mode == 0 && r.command == raw_duty(target);
        if !can_raise(s, i, target) {
            send(json!({"refused":s}))?;
            continue;
        }
        let before = Instant::now();
        let mut observed = Vec::new();
        let requested = hw.request(s, i, target, false);
        let result = (|| {
            requested.map_err(WriteError::message)?;
            for _ in 0..9 {
                sleep(Duration::from_millis(425));
                let next = hw.sample()?;
                observed.push(next);
                if next.cpu > 66
                    || next.gpu.temp > 60
                    || next.lpc[2].rpm < 450
                    || next.lpc[3].rpm < 900
                    || (i < 4 && !at_target(next.lpc[i]))
                {
                    break;
                }
            }
            Ok::<_, &'static str>(())
        })();
        // Never lower a later, different request. Keep the other five channels untouched.
        let restore = if matches!(requested, Err(WriteError::Refused(_))) {
            Ok(())
        } else if i < 4 {
            let r = hw.board.read()?[i];
            if at_target(r) {
                hw.board
                    .set(i, r, s.lpc[i].command, false)
                    .map_err(WriteError::message)
            } else {
                Ok(())
            }
        } else {
            hw.card.release(i - 4, target, 0).ok_or("GPU return")
        };
        send(
            json!({"index":i,"before":s,"samples":observed,"elapsed":before.elapsed().as_millis(),
            "error":result.err(),"restore":restore.err()}),
        )?;
        restore?;
        result?;
    }
    Ok(())
}
