//! Pilotage explicite d’un canal privé. Un second processus garde sa restitution en cas de panne.
mod aqua;
mod channel;
#[cfg(test)]
mod families;
mod lease;

use super::{Lock, owner::DIR};
use channel::{Binding, Channel};
use lease::{Lease, Result};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::core::w;

fn allowed() -> bool {
    crate::hardware::matching(|n| {
        crate::monitor::gpu::controller(n)
            || matches!(
                n,
                "aquasuite.exe"
                    | "aquacomputerservice.exe"
                    | "librehardwaremonitor.exe"
                    | "openhardwaremonitor.exe"
                    | "nzxt cam.exe"
                    | "cam.exe"
            )
    })
    .is_ok_and(|p| p.is_empty())
}

fn marker() -> std::path::PathBuf {
    Path::new(DIR).join("channel-active")
}
pub(super) fn blocked() -> bool {
    marker().try_exists().unwrap_or(true)
}

fn can_restore() -> bool {
    crate::hardware::matching(|n| crate::monitor::gpu::TAKEOVER.contains(&n))
        .is_ok_and(|p| p.is_empty())
}
fn active() -> bool {
    Path::new(DIR).join("stop").try_exists().is_ok_and(|v| !v) && allowed()
}

fn demand(
    controller: &mut super::super::Controller,
    minimum: u8,
    temperature_c: u8,
    rpm: u16,
) -> u8 {
    use super::super::Sample;
    let target = controller.advance(&Sample {
        temperature_c,
        rpm: f64::from(rpm),
        at_ms: 0,
    });
    if temperature_c >= 80 || rpm == 0 {
        100
    } else {
        (target.round() as u8).max(minimum)
    }
}
fn run_curve(
    channel: &Channel,
    binding: &Binding,
    lease: &mut Lease<'_, Channel>,
    mut sync: impl FnMut(u8) -> Result<()>,
) -> Result<()> {
    use super::super::{Controller, preset};
    let mut curve = None;
    while !Path::new(DIR)
        .join("stop")
        .try_exists()
        .map_err(|_| "Stop signal unavailable")?
    {
        let start = Instant::now();
        let (temperature_c, rpm) = channel.feedback()?;
        let controller = curve.get_or_insert_with(|| {
            Controller::new(
                preset(binding.curve(matches!(channel, Channel::Gpu(..)))),
                100.,
                temperature_c,
            )
        });
        let duty = demand(controller, binding.minimum, temperature_c, rpm);
        if start.elapsed() > Duration::from_secs(2) || !active() {
            return Err("Channel unavailable");
        }
        sync(PING)?;
        lease.set(duty, &mut sync)?;
        sleep(Duration::from_secs(1).saturating_sub(start.elapsed()));
    }
    Ok(())
}

const READY: u8 = 0x5a;
const PING: u8 = 3;
const DONE: u8 = 4;
const PIPE: &str = "Cooling pipe closed";

fn same_binding(mut input: impl Read, bytes: &[u8]) -> Result<bool> {
    let mut size = [0; 2];
    input.read_exact(&mut size).map_err(|_| PIPE)?;
    if usize::from(u16::from_le_bytes(size)) != bytes.len() {
        return Ok(false);
    }
    let mut expected = [0; 1024];
    input
        .read_exact(&mut expected[..bytes.len()])
        .map_err(|_| PIPE)?;
    Ok(&expected[..bytes.len()] == bytes)
}
#[test]
fn different_length_never_waits_for_a_missing_suffix() {
    assert_eq!(same_binding(&[2, 0][..], b"abc"), Ok(false));
    assert_eq!(same_binding(&[3, 0, 1, 2, 3][..], &[1, 2, 3]), Ok(true));
    assert_eq!(same_binding(&[3, 0, 1, 2, 3][..], &[1, 2, 4]), Ok(false));
}
fn watchdog(binding: &Binding, bytes: &[u8]) -> Result<()> {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    if !same_binding(&mut input, bytes)? || !active() {
        return Err("Binding changed");
    }
    if blocked() {
        return Err("Unresolved channel recovery");
    }
    let device = binding.open()?;
    let mut lease = Lease::new(&device)?;
    // Une perte simultanée des deux processus interdit la prochaine prise de contrôle.
    std::fs::File::create_new(marker()).map_err(|_| "Unresolved channel recovery")?;
    let result = (|| {
        output
            .write_all(&lease.original)
            .and_then(|_| output.flush())
            .map_err(|_| PIPE)?;
        supervise(&mut lease, input, output, can_restore)
    })();
    result?;
    std::fs::remove_file(marker()).map_err(|_| "Unresolved channel recovery")
}

fn supervise<const N: usize, D: lease::Device<N>>(
    lease: &mut Lease<'_, D, N>,
    mut input: impl Read,
    mut output: impl Write,
    can_restore: impl Fn() -> bool,
) -> Result<()> {
    let mut msg = [0];
    while input.read_exact(&mut msg).is_ok() {
        match msg[0] {
            DONE => {
                return if lease.device_restored()? {
                    Ok(())
                } else {
                    Err("Return readback changed")
                };
            }
            PING => (),
            m => {
                if lease.receive(m).is_err() {
                    break;
                }
            }
        }
        if output
            .write_all(&[READY])
            .and_then(|_| output.flush())
            .is_err()
        {
            break;
        }
    }
    if !can_restore() {
        return Err("Cannot verify exclusive control");
    }
    match lease.restore() {
        // Après la disparition du propriétaire du bus, reprendre le verrou une seule fois.
        Err(super::super::board::ABANDONED) if can_restore() => {
            lease.recheck()?;
            lease.restore()
        }
        result => result,
    }
}

fn control(exe: &Path, binding: &Binding, bytes: &[u8]) -> Result<()> {
    let mut child = Command::new(exe)
        .arg("--cooling-return")
        .current_dir(DIR)
        .creation_flags(0x0800_0000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| "Missing recovery process")?;
    let mut tx = child.stdin.take().ok_or(PIPE)?;
    let mut rx = child.stdout.take().ok_or(PIPE)?;
    let result = (|| {
        tx.write_all(&(bytes.len() as u16).to_le_bytes())
            .and_then(|_| tx.write_all(bytes))
            .map_err(|_| PIPE)?;
        let mut original = [0; 3];
        rx.read_exact(&mut original).map_err(|_| PIPE)?;
        let device = binding.open()?;
        let mut lease = Lease::new(&device)?;
        if lease.original != original {
            return Err("Inconsistent starting command");
        }
        let result = run_curve(&device, binding, &mut lease, |msg| {
            let mut ack = [0];
            tx.write_all(&[msg])
                .and_then(|_| rx.read_exact(&mut ack))
                .map_err(|_| PIPE)?;
            if ack[0] != READY {
                return Err(PIPE);
            }
            Ok(())
        });
        if !can_restore() {
            return Err("Competing controller");
        }
        lease.restore()?;
        tx.write_all(&[DONE]).map_err(|_| PIPE)?;
        result
    })();
    drop(tx);
    if !child.wait().is_ok_and(|s| s.success()) {
        return Err("Unconfirmed channel recovery");
    }
    result
}

pub(super) fn run(command: &str) -> Result<()> {
    let exe = Path::new(DIR).join("Prisme-Cooling.exe");
    if !std::env::current_exe().is_ok_and(|p| p == exe) {
        return Err("Unexpected channel worker");
    }
    let bytes = crate::local_file::read(&Path::new(DIR).join("fan-channel.json"), ".json", 1024)
        .map_err(|_| "No channel binding")?;
    let binding = serde_json::from_slice(&bytes).map_err(|_| "Invalid channel binding")?;
    if command == "--cooling-return" {
        Lock::create(w!("Global\\Prisme.Cooling.Owner"))?.with(0, || watchdog(&binding, &bytes))
    } else {
        control(&exe, &binding, &bytes)
    }
}
