//! Accès réuni à la carte mère et au GPU pour le programme qui pilote la ventilation.
use super::{
    Curves, Frame,
    board::{Board, Lock, Reading, WriteError, WriteResult, raw_duty},
};
use crate::monitor::gpu::direct::{Card, Fans};
#[cfg(prisme_cooling_trial)]
use serde_json::{Value, json};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::core::w;

type Result<T> = std::result::Result<T, &'static str>;

struct Hardware {
    board: Board,
    card: Card,
}
#[derive(serde::Serialize, Clone, Copy)]
struct Sample {
    cpu: u8,
    lpc: [Reading; 4],
    gpu: Fans,
}
impl Sample {
    fn frame(self) -> Frame {
        let mut rpm = [0; 6];
        let mut duty = [0; 6];
        for (i, r) in self.lpc.iter().enumerate() {
            rpm[i] = r.rpm;
            duty[i] = ((u16::from(r.duty) * 100 + 127) / 255) as u8;
        }
        rpm[4..].copy_from_slice(&self.gpu.rpm);
        duty[4..].copy_from_slice(&self.gpu.duty);
        Frame {
            cpu: self.cpu,
            gpu: self.gpu.temp,
            rpm,
            duty,
        }
    }
}
impl Hardware {
    fn open() -> Result<Self> {
        Ok(Self {
            card: Card::open().ok_or("RTX 3080 / NVML")?,
            board: Board::open()?,
        })
    }
    fn sample(&self) -> Result<Sample> {
        let gpu = self.card.sample().ok_or("NVML sensors")?;
        let cpu = self.board.temperature()?;
        let lpc = self.board.read()?;
        Ok(Sample { cpu, lpc, gpu })
    }
    fn request(&self, s: Sample, i: usize, percent: u8, probing: bool) -> WriteResult {
        match i {
            0..=3 => self.board.set(i, s.lpc[i], raw_duty(percent), probing),
            4..=5 => gpu_result(self.card.request(i - 4, percent, probing)),
            _ => Err(WriteError::Refused("Unknown channel")),
        }
    }
}

fn gpu_result(status: Option<i32>) -> WriteResult {
    match status {
        Some(0) => Ok(()),
        // nvmlReturn_t : bibliothèque non initialisée, argument invalide, fonction
        // non prise en charge ou accès refusé. Une autre erreur impose une relecture.
        None | Some(1..=4) => Err(WriteError::Refused("NVML rejected command")),
        Some(_) => Err(WriteError::Unconfirmed("NVML command unconfirmed")),
    }
}

#[cfg(prisme_live)]
mod assist;
#[cfg(prisme_live)]
pub(crate) mod calibration;
#[cfg(not(prisme_cooling_trial))]
pub(crate) mod owner;
#[cfg(prisme_cooling_trial)]
mod trial;
#[cfg(prisme_cooling_trial)]
pub(crate) fn qualify() -> std::process::ExitCode {
    let result =
        Lock::create(w!("Local\\Prisme.Cooling.Owner")).and_then(|m| m.with(0, trial::run));
    exit_code(result)
}
fn exit_code(result: Result<()>) -> std::process::ExitCode {
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
