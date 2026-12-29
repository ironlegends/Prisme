//! Only this process writes hardware. The desktop selects curves or requests a bounded scan.
//! The status file is an output only, under the protected installation directory.
use super::super::{Profile, Routing, sweep::Failure};
#[cfg(test)]
use super::calibration::RESULTS;
use super::calibration::{Calibration, Request, Session};
use super::*;
use crate::cooling::readings::unix_now;
use std::{
    fs::{self, File, OpenOptions},
    io::{Seek, Write},
    os::windows::fs::OpenOptionsExt,
    path::Path,
    process::ExitCode,
};

// Les deux noms partagent le verrou, le relevé, le signal d’arrêt et les étalonnages.
pub(super) const DIR: &str = r"C:\Program Files\Prisme Ventilation";
const EXE: &str = "Prisme-Cooling.exe";
const LEGACY_EXE: &str = "Prisme-Ventilation.exe";
const STATUS: &str = "live.json";

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Status<P = Profile, C = Calibration> {
    pub unix_s: u64,
    pub pid: u32,
    pub tick: u64,
    pub routing: Routing,
    pub calibration: C,
    pub frame: Frame,
    pub target: [u8; 6],
    pub profile: P,
    pub profile_ok: bool,
    pub healthy: bool,
}
pub(crate) fn live(now: u64) -> Option<Status> {
    let data = fs::read(Path::new(DIR).join(STATUS)).ok()?;
    let s: Status = serde_json::from_slice(&data).ok()?;
    (now.checked_sub(s.unix_s)? <= 3 && s.healthy).then_some(s)
}
fn publish(
    file: &mut File,
    buf: &mut Vec<u8>,
    s: &Status<&Profile, &Calibration>,
) -> std::io::Result<()> {
    buf.clear();
    serde_json::to_writer(&mut *buf, s)?;
    file.rewind()?;
    file.write_all(buf)?;
    file.set_len(buf.len() as u64)
}
fn alone() -> bool {
    crate::hardware::matching(crate::monitor::gpu::controller).is_ok_and(|p| p.is_empty())
}
#[derive(Clone, Copy)]
struct Pending {
    target: u8,
    before: (u8, u8),
    previous: Option<u8>,
}
#[derive(Default)]
struct Claims {
    original: [Option<(u8, u8)>; 6],
    held: [Option<u8>; 6],
    pending: [Option<Pending>; 6],
}
impl Claims {
    fn continuous(&self, s: Sample) -> bool {
        (0..6).all(|i| {
            self.pending[i].is_none()
                && match self.held[i] {
                    Some(p) => s.matches(i, p),
                    None => self.original[i].is_none_or(|before| s.command(i) == before),
                }
        })
    }
    fn begin(&mut self, s: Sample, i: usize, target: u8) -> bool {
        if self.held[i].is_none() {
            self.original[i] = Some(s.command(i));
        }
        if s.matches(i, target) {
            return false;
        }
        // Enregistrer avant l'appel : même un échec peut suivre une écriture.
        self.pending[i] = Some(Pending {
            target,
            before: s.command(i),
            previous: self.held[i].take(),
        });
        true
    }
    fn reconcile(&mut self, s: Sample) -> Result<()> {
        self.resolve(|i| Some(s.command(i)))
    }
    fn resolve(&mut self, mut read: impl FnMut(usize) -> Option<(u8, u8)>) -> Result<()> {
        let mut result = Ok(());
        for (i, pending) in self.pending.iter_mut().enumerate() {
            let Some(p) = *pending else { continue };
            let now = read(i);
            if now == Some(Sample::setting(i, p.target)) {
                self.held[i] = Some(p.target);
            } else if now == Some(p.before) {
                self.held[i] = p.previous;
            } else {
                result = Err("Unconfirmed fan transition");
                continue;
            }
            *pending = None;
        }
        result
    }
}
impl Sample {
    fn command(self, i: usize) -> (u8, u8) {
        if i < 4 {
            (self.lpc[i].mode, self.lpc[i].command)
        } else {
            let mode = self.gpu.policy[i - 4];
            (mode, if mode == 0 { 0 } else { self.gpu.target[i - 4] })
        }
    }
    fn restorable(self, i: usize) -> bool {
        if i < 4 {
            self.lpc[i].restorable(i)
        } else {
            matches!(self.command(i), (0, 0) | (1, 30..=100))
        }
    }
    fn matches(self, i: usize, pct: u8) -> bool {
        self.command(i) == Self::setting(i, pct)
    }
    fn setting(i: usize, pct: u8) -> (u8, u8) {
        if i < 4 {
            (0, raw_duty(pct))
        } else {
            (u8::from(pct != 0), pct)
        }
    }
}
impl Claims {
    fn drive(
        &mut self,
        current: Sample,
        target: [u8; 6],
        mut request: impl FnMut(usize, u8) -> WriteResult,
        sample: impl FnOnce() -> Result<Sample>,
    ) -> Result<Sample> {
        if !self.continuous(current) {
            return Err("Control changed externally");
        }
        // Vérifier tout le lot avant la première écriture, jamais une consigne d’étalonnage en cours.
        for (i, held) in self.held.iter().enumerate() {
            if held.is_none() && !current.restorable(i) {
                return Err("Cannot restore initial fan setting");
            }
        }
        for (i, pct) in target.into_iter().enumerate() {
            if self.begin(current, i, pct) {
                if let Err(e) = request(i, pct) {
                    if matches!(e, WriteError::Refused(_)) {
                        // Un tiers peut avoir choisi la même cible entre les deux lectures.
                        self.held[i] = self.pending[i].take().and_then(|p| p.previous);
                    }
                    return Err(e.message());
                }
                // La carte mère a déjà relu mode et consigne et rétabli sa banque.
                // NVML ne confirme pas le réglage avant une lecture distincte.
                if i < current.lpc.len() {
                    self.held[i] = Some(pct);
                    self.pending[i] = None;
                }
            }
        }
        let s = sample()?;
        if !target
            .into_iter()
            .enumerate()
            .all(|(i, pct)| s.matches(i, pct))
        {
            return Err("Fan target not acknowledged");
        }
        self.reconcile(s)?;
        Ok(s)
    }
}
impl Hardware {
    fn defaults(&self, claims: &mut Claims) -> Result<()> {
        let pending = if claims.pending.iter().all(Option::is_none) {
            Ok(())
        } else if alone() {
            // Une panne de température ou de tachymètre ne doit pas empêcher la restitution.
            claims.resolve(|i| {
                if i < 4 {
                    self.board.command(i).ok()
                } else {
                    self.card.command(i - 4).map(|pct| Sample::setting(i, pct))
                }
            })
        } else {
            Err("Fan owner not confirmed")
        };
        let held = &mut claims.held;
        // Même un canal incertain ne doit pas retenir les autres sorties.
        let mut result = pending.and(self.board.release(&claims.original, held));
        for i in 0..2 {
            if let Some(pct) = held[i + 4] {
                if claims.original[i + 4]
                    .and_then(|(_, target)| self.card.release(i, pct, target))
                    .is_some()
                {
                    held[i + 4] = None;
                } else {
                    result = Err("GPU release");
                }
            }
        }
        result
    }
}
fn preview() -> Result<()> {
    let hw = Hardware::open()?;
    let mut curves = Curves::new(hw.sample()?.frame());
    for _ in 0..10 {
        let s = hw.sample()?;
        let target = curves.tick(s.frame());
        println!("{}", serde_json::json!({"read":s,"target":target}));
        sleep(Duration::from_secs(1));
    }
    Ok(())
}
fn installed(path: &Path) -> bool {
    [EXE, LEGACY_EXE]
        .iter()
        .any(|name| path == Path::new(DIR).join(name))
}
fn run() -> Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_DELETE_ON_CLOSE,
    };
    let dir = Path::new(DIR);
    if !std::env::current_exe().is_ok_and(|path| installed(&path))
        || !alone()
        || super::assist::blocked()
    {
        return Err("Wrong path or competing controller");
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .custom_flags(FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE)
        .open(dir.join(STATUS))
        .map_err(|_| "Status in use")?;
    let mut buffer = Vec::new();
    let stop = dir.join("stop");
    let mut hw = Hardware::open()?;
    let initial = hw.sample()?;
    let mut curves = Curves::new(initial.frame());
    let config = crate::studio::folder(false).ok();
    let mut profile = Profile::default();
    let mut routing = Routing::default();
    let mut session = Session::load(dir);
    let mut tick = 0;
    let mut held = Claims::default();
    // Une restitution refusée bloque les courbes, même après réouverture du matériel.
    let mut handback = Ok(());
    loop {
        let start = Instant::now();
        match crate::hardware::matching(crate::monitor::gpu::controller) {
            Ok(p) if !p.is_empty() => {
                // The programs in TAKEOVER take all six outputs when they return. Never race them.
                if !p
                    .iter()
                    .any(|n| crate::monitor::gpu::TAKEOVER.contains(&n.as_str()))
                {
                    hw.defaults(&mut held)?;
                }
                return Err("Competing controller");
            }
            Err(_) => {
                session.abort(Failure::Sensor);
                let _ = file.set_len(0);
                handback = hw.defaults(&mut held);
                if stop.exists() {
                    return handback;
                }
                sleep(Duration::from_secs(1));
                continue;
            }
            _ => {}
        }
        if stop.exists() {
            return hw.defaults(&mut held);
        }
        let read = config.as_deref().and_then(|dir| Profile::read(dir).ok());
        let settings = config.as_deref().and_then(|dir| Routing::read(dir).ok());
        let profile_ok = read.is_some() && settings.is_some();
        if let Some(r) = settings {
            routing = r;
        }
        if let Some(p) = read {
            profile = p;
        }
        let sample = handback.and_then(|()| hw.sample()).and_then(|s| {
            let before = s.frame();
            curves.configure(&profile, routing, before);
            let mut target = curves.tick(before);
            let request = config
                .as_deref()
                .and_then(Request::read)
                .filter(|_| profile_ok);
            let stalled = curves.stalled.iter().any(|&n| n > 4);
            let probing = session.plan(
                request,
                tick,
                unix_now().unwrap_or_default(),
                stalled,
                before,
                &mut target,
            );
            if let Some(i) = probing {
                curves.stalled[i] = 0;
            }
            let frame = held
                .drive(
                    s,
                    target,
                    |i, pct| hw.request(s, i, pct, probing == Some(i)),
                    || hw.sample(),
                )?
                .frame();
            session.confirm(dir, frame);
            Ok((frame, target))
        });
        if let Ok((frame, target)) = sample {
            tick += 1;
            let healthy = [0, 2, 3].iter().all(|&i| frame.rpm[i] > 0)
                && curves.stalled.iter().all(|n| *n <= 4);
            let status = Status {
                unix_s: unix_now().unwrap_or_default(),
                pid: std::process::id(),
                tick,
                frame,
                target,
                profile: &profile,
                profile_ok,
                routing,
                calibration: &session.state,
                healthy,
            };
            let _ = publish(&mut file, &mut buffer, &status);
        } else {
            session.abort(Failure::Sensor);
            // Restituer les réglages précédant la prise de contrôle avant toute reprise.
            let _ = file.set_len(0);
            handback = hw.defaults(&mut held);
            if alone()
                && let Ok(fresh) = Hardware::open()
                && let Ok(s) = fresh.sample()
            {
                hw = fresh;
                curves = Curves::new(s.frame());
            }
        }
        sleep(Duration::from_secs(1).saturating_sub(start.elapsed()));
    }
}
pub(crate) fn dispatch(command: &str) -> Option<ExitCode> {
    let r = match command {
        "--cooling-owner" => {
            Lock::create(w!("Global\\Prisme.Cooling.Owner")).and_then(|m| m.with(0, run))
        }
        "--cooling-channel" | "--cooling-return" => assist::run(command),
        "--cooling-preview" => preview(),
        "--cooling-status" => unix_now()
            .and_then(live)
            .ok_or("No live owner")
            .map(|s| println!("{}", serde_json::json!(s))),
        _ => return None,
    };
    Some(exit_code(r))
}

#[cfg(test)]
mod tests {
    use super::super::super::idle;
    use super::*;

    #[test]
    fn both_worker_names_require_the_protected_installation_directory() {
        let dir = Path::new(r"C:\Program Files\Prisme Ventilation");
        for exe in ["Prisme-Cooling.exe", "Prisme-Ventilation.exe"] {
            assert!(installed(&dir.join(exe)));
            assert!(!installed(&Path::new(r"C:\Temp").join(exe)));
        }
        assert!(!installed(&dir.join("Prisme.exe")));
    }

    fn request(channel: usize, save: bool) -> Request {
        Request {
            pid: std::process::id(),
            sent: 100,
            tick: 1,
            channel,
            save,
        }
    }

    #[test]
    fn calibration_request_is_scoped_expires_and_cancels_without_restarting() {
        let mut run = Session::default();
        let req = Request {
            tick: 20,
            ..request(6, false)
        };
        let s = idle();
        let mut t = s.duty;
        assert_eq!(run.plan(Some(req), 25, 100, false, s, &mut t), None);
        for invalid in [Request { channel: 9, ..req }, Request { pid: 2, ..req }] {
            assert_eq!(run.plan(Some(invalid), 20, 100, false, s, &mut t), None);
        }
        assert_eq!(run.plan(Some(req), 21, 100, false, s, &mut t), Some(0));
        assert_eq!(t, [100, 0, 30, 30, 0, 0]);
        t = s.duty;
        assert_eq!(run.plan(None, 22, 100, false, s, &mut t), None);
        assert_eq!(run.state.failure, Some(Failure::Cancelled));
        assert_eq!(t, s.duty);
        assert_eq!(run.plan(Some(req), 23, 100, false, s, &mut t), None);
        assert!(run.state.tables.iter().all(Option::is_none));
    }
    #[test]
    fn calibration_rejects_a_stalled_channel_an_old_request_and_a_gap() {
        let order = Some(request(0, false));
        let s = idle();
        let mut t = s.duty;
        let mut run = Session::default();
        assert_eq!(run.plan(order, 1, 100, true, s, &mut t), None);
        assert_eq!(run.plan(order, 2, 101, false, s, &mut t), None);
        let mut run = Session::default();
        assert_eq!(run.plan(order, 1, 500, false, s, &mut t), None);
        assert_eq!(run.plan(order, 1, 100, false, s, &mut t), Some(0));
        assert_eq!(run.plan(order, 2, 180, false, s, &mut t), None);
        assert_eq!(run.state.failure, Some(Failure::Sensor));
    }
    #[test]
    fn calibration_results_survive_restart_only_after_normal_control_resumes() {
        let dir = std::env::temp_dir().join(format!("prisme-scan-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let req = request(3, true);
        for lost in [true, false] {
            let mut s = idle();
            let mut run = Session::default();
            for tick in 1..200 {
                let mut t = idle().duty;
                let index = run.plan(Some(req), tick, 100, false, s, &mut t);
                assert_eq!(t[..3], idle().duty[..3]);
                assert!(t[3] >= 30);
                if index.is_none() {
                    assert_eq!(t, idle().duty);
                    assert!(!dir.join(RESULTS).exists());
                    if lost {
                        s.rpm[3] = 0;
                    }
                    run.confirm(&dir, s);
                    break;
                }
                s.rpm[3] = u16::from(t[3]) * 25;
                s.duty = t;
            }
            if lost {
                assert_eq!(run.state.failure, Some(Failure::Rotation));
                assert!(!dir.join(RESULTS).exists());
            }
        }
        let r = Session::load(&dir);
        assert_eq!(
            r.state.tables[3].as_ref().unwrap().points.last(),
            Some(&[100, 2500])
        );
        assert_eq!(r.state.tables.iter().flatten().count(), 1);
        assert!(r.state.request.is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn six_channel_test_never_writes_or_replaces_a_calibration() {
        let dir = std::env::temp_dir().join(format!("prisme-unsaved-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join(RESULTS);
        let original =
            br#"[{"points":[[100,1400]],"stop":null,"start":null},null,null,null,null,null]"#;
        for existing in [false, true] {
            if existing {
                std::fs::write(&file, original).unwrap();
            }
            let mut run = Session::load(&dir);
            let baseline = run.state.tables.clone();
            let order = Some(request(6, false));
            let mut seen = [false; 6];
            let mut s = idle();
            for tick in 1..1400 {
                let mut t = idle().duty;
                let i = run.plan(order, tick, tick + 99, false, s, &mut t);
                if let Some(i) = i {
                    seen[i] = true;
                    assert!(t[2] >= 30 && t[3] >= 30 && t[0] >= 35);
                }
                for (k, p) in t.into_iter().enumerate() {
                    let turns = matches!(k, 0 | 2 | 3) || p >= if s.rpm[k] > 0 { 36 } else { 44 };
                    s.rpm[k] = if turns { u16::from(p) * 20 } else { 0 };
                }
                s.duty = t;
                run.confirm(&dir, s);
                assert_eq!(run.state.tables, baseline);
                if run.state.active.is_none() {
                    break;
                }
            }
            assert_eq!(seen, [true; 6]);
            assert_eq!(run.state.failure, None);
            assert_eq!(run.state.active, None);
            assert!(run.state.partial.points.is_empty());
            assert_eq!(file.exists(), existing);
            if existing {
                assert_eq!(std::fs::read(&file).unwrap(), original);
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn calibration_lease_disappears_when_the_desktop_releases_it() {
        let dir = std::env::temp_dir().join(format!("prisme-lease-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let req = request(2, false);
        let lease = req.begin(&dir).unwrap();
        assert_eq!(Request::read(&dir), Some(req));
        assert!(req.begin(&dir).is_err());
        drop(lease);
        assert!(Request::read(&dir).is_none());
        std::fs::remove_dir(dir).unwrap();
    }
    fn feedback() -> Sample {
        Sample {
            cpu: 41,
            lpc: [Reading {
                mode: 0,
                duty: 102,
                command: 102,
                rpm: 800,
            }; 4],
            gpu: Fans {
                temp: 40,
                policy: [0, 1],
                target: [30, 52],
                rpm: [0, 0],
                duty: [0, 44],
            },
        }
    }
    #[test]
    fn lost_sensor_keeps_the_original_settings_across_updates_and_a_lost_ack() {
        let mut claims = Claims::default();
        let mut s = feedback();
        let original = [s.command(2), s.command(5)];
        for pct in [60, 73] {
            let mut next = s;
            next.lpc[2].command = raw_duty(pct);
            next.gpu.target[1] = pct;
            let result = claims.drive(
                s,
                [40, 40, pct, 40, 0, pct],
                |_, _| Ok(()),
                || {
                    if pct == 60 {
                        Ok(next)
                    } else {
                        Err("Missing temperature")
                    }
                },
            );
            assert_eq!(result.is_ok(), pct == 60);
            s = next;
        }
        assert!(claims.resolve(|_| None).is_err());
        assert!(!claims.continuous(s));
        claims.resolve(|i| Some(s.command(i))).unwrap();
        for (i, before) in [2, 5].into_iter().zip(original) {
            assert_eq!(claims.held[i], Some(73));
            assert_eq!(claims.original[i], Some(before));
        }
    }
    #[test]
    fn cannot_start_a_batch_that_would_be_impossible_to_restore() {
        for (mode, duty, policy, target) in [
            (0, 10, 0, 0),
            (0x70, 110, 0, 0),
            (0, 102, 2, 65),
            (0, 102, 1, 25),
        ] {
            let mut s = feedback();
            s.lpc[3].mode = mode;
            s.lpc[3].command = duty;
            s.gpu.policy[1] = policy;
            s.gpu.target[1] = target;
            let mut calls = 0;
            let result = Claims::default().drive(
                s,
                [60; 6],
                |_, _| {
                    calls += 1;
                    Ok(())
                },
                || Ok(s),
            );
            assert!(result.is_err());
            assert_eq!(calls, 0);
        }
    }
    #[test]
    fn refusal_before_writing_never_claims_an_external_target() {
        let mut claims = Claims::default();
        let s = feedback();
        assert!(!claims.begin(s, 2, 40));
        check_refused_board_target(claims, s);
    }
    #[test]
    fn refused_first_write_keeps_the_original_mode_under_observation() {
        let mut s = feedback();
        s.lpc[2].mode = 0x40;
        check_refused_board_target(Claims::default(), s);
    }
    fn check_refused_board_target(mut claims: Claims, mut s: Sample) {
        let result = claims.drive(
            s,
            [40, 40, 60, 40, 0, 52],
            |_, _| Err(WriteError::Refused("Control changed")),
            || unreachable!(),
        );
        assert_eq!(result.err(), Some("Control changed"));
        assert!(claims.continuous(s));
        s.lpc[2].mode = 0;
        s.lpc[2].command = 153;
        claims.reconcile(s).unwrap();
        assert!(claims.held[2].is_none());
        assert!(!claims.continuous(s));
    }
    #[test]
    fn rejected_gpu_command_preserves_only_the_previous_claim() {
        for status in [None, Some(1), Some(2), Some(3), Some(4)] {
            let mut claims = Claims::default();
            claims.held[5] = Some(52);
            let mut s = feedback();
            let result = claims.drive(
                s,
                [40, 40, 40, 40, 0, 70],
                |_, _| gpu_result(status),
                || unreachable!(),
            );
            assert_eq!(result.err(), Some("NVML rejected command"));
            s.gpu.target[1] = 70;
            claims.reconcile(s).unwrap();
            assert_eq!(claims.held[5], Some(52));
            assert!(!claims.continuous(s));
        }
    }
    #[test]
    fn unknown_gpu_error_needs_readback_before_handback() {
        let mut claims = Claims::default();
        let mut s = feedback();
        let result = claims.drive(
            s,
            [40, 40, 40, 40, 60, 52],
            |_, _| gpu_result(Some(999)),
            || unreachable!(),
        );
        assert!(result.is_err() && claims.held[4].is_none());
        s.gpu.policy[0] = 1;
        s.gpu.target[0] = 60;
        claims.reconcile(s).unwrap();
        assert_eq!(claims.held[4], Some(60));
    }
    #[test]
    fn observed_drift_blocks_the_next_turn_without_claiming_the_channel() {
        let mut s = feedback();
        let mut claims = Claims::default();
        assert!(!claims.begin(s, 2, 40));
        assert!(claims.continuous(s) && claims.held[2].is_none());
        s.lpc[2].command = 153;
        assert!(!claims.continuous(s));
    }
    #[test]
    fn gpu_read_failure_keeps_the_acknowledged_board_output_available_for_handback() {
        let mut claims = Claims::default();
        claims.held[5] = Some(52);
        let target = [40, 40, 60, 40, 0, 70];
        let mut refused = Claims::default();
        let err = refused.drive(
            feedback(),
            target,
            |_, _| Err(WriteError::Unconfirmed("Board bank restore")),
            || unreachable!(),
        );
        assert_eq!(err.err(), Some("Board bank restore"));
        assert!(refused.pending[2].is_some() && refused.held[2].is_none());

        let mut writes = [None; 6];
        let result = claims.drive(
            feedback(),
            target,
            |i, pct| {
                writes[i] = Some(pct);
                Ok(())
            },
            || Err("NVML sensors"),
        );
        assert_eq!(result.err(), Some("NVML sensors"));
        assert_eq!(writes, [None, None, Some(60), None, None, Some(70)]);
        assert_eq!(claims.held[2], Some(60));
        assert!(claims.pending[2].is_none() && claims.pending[5].is_some());
        assert!(claims.held[5].is_none());
        let mut next = feedback();
        next.lpc[2].command = 153;
        assert!(claims.reconcile(next).is_ok());
        assert_eq!(claims.held[5], Some(52));
    }
    #[test]
    fn pending_turns_recover_each_old_new_or_unknown_setting_independently() {
        let mut s = feedback();
        let mut claims = Claims::default();
        s.lpc[2].mode = 0x40;
        claims.held[5] = Some(52);
        assert!(claims.begin(s, 2, 60) && claims.begin(s, 5, 70));
        assert!(!claims.continuous(s));
        // Le GPU annonce toujours l'ancien réglage ; la carte mère n'a fait que le préchargement.
        s.lpc[2].command = 153;
        assert!(claims.reconcile(s).is_err());
        assert!(claims.pending[2].is_some() && claims.held[2].is_none());
        assert!(claims.pending[5].is_none() && claims.held[5] == Some(52));
        s.lpc[2].mode = 0;
        assert!(claims.reconcile(s).is_ok());
        assert!(claims.continuous(s) && claims.held[2] == Some(60));
    }
    #[test]
    fn readback_uses_selected_mode_and_target_not_the_lagging_gpu_rpm() {
        let mut s = feedback();
        assert!(s.matches(4, 0) && !s.matches(4, 30));
        assert!(s.matches(5, 52) && !s.matches(5, 0) && !s.matches(5, 44));
        assert!(s.matches(2, 40) && !s.matches(2, 42));
        s.lpc[2].mode = 0x40;
        assert!(!s.matches(2, 40));
        s.lpc[2].mode = 0;
        s.lpc[2].command = 100;
        assert!(!s.matches(2, 40));
    }
}
