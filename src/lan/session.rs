//! One independent, bounded sender per confirmed destination. Nothing is replayed.
use super::*;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
#[cfg(test)]
mod tests;

const PERIOD: Duration = Duration::from_millis(67);
const MAX_AGE: Duration = Duration::from_millis(750);
const SILENCE: Duration = Duration::from_secs(12);
const DUPLICATE: &str = "Cette adresse est déjà utilisée.";
const DISABLED: &str = "Banc d’essai en lecture seule.";
type Status = Result<(), &'static str>;

pub(super) trait Output {
    fn check(&self) -> Status;
    fn send(&self, packet: &[u8]) -> Status;
}
struct Frame {
    at: Instant,
    data: Vec<u8>,
}
struct Worker {
    target: Target,
    tx: SyncSender<Frame>,
    stop: Arc<AtomicBool>,
    sent: Arc<AtomicBool>,
    job: JoinHandle<Status>,
    after: Instant,
    last: Option<Instant>,
}
impl Worker {
    fn submit(&mut self, image: &[Color], level: u8, at: Instant) {
        let now = Instant::now();
        if at > now
            || at <= self.after
            || now.saturating_duration_since(at) > MAX_AGE
            || self
                .last
                .is_some_and(|t| now.saturating_duration_since(t) < PERIOD)
        {
            return;
        }
        let Some(data) = self
            .target
            .pixels(image, level)
            .and_then(|p| self.target.protocol.packet(&p))
        else {
            return;
        };
        // No queue growth or blocking when a controller cannot keep up.
        if self.tx.try_send(Frame { at, data }).is_ok() {
            self.after = at;
            self.last = Some(now);
        }
    }
    fn finish(self) -> Status {
        self.stop.store(true, Ordering::Release);
        drop(self.tx);
        self.job.join().unwrap_or(Err(FAILED))
    }
}

#[derive(Default)]
pub struct Slot {
    pub issue: Option<&'static str>,
    pub protocol: Protocol,
    pub mapping: Mapping,
    pub reverse: bool,
    worker: Option<Worker>,
}
impl Slot {
    pub fn active(&self) -> bool {
        self.worker.is_some()
    }
    pub fn sent(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|w| w.sent.load(Ordering::Acquire))
    }
    pub fn stop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.finish();
        }
        self.issue = None;
    }
}

#[derive(Default)]
pub struct Session {
    pub expanded: bool,
    pub slots: [Slot; 4],
}

impl Session {
    pub fn uses(&self, addr: Ipv4Addr) -> bool {
        self.slots
            .iter()
            .any(|s| s.worker.as_ref().is_some_and(|w| w.target.address == addr))
    }
    pub fn active(&self) -> bool {
        self.count() != 0
    }
    pub fn count(&self) -> usize {
        self.slots.iter().filter(|slot| slot.active()).count()
    }
    pub fn stop(&mut self) {
        // Cancel all senders before joining the first one.
        for w in self.slots.iter().filter_map(|slot| slot.worker.as_ref()) {
            w.stop.store(true, Ordering::Release);
        }
        for slot in &mut self.slots {
            slot.stop();
        }
    }
    pub fn start(&mut self, row: usize, target: Target, epoch: u64) -> Status {
        if cfg!(any(test, feature = "studio-lab")) {
            return Err(DISABLED);
        }
        let allowed = move || {
            crate::desktop::powered() == Some(true)
                && crate::desktop::unlocked()
                && crate::desktop::output_epoch() == epoch
        };
        if !allowed() {
            return Err(EXPIRED);
        }
        self.launch(
            row,
            target,
            move || route::Output::open(target),
            allowed,
            SILENCE,
        )
    }

    fn launch<O: Output>(
        &mut self,
        row: usize,
        target: Target,
        open: impl FnOnce() -> Result<O, &'static str> + Send + 'static,
        allowed: impl Fn() -> bool + Send + 'static,
        lifetime: Duration,
    ) -> Status {
        if self.uses(target.address) {
            return Err(DUPLICATE);
        }
        let slot = self
            .slots
            .get_mut(row)
            .filter(|s| !s.active())
            .ok_or(FAILED)?;
        let (tx, rx) = mpsc::sync_channel::<Frame>(1);
        let stop = Arc::new(AtomicBool::new(false));
        let sent = Arc::new(AtomicBool::new(false));
        let (cancel, written) = (stop.clone(), sent.clone());
        let after = Instant::now();
        let job = thread::Builder::new()
            .name("Prisme LAN".into())
            .spawn(move || {
                let output = open()?;
                let mut refreshed = after;
                loop {
                    let packet = rx.recv_timeout(lifetime.min(Duration::from_millis(250)));
                    if cancel.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    if refreshed.elapsed() >= lifetime || !allowed() {
                        return Err(EXPIRED);
                    }
                    let frame = match packet {
                        Ok(frame) => frame,
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                    };
                    output.check()?;
                    if cancel.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    if !allowed() || refreshed.elapsed() >= lifetime || frame.at.elapsed() > MAX_AGE
                    {
                        return Err(EXPIRED);
                    }
                    output.send(&frame.data)?;
                    written.store(true, Ordering::Release);
                    refreshed = Instant::now();
                }
            })
            .map_err(|_| FAILED)?;
        slot.worker = Some(Worker {
            target,
            tx,
            stop,
            sent,
            job,
            after,
            last: None,
        });
        slot.issue = None;
        Ok(())
    }
    pub fn tick(
        &mut self,
        image: &[Color],
        level: u8,
        at: Option<Instant>,
        paused: bool,
    ) -> Option<&'static str> {
        if paused {
            self.stop();
            return None;
        }
        let mut issue = None;
        for slot in &mut self.slots {
            let Some(w) = &mut slot.worker else { continue };
            if w.job.is_finished() {
                slot.issue = slot.worker.take().and_then(|w| w.finish().err());
                issue = issue.or(slot.issue);
            } else if let Some(at) = at {
                w.submit(image, level, at);
            }
        }
        issue
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}
