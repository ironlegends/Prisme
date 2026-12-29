//! Injection de pannes sur le protocole employé par le contrôleur et son secours.
use super::*;
use std::cell::Cell;

struct Sim {
    state: Cell<Setting>,
    writes: Cell<usize>,
    lost: Cell<bool>,
    abandoned: Cell<bool>,
}
const BEFORE: Setting = [2, 0x15, 0x19];
impl Device for Sim {
    fn read(&self) -> Result<Setting> {
        if self.abandoned.replace(false) {
            return Err("Abandoned mutex");
        }
        Ok(self.state.get())
    }
    fn write(&self, expected: Setting, target: Setting, attempted: &mut bool) -> Result<()> {
        assert_eq!(self.state.get(), expected);
        *attempted = true;
        self.state.set(target);
        self.writes.set(self.writes.get() + 1);
        if self.lost.replace(false) {
            Err("Lost ACK")
        } else {
            Ok(())
        }
    }
    fn manual(&self, pct: u8) -> Setting {
        [0, pct, 0]
    }
}
fn sim() -> Sim {
    Sim {
        state: Cell::new(BEFORE),
        writes: Cell::new(0),
        lost: Cell::new(false),
        abandoned: Cell::new(false),
    }
}

#[test]
fn guard_recovers_both_sides_of_an_interrupted_update() {
    for next in [false, true] {
        let dev = sim();
        let mut lease = Lease::new(&dev).unwrap();
        for msg in [60, COMMIT, 75] {
            lease.receive(msg).unwrap();
            if msg == 60 || (msg == 75 && next) {
                dev.state.set(dev.manual(msg));
            }
        }
        lease.restore().unwrap();
        assert_eq!(dev.state.get(), BEFORE);
        lease.restore().unwrap();
        assert_eq!(dev.writes.get(), 1);
    }
}
#[test]
fn loss_of_ack_or_feedback_does_not_release_a_foreign_command() {
    let dev = sim();
    let mut lease = Lease::new(&dev).unwrap();
    dev.lost.set(true);
    assert!(lease.set(63, |_| Ok(())).is_err());
    assert!(lease.set(64, |_| Ok(())).is_err());
    assert_eq!(dev.writes.get(), 1);
    dev.state.set(dev.manual(99));
    assert!(lease.restore().is_err());
    assert_eq!(dev.writes.get(), 1);
    dev.state.set(dev.manual(63));
    lease.restore().unwrap();
    assert_eq!(dev.state.get(), BEFORE);
}
#[test]
fn failed_guard_and_duplicate_commands_do_not_write() {
    let dev = sim();
    let mut lease = Lease::new(&dev).unwrap();
    assert!(lease.set(80, |_| Err("No guard")).is_err());
    assert_eq!(dev.writes.get(), 0);
    let mut lease = Lease::new(&dev).unwrap();
    for _ in 0..3600 {
        lease.set(80, |_| Ok(())).unwrap();
    }
    assert_eq!(dev.writes.get(), 1);
    lease.restore().unwrap();
    assert_eq!(dev.writes.get(), 2);
}
#[test]
fn refused_transfer_does_not_claim_a_matching_external_target() {
    struct Refusal(Cell<Setting>);
    impl Device for Refusal {
        fn read(&self) -> Result<Setting> {
            Ok(self.0.get())
        }
        fn manual(&self, pct: u8) -> Setting {
            [0, pct, 0]
        }
        fn write(&self, _: Setting, target: Setting, _: &mut bool) -> Result<()> {
            assert_eq!(target, self.manual(68));
            self.0.set(target);
            Err("Refused")
        }
    }
    let dev = Refusal(Cell::new(BEFORE));
    let mut guard = Lease::new(&dev).unwrap();
    let mut worker = Lease::new(&dev).unwrap();
    assert!(worker.set(68, |m| guard.receive(m)).is_err());
    assert!(worker.restore().is_err());
    assert!(guard.restore().is_err());
    assert_eq!(dev.read(), Ok(dev.manual(68)));
}

// Le processus de test fils disparaît après le transfert, sans destructeurs ni confirmation.
#[test]
fn process_loss_between_transfer_and_ack_restores_the_saved_mode() {
    use super::super::{READY, supervise};
    use std::{
        env, fs,
        io::{Read, Write},
        os::windows::process::CommandExt,
        process::{self, Command, Stdio},
    };
    const KEY: &str = "PRISME_INERT_CRASH_PID";
    let child_pid = env::var(KEY).ok().and_then(|v| v.parse::<u32>().ok());
    let file = env::temp_dir().join(format!(
        "prisme-inert-fan-{}.bin",
        child_pid.unwrap_or_else(process::id)
    ));
    struct FileFan(std::path::PathBuf);
    impl Device for FileFan {
        fn read(&self) -> Result<Setting> {
            Ok(fs::read(&self.0).unwrap().try_into().unwrap())
        }
        fn manual(&self, pct: u8) -> Setting {
            [0, pct, 0]
        }
        fn write(&self, expected: Setting, target: Setting, attempted: &mut bool) -> Result<()> {
            assert_eq!(self.read()?, expected);
            *attempted = true;
            fs::write(&self.0, target).unwrap();
            Ok(())
        }
    }
    let dev = FileFan(file);
    if child_pid.is_some() {
        let mut worker = Lease::new(&dev).unwrap();
        worker
            .set(74, |msg| {
                if msg == COMMIT {
                    process::exit(72)
                }
                std::io::stderr().write_all(&[msg]).unwrap();
                let mut ack = [0];
                std::io::stdin().read_exact(&mut ack).unwrap();
                assert_eq!(ack, [READY]);
                Ok(())
            })
            .unwrap();
        unreachable!()
    }
    fs::File::create_new(&dev.0)
        .unwrap()
        .write_all(&BEFORE)
        .unwrap();
    let mut guard = Lease::new(&dev).unwrap();
    let mut child = Command::new(env::current_exe().unwrap())
        .args([
            "--nocapture",
            "process_loss_between_transfer_and_ack_restores_the_saved_mode",
        ])
        .env(KEY, process::id().to_string())
        .creation_flags(0x0800_0000)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let recovered = supervise(
        &mut guard,
        child.stderr.take().unwrap(),
        child.stdin.take().unwrap(),
        || {
            assert_eq!(dev.read().unwrap(), dev.manual(74));
            true
        },
    );
    let status = child.wait().unwrap();
    let restored = dev.read();
    fs::remove_file(dev.0).unwrap();
    assert_eq!(status.code(), Some(72));
    assert_eq!(recovered, Ok(()));
    assert_eq!(restored, Ok(BEFORE));
}

#[test]
fn abandoned_bus_requires_reacquisition_and_a_fresh_ownership_check() {
    for drift in [false, true] {
        let dev = sim();
        let mut guard = Lease::new(&dev).unwrap();
        guard.receive(72).unwrap();
        guard.receive(COMMIT).unwrap();
        dev.state.set(dev.manual(if drift { 99 } else { 72 }));
        dev.abandoned.set(true);
        let result =
            super::super::supervise(&mut guard, std::io::empty(), std::io::sink(), || true);
        assert_eq!(result.is_ok(), !drift);
        assert_eq!(dev.read(), Ok(if drift { dev.manual(99) } else { BEFORE }));
    }
}
