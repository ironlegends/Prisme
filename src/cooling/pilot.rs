//! Experimental control contract. Only the standalone fake broker includes it.
//! No driver or actual actuator is linked. Drop is not a recovery protocol.
use std::time::{Duration, Instant};
#[path = "pilot/sweep.rs"]
pub mod sweep;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Auto,
    Manual,
    Unknown,
}

#[derive(Clone, Copy)]
pub struct Feedback<const N: usize> {
    pub source: u64,
    // Measured tachometry from a physically mapped source, never a driver
    // target or a speed estimated from duty. The source supplies the timestamp.
    pub tach: (Instant, [u16; N]),
    pub thermal: (Instant, u16),
    // Measured output on the leased channel, rounded to whole percent.
    // A cached command or a spinning rotor cannot stand in for this sample.
    pub output: (Instant, u8),
    pub target: u8,
}

impl<const N: usize> Feedback<N> {
    fn safe_since(&self, initial: Self) -> bool {
        self.thermal.1 <= initial.thermal.1 + 4
            && self
                .tach
                .1
                .iter()
                .zip(initial.tach.1)
                .all(|(&rpm, prior)| u32::from(rpm) * 10 >= u32::from(prior) * 9)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fault {
    Interlock,
    Feedback,
    Command,
    Expired,
    RestoreCritical,
    Cancelled,
    ClientLost,
}

#[derive(Clone, Copy)]
pub struct Grant {
    // Identity scoped to one non-reusable grant, never the bare channel index.
    pub actuator: u64,
    pub tach_source: u64,
    pub bounds: [u8; 2],
    // Certified isolated case fan; no output coupled outside the grant.
    pub case_fan: bool,
}

#[derive(Clone, Copy)]
pub enum Purpose {
    Trial,
    CaseCalibration,
}

pub trait Backend<const N: usize> {
    // The broker's monotonic clock; the test fixture can advance virtually.
    fn now(&self) -> Instant {
        Instant::now()
    }
    // Acquisition never changes hardware mode. A live backend must also verify
    // separate local approval for this actuator, scope and expiry.
    // Retain an exclusive hardware-backed lease and external watchdog over
    // the exact independent actuator set. None grants no write authority.
    // A process list, mutex or receipt alone cannot implement this contract.
    // The grant binds the specific sensor incarnation and driver limits.
    fn acquire(&mut self, purpose: Purpose, deadline: Instant) -> Option<Grant>;
    // After reset, wait for the next source sample within FRESHNESS. A mode
    // ACK alone does not prove rotation. The clock must not be restamped.
    fn read(&mut self) -> Option<Feedback<N>>;
    // Actual controller readback and its sample time, not a cached request.
    fn modes(&mut self) -> (u64, [Mode; N], Instant);
    // One channel only. Check the lease and deadline at the execution boundary.
    fn set_first(&mut self, actuator: u64, target: u8, deadline: Instant) -> bool;
    // The command deadline expires independently of the recovery lock.
    // Fence pending commands before restoration; keep ownership through readback.
    // Each operation remains bound to the originally leased actuator.
    fn fence(&mut self, actuator: u64) -> bool;
    fn reset(&mut self, actuator: u64, channel: usize) -> bool;
    fn release(&mut self, actuator: u64) -> bool;
}

const FRESHNESS: Duration = Duration::from_millis(500);

struct Trial<const N: usize> {
    end: Instant,
    grant: Grant,
    before: Option<Feedback<N>>,
    latest: Option<Feedback<N>>,
    issued: Option<(Instant, u8)>,
}

pub struct Pilot<B, const N: usize> {
    back: B,
    trial: Option<Trial<N>>,
    quarantined: bool,
}

impl<B: Backend<N>, const N: usize> Pilot<B, N> {
    pub fn new(back: B) -> Self {
        Self {
            back,
            trial: None,
            quarantined: false,
        }
    }

    #[cfg(test)]
    pub fn fixture(&mut self) -> &mut B {
        &mut self.back
    }

    // Reserve the safety capability. This does not arm a physical channel.
    pub fn begin(&mut self, ttl: Duration) -> Result<(), Fault> {
        self.reserve(Purpose::Trial, ttl)
    }

    fn reserve(&mut self, purpose: Purpose, ttl: Duration) -> Result<(), Fault> {
        if self.quarantined
            || self.trial.is_some()
            // A second monitored output is only for legacy regression fixtures.
            || !(N == 1 || cfg!(test) && N == 2)
            || ttl.is_zero()
            || ttl > Duration::from_secs(4)
        {
            return Err(Fault::Interlock);
        }
        let end = self.back.now() + ttl;
        let grant = self.back.acquire(purpose, end).ok_or(Fault::Interlock)?;
        self.trial = Some(Trial {
            end,
            grant,
            before: None,
            latest: None,
            issued: None,
        });
        if N == 1 && !grant.case_fan {
            return self.abort(Fault::Interlock);
        }
        self.check().map(|_| ())
    }

    fn manual() -> [Mode; N] {
        let mut modes = [Mode::Auto; N];
        modes[0] = Mode::Manual;
        modes
    }

    fn mode_stamp(&mut self, expected: [Mode; N]) -> Option<Instant> {
        let (id, mode, stamp) = self.back.modes();
        let run = self.trial.as_ref()?;
        let age = self.back.now().checked_duration_since(stamp)?;
        (id == run.grant.actuator
            && mode == expected
            && age < FRESHNESS
            && run.issued.is_none_or(|(at, _)| stamp >= at))
        .then_some(stamp)
    }

    // Every observation and request expires with its oldest input, including
    // the mode read before a potentially slow sensor query.
    fn observe(
        &mut self,
        expected: [Mode; N],
        min_rpm: u16,
    ) -> Result<(Feedback<N>, Instant), Fault> {
        let mode = self.mode_stamp(expected).ok_or(Fault::Interlock)?;
        let f = self.read(min_rpm).ok_or(Fault::Feedback)?;
        let run = self.trial.as_ref().unwrap();
        if expected[0] == Mode::Manual
            && run
                .issued
                .is_none_or(|(at, duty)| f.output.0 < at || f.output.1 != duty || f.target != duty)
        {
            return Err(Fault::Feedback);
        }
        let oldest = mode.min(f.tach.0).min(f.thermal.0).min(f.output.0);
        let valid = run.end.min(oldest + FRESHNESS);
        if self.back.now() >= valid {
            return Err(Fault::Expired);
        }
        Ok((f, valid))
    }

    fn read(&mut self, min_rpm: u16) -> Option<Feedback<N>> {
        let f = self.back.read()?;
        let now = self.back.now();
        let fresh = |stamp| {
            now.checked_duration_since(stamp)
                .is_some_and(|age| age <= FRESHNESS)
        };
        let run = self.trial.as_mut()?;
        if f.source != run.grant.tach_source
            || !fresh(f.tach.0)
            || !fresh(f.thermal.0)
            || !fresh(f.output.0)
            || f.output.1 > 100
            || !(10..=55).contains(&f.thermal.1)
            || !f.tach.1.iter().all(|rpm| (min_rpm..=15_000).contains(rpm))
            || run.latest.is_some_and(|last| {
                f.tach.0 <= last.tach.0 && f.tach != last.tach
                    || f.thermal.0 <= last.thermal.0 && f.thermal != last.thermal
                    || f.output.0 <= last.output.0 && f.output != last.output
            })
        {
            return None;
        }
        run.latest = Some(f);
        Some(f)
    }

    // Success means issued with admissible telemetry; not verified rotation
    // change or calibration. A new physical sample would be required for that.
    pub fn command(&mut self) -> Result<(), Fault> {
        self.command_if(|| Ok(()))
    }

    fn command_if(&mut self, live: impl FnOnce() -> Result<(), Fault>) -> Result<(), Fault> {
        self.check()?;
        let run = self.trial.as_ref().ok_or(Fault::Interlock)?;
        if run.before.is_some() {
            return self.abort(Fault::Interlock);
        }
        let [min, max] = run.grant.bounds;
        let (f, valid) = match self.observe([Mode::Auto; N], 100) {
            Ok(reading) => reading,
            Err(e) => return self.abort(e),
        };
        if min >= max
            || max > 100
            || !(min.max(30)..=max.min(80).saturating_sub(3)).contains(&f.output.1)
        {
            return self.abort(Fault::Interlock);
        }
        if let Err(cause) = live() {
            return self.abort(cause);
        }
        if let Err(e) = self.issue(f.output.1 + 3, f, valid) {
            return self.abort(e);
        }
        self.check().map(|_| ())
    }

    fn issue(&mut self, duty: u8, f: Feedback<N>, valid: Instant) -> Result<Instant, Fault> {
        let run = self.trial.as_mut().ok_or(Fault::Interlock)?;
        if self.back.now() >= valid {
            return Err(Fault::Expired);
        }
        // A failed write can have mutated the original actuator; fence and restore.
        run.before.get_or_insert(f);
        if !self.back.set_first(run.grant.actuator, duty, valid) {
            return Err(Fault::Command);
        }
        let at = self.back.now();
        if at >= valid {
            return Err(Fault::Expired);
        }
        run.issued = Some((at, duty));
        Ok(at)
    }

    // A returned RPM vector is one fresh post-command observation, not a
    // settled curve or evidence of causal calibration.
    pub fn check(&mut self) -> Result<Option<[u16; N]>, Fault> {
        if self.quarantined {
            return Err(Fault::RestoreCritical);
        }
        let run = self.trial.as_ref().ok_or(Fault::Interlock)?;
        let (end, before, issued) = (run.end, run.before, run.issued);
        if self.back.now() >= end {
            return self.abort(Fault::Expired);
        }
        if let Some(start) = before {
            let previous = run.latest.unwrap_or(start);
            let (f, _) = match self.observe(Self::manual(), 100) {
                Ok(r) if r.0.safe_since(start) => r,
                Err(Fault::Expired) => return self.abort(Fault::Expired),
                _ => return self.abort(Fault::Feedback),
            };
            return Ok((f.tach.0 > previous.tach.0
                && issued.is_some_and(|(at, _)| f.tach.0 > at)
                && f.tach.1[0] > start.tach.1[0] + 20)
                .then_some(f.tach.1));
        }
        Ok(None)
    }

    fn abort<T>(&mut self, cause: Fault) -> Result<T, Fault> {
        self.stop()?;
        Err(cause)
    }

    pub fn stop(&mut self) -> Result<(), Fault> {
        if self.quarantined {
            return Err(Fault::RestoreCritical);
        }
        let Some(run) = self.trial.as_ref() else {
            return Ok(());
        };
        self.quarantined = true;
        let actuator = run.grant.actuator;
        let recovery_floor = run.grant.bounds[0].max(30);
        // A slow fence or reset must not buy a new window. Still attempt
        // restoration while we hold the original fenced lease.
        let recovery_deadline = self.back.now() + FRESHNESS;
        if !self.back.fence(actuator) {
            return Err(Fault::RestoreCritical);
        }
        if let Some(before) = run.before {
            let mut accepted = true;
            for channel in 0..N {
                accepted &= self.back.reset(actuator, channel);
            }
            let reset = self.back.now();
            if !accepted
                || !self.read(100).is_some_and(|f| {
                    f.tach.0 > reset
                        && f.thermal.0 > reset
                        && f.output.0 > reset
                        && f.output.1 >= recovery_floor
                        && f.safe_since(before)
                })
                || self
                    .mode_stamp([Mode::Auto; N])
                    .is_none_or(|stamp| stamp <= reset)
                || self.back.now() >= recovery_deadline
            {
                return Err(Fault::RestoreCritical);
            }
        }
        if !self.back.release(actuator) {
            return Err(Fault::RestoreCritical);
        }
        self.trial = None;
        self.quarantined = false;
        Ok(())
    }
}

impl<B: Backend<1>> Pilot<B, 1> {
    // The independent owner admits one request from the bound child. Nobody
    // else needs to poll for recovery. This cannot cover owner or driver loss.
    pub fn run_guarded(
        &mut self,
        client: &mut std::process::Child,
        cancel: &std::sync::mpsc::Receiver<()>,
    ) -> Result<(), Fault> {
        use std::sync::mpsc::{RecvTimeoutError, TryRecvError};

        let mut live = || {
            if !matches!(cancel.try_recv(), Err(TryRecvError::Empty)) {
                Err(Fault::Cancelled)
            } else if !matches!(client.try_wait(), Ok(None)) {
                Err(Fault::ClientLost)
            } else {
                Ok(())
            }
        };
        self.check()?;
        if let Err(cause) = live() {
            return self.abort(cause);
        }
        let end = self.trial.as_ref().unwrap().end;
        let cutoff = Instant::now() + end.saturating_duration_since(self.back.now());
        // Consent may be withdrawn while the backend reads the sensors.
        self.command_if(&mut live)?;
        loop {
            if let Err(cause) = live() {
                return self.abort(cause);
            }
            self.check()?;
            let wait = cutoff
                .saturating_duration_since(Instant::now())
                .min(end.saturating_duration_since(self.back.now()))
                .min(Duration::from_millis(25));
            if wait.is_zero() {
                return self.abort(Fault::Expired);
            }
            if cancel.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                return self.abort(Fault::Cancelled);
            }
        }
    }
}
