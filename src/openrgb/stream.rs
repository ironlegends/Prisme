//! Envoi au SDK local, à la carte graphique et à la RAM. Un seul échange à la fois, aucune file d’images.
//! Si le bus tarde, le moteur continue et transmettra sa dernière composition.
use super::{Server, Stats, direct};
use crate::engine::{Color, Frame};
use crate::{evga::RECHECK, vengeance::sticks};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

// Un rappel par seconde au plus pour une couleur stable. Sans nouvelle composition,
// seules la carte et la RAM sont rappelées, voir RECHECK.
pub(super) const REFRESH: Duration = Duration::from_secs(1);
const CLOSED: &str = "Échange OpenRGB interrompu (stream).";

const REVOKED: &str = "Bureau indisponible, sorties annulées.";

pub(crate) struct Output {
    worker: Worker,
    pub(crate) claims: direct::Claims,
    /// Absent pour la carte graphique et la RAM, dont l’éclairage suit le téléphone PC verrouillé, comme l’USB.
    epoch: Option<u64>,
}

struct Batch {
    generation: u64,
    native: Frame,
    direct: Vec<(u32, Vec<Color>)>,
}

impl Output {
    pub(crate) fn new(mut server: Server) -> Result<Self, String> {
        let epoch = crate::desktop::output_epoch();
        let claims = server.inventory().claims();
        let names = server.targets.keys().copied().collect::<Vec<_>>();
        let direct = server
            .direct
            .iter()
            .filter_map(direct::Binding::selected)
            .collect::<Vec<_>>();
        if direct.len() > direct::LIMIT {
            return Err(super::INVALID.into());
        }
        let mut worker = Worker::launch(names, move |batch, closed| {
            let stopped = || closed() || epoch != crate::desktop::output_epoch();
            server.transmit(&batch.native, stopped)?;
            server.send_direct(&batch.direct, stopped)?;
            if epoch != crate::desktop::output_epoch() {
                return Err(REVOKED.into());
            }
            Ok(server.stats)
        })?;
        worker.direct = direct;
        Ok(Self {
            worker,
            claims,
            epoch: Some(epoch),
        })
    }
    /// Appareil piloté par Prisme : mêmes règles d’envoi, sans serveur.
    fn native(
        names: impl IntoIterator<Item = &'static str>,
        mut send: impl FnMut(&Frame, &dyn Fn() -> bool, &mut [u64; 3]) -> Result<(), String>
        + Send
        + 'static,
    ) -> Result<Self, String> {
        let mut stats = Stats::default();
        let worker = Worker::launch(names, move |batch, closed| {
            let epoch = crate::desktop::output_epoch();
            let stopped = || closed() || epoch != crate::desktop::output_epoch();
            send(&batch.native, &stopped, &mut stats.frames)?;
            Ok(stats)
        })?;
        Ok(Self {
            worker,
            claims: Default::default(),
            epoch: None,
        })
    }
    pub(crate) fn card(mut card: crate::evga::Card) -> Result<Self, String> {
        Self::native(["gpu"], move |frame, stopped, sent| {
            if let Some(colors) = frame.get("gpu") {
                sent[0] += u64::from(card.send(colors, stopped)?);
            }
            Ok(())
        })
    }
    /// `found` : barrettes reconnues. `show` : numéro et couleurs d’une barrette.
    pub(crate) fn memory(
        found: u8,
        mut show: impl FnMut(usize, &[Color]) -> Result<bool, String> + Send + 'static,
    ) -> Result<Self, String> {
        let names = sticks(found).map(|(_, stick)| stick.key);
        Self::native(names, move |frame, stopped, sent| {
            for (i, stick) in sticks(found) {
                if let Some(colors) = frame.get(stick.key)
                    && !stopped()
                {
                    sent[i + 1] += u64::from(show(i, colors)?);
                }
            }
            Ok(())
        })
    }
    pub(crate) fn tick(
        &mut self,
        frame: &Frame,
        changed: bool,
        pic: &crate::engine::Picture,
        level: u8,
        epoch: u64,
    ) -> Result<Option<Stats>, String> {
        if self
            .epoch
            .is_some_and(|own| epoch != own || epoch != crate::desktop::output_epoch())
        {
            return Err(REVOKED.into());
        }
        // La carte ou la RAM peut revenir seule à son effet enregistré, même sous une image immobile.
        let idle = |t: &LastColors| t.last.is_some_and(|at| at.elapsed() > RECHECK + REFRESH);
        let due = self.epoch.is_none() && self.worker.targets.iter().any(idle);
        self.worker
            .schedule(frame, changed || due, Some((pic, level)))
    }
    pub(crate) fn finish(mut self) -> Result<(), String> {
        self.worker.finish()
    }
    pub(crate) fn clear(&mut self) {
        // A write already acknowledged by the controller cannot be undone.
        // Invalidate the rest of this batch before a different source can start.
        self.worker.generation.fetch_add(1, Ordering::AcqRel);
        self.worker.pending = false;
        for target in &mut self.worker.targets {
            target.last = None;
            target.colors.clear();
        }
        for device in &mut self.worker.direct {
            device.clear();
        }
    }
}

// Une entrée par cible native de la session. Ces couleurs ne sont comparées
// à la composition suivante qu’après réception de l’accusé du bus.
struct LastColors {
    name: &'static str,
    last: Option<Instant>,
    colors: Vec<Color>,
}

pub(crate) struct Worker {
    targets: Vec<LastColors>,
    direct: Vec<direct::Binding>,
    tx: Option<mpsc::SyncSender<Batch>>,
    result: mpsc::Receiver<Result<Stats, String>>,
    task: Option<thread::JoinHandle<()>>,
    closed: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    busy: bool,
    pending: bool,
    replaced: u64,
}
impl Worker {
    fn launch(
        names: impl IntoIterator<Item = &'static str>,
        mut send: impl FnMut(&Batch, &dyn Fn() -> bool) -> Result<Stats, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (tx, rx) = mpsc::sync_channel::<Batch>(1);
        let (reply, result) = mpsc::sync_channel(1);
        let closed = Arc::new(AtomicBool::new(false));
        let stop = closed.clone();
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        let task = thread::Builder::new()
            .name("OpenRGB".into())
            .spawn(move || {
                while let Ok(frame) = rx.recv() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let cancelled = || {
                        stop.load(Ordering::Acquire)
                            || current.load(Ordering::Acquire) != frame.generation
                    };
                    let result = send(&frame, &cancelled);
                    let failed = result.is_err();
                    if reply.send(result).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|_| CLOSED)?;
        Ok(Self {
            targets: names
                .into_iter()
                .map(|name| LastColors {
                    name,
                    last: None,
                    colors: Vec::new(),
                })
                .collect(),
            direct: Vec::new(),
            tx: Some(tx),
            result,
            task: Some(task),
            closed,
            generation,
            busy: false,
            pending: false,
            replaced: 0,
        })
    }

    #[cfg(test)]
    fn tick(&mut self, frame: &Frame, changed: bool) -> Result<Option<Stats>, String> {
        self.schedule(frame, changed, None)
    }
    fn schedule(
        &mut self,
        frame: &Frame,
        changed: bool,
        picture: Option<(&crate::engine::Picture, u8)>,
    ) -> Result<Option<Stats>, String> {
        if changed && self.pending {
            self.replaced += 1;
        }
        self.pending |= changed;
        let mut ack = None;
        if self.busy {
            match self.result.try_recv() {
                Ok(result) => {
                    let mut stats = result?;
                    self.busy = false;
                    stats.replaced = self.replaced;
                    ack = Some(stats);
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => return Err(CLOSED.into()),
            }
        }
        if self.pending {
            // Les pixels de l’écran, les autres sorties et les images intermédiaires
            // restent sur le fil de composition.
            self.pending = false;
            let now = Instant::now();
            let native = self.select(frame, now);
            let direct = if let Some((pic, level)) = picture {
                direct::select(&mut self.direct, frame, pic, level, now)?
            } else {
                Vec::new()
            };
            if native.is_empty() && direct.is_empty() {
                return Ok(ack);
            }
            self.tx
                .as_ref()
                .ok_or(CLOSED)?
                .try_send(Batch {
                    native,
                    direct,
                    generation: self.generation.load(Ordering::Acquire),
                })
                .map_err(|_| CLOSED)?;
            self.busy = true;
        }
        Ok(ack)
    }

    fn select(&mut self, frame: &Frame, now: Instant) -> Frame {
        let mut send = Frame::new();
        for target in &mut self.targets {
            let Some(colors) = frame.get(target.name) else {
                target.last = None;
                target.colors.clear();
                continue;
            };
            if target.colors == *colors
                && target
                    .last
                    .is_some_and(|t| now.saturating_duration_since(t) < REFRESH)
            {
                continue;
            }
            target.last = Some(now);
            target.colors.clone_from(colors);
            send.insert(target.name.to_owned(), colors.clone());
        }
        send
    }

    fn finish(&mut self) -> Result<(), String> {
        // Un seul accusé peut exister. Sa réception n’est jamais nécessaire à
        // l’arrêt. Terminer la transaction déjà partie avant de libérer la session.
        self.closed.store(true, Ordering::Release);
        self.tx.take();
        if let Some(task) = self.task.take() {
            task.join().map_err(|_| CLOSED)?;
            // Un arrêt peut intercaler sa demande après la dernière lecture
            // du moteur. Ne jamais perdre l’erreur du transfert en cours.
            if let Ok(result) = self.result.try_recv() {
                result?;
            }
        }
        Ok(())
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: [&str; 3] = ["gpu", "ram89", "ram91"];

    fn colors(i: u8) -> Frame {
        Frame::from([
            ("gpu".into(), vec![[i; 3]; 4]),
            ("ram89".into(), vec![[i; 3]; 10]),
            ("ram91".into(), vec![[i; 3]; 10]),
            ("keyboard".into(), vec![[i; 3]; 64]),
        ])
    }

    fn until_ack(worker: &mut Worker, frame: &Frame) -> Result<Stats, String> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if let Some(value) = worker.tick(frame, false)? {
                return Ok(value);
            }
            std::thread::yield_now();
        }
        panic!("Missing test response")
    }

    #[test]
    fn only_targets_with_new_colors_are_sent() {
        let (tx, rx) = mpsc::channel();
        let mut w = Worker::launch(ALL, move |f, _| {
            tx.send(f.native.clone()).unwrap();
            Ok(Stats::default())
        })
        .unwrap();
        let mut f = colors(0);
        w.tick(&f, true).unwrap();
        until_ack(&mut w, &f).unwrap();
        let first = rx.try_recv().unwrap();
        assert_eq!(first.len(), 3);
        assert!(!first.contains_key("keyboard"));

        f.get_mut("ram89").unwrap()[9][1] = 1;
        w.tick(&f, true).unwrap();
        until_ack(&mut w, &f).unwrap();
        assert_eq!(
            rx.try_recv().unwrap(),
            Frame::from([("ram89".into(), f["ram89"].clone())])
        );
        f.get_mut("keyboard").unwrap()[0] = [255; 3];
        assert!(w.tick(&f, true).unwrap().is_none());
        assert!(!w.busy);
        assert!(!w.pending);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn duplicate_in_flight_still_returns_the_ack_without_an_extra_transfer() {
        let (started, start) = mpsc::channel();
        let (release, hold) = mpsc::channel();
        let mut w = Worker::launch(ALL, move |_, _| {
            started.send(()).unwrap();
            hold.recv_timeout(Duration::from_secs(2))
                .map_err(|_| "Délai dépassé")?;
            Ok(Stats {
                frames: [4, 1, 1],
                ..Default::default()
            })
        })
        .unwrap();
        let f = colors(4);
        w.tick(&f, true).unwrap();
        start.recv_timeout(Duration::from_secs(2)).unwrap();
        w.tick(&f, true).unwrap();
        release.send(()).unwrap();
        let ack = until_ack(&mut w, &f).unwrap();
        assert_eq!(ack.frames, [4, 1, 1]);
        assert!(!w.busy);
        assert!(!w.pending);
        w.finish().unwrap();
        assert!(start.try_recv().is_err());
    }

    #[test]
    fn stable_colors_refresh_per_target_without_scheduling_idle_frames() {
        let mut w = Worker::launch(ALL, |_, _| panic!("Unexpected send")).unwrap();
        let start = Instant::now();
        let mut writes = [0; 3];
        let mut f = colors(0);
        for i in 0..1200 {
            let time = start + Duration::from_millis(i * 50);
            let update = w.select(&f, time);
            for (n, key) in ALL.iter().enumerate() {
                writes[n] += u32::from(update.contains_key(*key));
            }
        }
        assert_eq!(writes, [60, 60, 60]);
        assert!(w.tick(&f, false).unwrap().is_none());
        assert!(!w.busy);

        let t = start + Duration::from_millis(59_999);
        f.get_mut("gpu").unwrap()[0][0] = 1;
        assert_eq!(w.select(&f, t).keys().collect::<Vec<_>>(), ["gpu"]);
        let refresh = w.select(&f, t + Duration::from_millis(1));
        assert_eq!(refresh.keys().collect::<Vec<_>>(), ["ram89", "ram91"]);
    }

    #[test]
    fn new_source_or_returning_target_resends_even_identical_black() {
        let mut w = Worker::launch(["gpu"], |_, _| panic!("Unexpected send")).unwrap();
        let now = Instant::now();
        let f = colors(0);
        let gpu = Frame::from([("gpu".into(), f["gpu"].clone())]);
        assert_eq!(w.select(&f, now), gpu);
        assert!(w.select(&f, now).is_empty());
        assert!(w.select(&Frame::new(), now).is_empty());
        assert_eq!(w.select(&f, now), gpu);
        let mut output = Output {
            worker: w,
            claims: Default::default(),
            epoch: None,
        };
        output.clear();
        let mut w = output.worker;
        assert_eq!(w.select(&f, now), gpu);
    }

    #[test]
    fn a_still_image_reaches_the_card_again_after_the_recheck_delay() {
        let (card, bus) = crate::evga::tests::card();
        let mut out = Output::card(card).unwrap();
        let pic = crate::engine::Picture::new(0, 0);
        let frame = colors(5);
        let mut send = |late: bool, changed| {
            if late {
                out.worker.targets[0].last = Instant::now().checked_sub(RECHECK + 2 * REFRESH);
            }
            let start = Instant::now();
            let mut ack = out.tick(&frame, changed, &pic, 100, 0).unwrap();
            while out.worker.busy && start.elapsed() < Duration::from_secs(2) {
                ack = out.tick(&frame, false, &pic, 100, 0).unwrap();
            }
            ack.is_some()
        };
        assert!(send(false, true));
        assert!(!send(false, false));
        bus.lock().unwrap().writes.clear();
        assert!(send(true, false));
        assert_eq!(bus.lock().unwrap().writes.len(), 4);
    }

    #[test]
    fn only_recognised_sticks_with_new_colors_get_an_image() {
        let (tx, rx) = mpsc::channel();
        let mut out = Output::memory(0b10, move |stick, colors| {
            tx.send((stick, colors.to_vec())).unwrap();
            Ok(true)
        })
        .unwrap();
        let mut frame = colors(9);
        assert!(out.worker.tick(&frame, true).unwrap().is_none());
        let stats = until_ack(&mut out.worker, &frame).unwrap();
        assert_eq!(stats.frames, [0, 0, 1]);
        frame.get_mut("ram89").unwrap()[0] = [1; 3];
        assert!(out.worker.tick(&frame, true).unwrap().is_none());
        assert!(!out.worker.busy);
        out.finish().unwrap();
        assert_eq!(rx.iter().collect::<Vec<_>>(), [(1, vec![[9; 3]; 10])]);
    }

    #[test]
    fn changing_one_target_does_not_suppress_the_next_color_or_a_return_to_black() {
        let mut w = Worker::launch(ALL, |_, _| panic!("Unexpected send")).unwrap();
        let now = Instant::now();
        let mut f = colors(0);
        assert_eq!(w.select(&f, now).len(), 3);
        for i in 1..=255u8 {
            for value in [i, 0] {
                f.get_mut("ram91").unwrap()[0][2] = value;
                let update = w.select(&f, now);
                assert_eq!(update.len(), 1);
                assert_eq!(update["ram91"], f["ram91"]);
            }
        }
    }

    #[test]
    fn a_blocked_bus_never_queues_the_desktop_and_delivers_the_final_color() {
        let (seen, seen_rx) = mpsc::channel();
        let (release, hold) = mpsc::channel();
        let limit = Duration::from_secs(2);
        let mut count = 0;
        let mut w = Worker::launch(ALL, move |f, _| {
            assert!(f.direct.is_empty());
            assert_eq!(f.native.len(), 3);
            assert!(!f.native.contains_key("keyboard"));
            count += 1;
            seen.send(f.native["ram89"][0][0]).unwrap();
            hold.recv_timeout(limit).unwrap();
            Ok(Stats {
                frames: [count; 3],
                ..Default::default()
            })
        })
        .unwrap();
        assert!(w.tick(&colors(1), true).unwrap().is_none());
        assert_eq!(seen_rx.recv_timeout(limit), Ok(1));
        for i in 2..=100 {
            assert!(w.tick(&colors(i), true).unwrap().is_none());
        }
        release.send(()).unwrap();
        let first = until_ack(&mut w, &colors(100)).unwrap();
        assert_eq!(first.frames, [1; 3]);
        assert_eq!(seen_rx.recv_timeout(limit), Ok(100));
        release.send(()).unwrap();
        let last = until_ack(&mut w, &colors(100)).unwrap();
        assert_eq!(last.frames, [2; 3]);
        assert_eq!(last.replaced, 98);
        drop(w);
        assert_eq!(seen_rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }

    #[test]
    fn a_fault_reaches_the_engine_even_with_a_static_source() {
        let mut w = Worker::launch(ALL, |_, _| Err("Bus indisponible".into())).unwrap();
        let f = colors(1);
        w.tick(&f, true).unwrap();
        assert_eq!(until_ack(&mut w, &f).unwrap_err(), "Bus indisponible");
    }

    #[test]
    fn explicit_stop_reports_an_error_that_arrived_during_cancellation() {
        let (started, wait) = mpsc::channel();
        let mut w = Worker::launch(ALL, move |_, closed| {
            started.send(()).unwrap();
            let until = Instant::now() + Duration::from_secs(2);
            while !closed() {
                assert!(Instant::now() < until);
                std::thread::yield_now();
            }
            Err("Arrêt non confirmé".into())
        })
        .unwrap();
        w.tick(&colors(5), true).unwrap();
        wait.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(w.finish().unwrap_err(), "Arrêt non confirmé");
        assert!(w.finish().is_ok());
    }

    #[test]
    fn switching_source_cancels_remaining_writes_without_ending_the_session() {
        let (sent, seen) = mpsc::channel();
        let (advance, ready) = mpsc::channel();
        let worker = Worker::launch(ALL, move |f, closed| {
            let color = f.native["gpu"][0][0];
            sent.send(color).unwrap();
            if color == 12 {
                ready.recv_timeout(Duration::from_secs(2)).unwrap();
            }
            if !closed() {
                sent.send(200 + color).unwrap();
            }
            Ok(Stats::default())
        })
        .unwrap();
        let mut output = Output {
            worker,
            claims: Default::default(),
            epoch: None,
        };
        output.worker.tick(&colors(12), true).unwrap();
        assert_eq!(seen.recv_timeout(Duration::from_secs(2)), Ok(12));
        output.clear();
        advance.send(()).unwrap();
        until_ack(&mut output.worker, &colors(0)).unwrap();
        output.worker.tick(&colors(13), true).unwrap();
        until_ack(&mut output.worker, &colors(13)).unwrap();
        output.finish().unwrap();
        assert_eq!(seen.try_iter().collect::<Vec<_>>(), [13, 213]);
    }
    #[test]
    fn normal_cancellation_with_no_transfer_is_not_a_disconnect() {
        let mut w = Worker::launch(ALL, |_, _| Ok(Stats::default())).unwrap();
        assert!(w.finish().is_ok());
    }

    #[test]
    fn stop_drops_the_last_color_and_joins_the_active_sender() {
        let (seen, seen_rx) = mpsc::channel();
        let mut w = Worker::launch(ALL, move |f, closed| {
            seen.send(f.native["gpu"][0][0]).unwrap();
            let start = Instant::now();
            while !closed() {
                assert!(start.elapsed() < Duration::from_secs(2));
                std::thread::yield_now();
            }
            seen.send(0).unwrap();
            Ok(Stats::default())
        })
        .unwrap();
        w.tick(&colors(25), true).unwrap();
        assert_eq!(seen_rx.recv_timeout(Duration::from_secs(2)), Ok(25));
        w.tick(&colors(100), true).unwrap();
        drop(w);
        assert_eq!(seen_rx.try_iter().collect::<Vec<_>>(), [0]);
    }
}
