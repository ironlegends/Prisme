//! Fixed, read-only protocol between Prisme and its optional sensor subprocess.
mod transport;

use super::{Gpu, Reading};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    process::ExitCode,
    thread,
    time::{Duration, Instant},
};

const WORKER: &str = "--prisme-nvml-sensor-v1";
const BENCH: &str = "--bench-gpu-cooling";
const VERSION: u8 = 1;
const HELLO: u8 = b'H';
const SAMPLE: u8 = b'S';
const WARMUP: u32 = 3;
const MAX_SAMPLES: u32 = 120;
type Frame = [u8; 33];

const READY: Frame = {
    let mut frame = [0; 33];
    frame[0] = b'P';
    frame[1] = b'N';
    frame[2] = b'S';
    frame[3] = VERSION;
    frame
};

fn encode(sample: &Reading) -> Frame {
    let mut frame = READY;
    frame[4] = 1;
    let fields = [sample.temperature_c]
        .into_iter()
        .chain(sample.policy)
        .chain(sample.target_pct)
        .chain(sample.indicated_pct);
    for (dest, value) in frame[5..].as_chunks_mut::<4>().0.iter_mut().zip(fields) {
        *dest = value.unwrap_or(u32::MAX).to_le_bytes();
    }
    frame
}

fn decode(frame: Frame) -> Option<Reading> {
    if frame[..4] != READY[..4] || frame[4] != 1 {
        return None;
    }
    let mut values = frame[5..].as_chunks::<4>().0.iter().map(|&bytes| {
        let n = u32::from_le_bytes(bytes);
        (n != u32::MAX).then_some(n)
    });
    let mut read = || values.next().unwrap();
    Some(Reading {
        temperature_c: read(),
        policy: [read(), read()],
        target_pct: [read(), read()],
        indicated_pct: [read(), read()],
    })
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "NVML sensor protocol")
}

fn serve<F: FnMut() -> Reading>(
    mut input: impl Read,
    mut output: impl Write,
    open: impl FnOnce() -> F,
) -> io::Result<()> {
    let mut op = [0u8];
    input.read_exact(&mut op)?;
    if op != [HELLO] {
        return Err(invalid());
    }
    let mut sample = open();
    output.write_all(&READY)?;
    output.flush()?;
    for _ in 0..(WARMUP + MAX_SAMPLES) {
        if input.read(&mut op)? == 0 {
            break;
        }
        if op != [SAMPLE] {
            return Err(invalid());
        }
        output.write_all(&encode(&sample()))?;
        output.flush()?;
    }
    Ok(())
}

fn open_inline() -> impl FnMut() -> Reading {
    let gpu = if cfg!(test) { None } else { Gpu::open() };
    move || gpu.as_ref().map(Gpu::sample).unwrap_or_default()
}

fn emit(output: &mut impl Write, frame: Value) -> io::Result<()> {
    crate::write_json(&mut *output, &frame)?;
    output.flush()
}

fn bench(mode: &str, count: u32, output: &mut impl Write) -> io::Result<()> {
    let start = Instant::now();
    let mut child = (mode == "child")
        .then(transport::Sensor::open)
        .transpose()?;
    let mut direct = (mode == "inline").then(open_inline);
    let sample = (|| {
        emit(
            output,
            json!({"kind":"ready","schema":VERSION,"mode":mode,
        "pid":std::process::id(),"child_pid":child.as_ref().map(transport::Sensor::pid),
        "startup_us":start.elapsed().as_micros()}),
        )?;
        let mut next = Instant::now();
        for i in 0..(count + WARMUP) {
            thread::sleep(next.saturating_duration_since(Instant::now()));
            let at = Instant::now();
            next = at + Duration::from_secs(1);
            let reading = match &mut child {
                Some(child) => child.sample()?,
                None => direct.as_mut().unwrap()(),
            };
            let (kind, index) = if i < WARMUP {
                ("warmup", i + 1)
            } else {
                ("sample", i + 1 - WARMUP)
            };
            emit(
                output,
                json!({"kind":kind,"schema":VERSION,"index":index,
            "elapsed_us":at.elapsed().as_micros(),"sample":reading}),
            )?;
        }
        Ok::<(), io::Error>(())
    })();
    if let Some(child) = &mut child {
        child.close()?;
    }
    sample?;
    emit(output, json!({"kind":"end","schema":VERSION,"count":count}))
}

pub(crate) fn dispatch(args: &[String]) -> Option<ExitCode> {
    let flag = args.first()?.as_str();
    let result = match (flag, &args[1..]) {
        (WORKER, []) => serve(io::stdin().lock(), io::stdout().lock(), open_inline),
        (BENCH, [mode, n]) if matches!(mode.as_str(), "inline" | "child") => {
            let mut out = io::stdout().lock();
            n.parse::<u32>()
                .ok()
                .filter(|n| (1..=MAX_SAMPLES).contains(n))
                .ok_or_else(invalid)
                .and_then(|count| bench(mode, count, &mut out))
        }
        (WORKER | BENCH, _) => Err(invalid()),
        _ => return None,
    };
    Some(match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = emit(
                &mut io::stdout().lock(),
                json!({"kind":"error","schema":VERSION,
                "error":e.to_string()}),
            );
            ExitCode::FAILURE
        }
    })
}

#[cfg(test)]
mod tests;
