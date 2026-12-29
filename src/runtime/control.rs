//! Commandes vers le moteur : file, regroupement, refus des demandes périmées, fil de travail et poignée tenue par la fenêtre.
use super::*;

pub enum Command {
    Start(Mode, bool, Scene, Option<Inventory>),
    Acknowledge,
    RefreshDevices,
    Pair(Option<crate::govee::Binding>),
    #[cfg(feature = "mobile-trust-rgb-owner")]
    LightMask(LightMix),
    #[cfg(feature = "mobile-trust-rgb-owner")]
    GoveeLight(bool, Option<u8>),
    /// Fige ou relance l’image en cours sans toucher aux sorties.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    Freeze(bool),
    #[cfg(feature = "mobile-trust-rgb-owner")]
    StartLights(Mode, Scene, Option<Inventory>, LightMix, u8),
    Reference(Option<crate::balance::Patch>),
    Preview,
    Pause,
    Apply(Box<Look>, bool),
    Select(Box<Look>, bool),
    #[cfg(feature = "mobile-studio-remote")]
    Mobile(mobile::Job),
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
    ))]
    TargetedRgb(mobile::targeted_rgb::RgbJob),
    Close,
}

impl Command {
    pub(super) fn edit(&self) -> bool {
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if matches!(
            self,
            Self::LightMask(_) | Self::GoveeLight(..) | Self::Freeze(_)
        ) {
            return true;
        }
        matches!(
            self,
            Self::Apply(..)
                | Self::Select(..)
                | Self::RefreshDevices
                | Self::Pair(_)
                | Self::Reference(_)
        )
    }

    pub(super) fn revoke_input(&self) -> bool {
        matches!(self, Self::Pause | Self::Preview | Self::Close)
    }

    pub(super) fn skip(&self, stale: bool) -> bool {
        stale
            && !self.revoke_input()
            && !matches!(self, Self::Apply(look, _)|Self::Select(look,_) if !look.scene.needs_consent())
    }

    pub(super) fn expected(&self, actual: Scene) -> Result<(), String> {
        if matches!(self, Self::Start(_, _, scene, _) if *scene != actual) {
            Err("Source modifiée. Vérifie la scène et relance la synchronisation.".into())
        } else {
            Ok(())
        }
    }
}

impl Runtime {
    pub(super) fn prepare_delivery(&mut self, cmd: &Command, stale: bool, epoch: u64) -> bool {
        if self.prepare_command(cmd, stale) {
            return true;
        }
        // Edits, stop and pause remain safe. Never carry an authorization across sessions.
        let sensitive = matches!(
            cmd,
            Command::Start(..)
                | Command::Preview
                | Command::Reference(Some(_))
                | Command::Pair(Some(_))
        ) || matches!(cmd,Command::Apply(l,_) | Command::Select(l,_) if l.scene.needs_consent());
        if sensitive && epoch != desktop::output_epoch() {
            self.release_inputs();
            let message = self
                .stop()
                .err()
                .unwrap_or_else(|| "Bureau indisponible, sorties annulées.".into());
            self.view.interrupted(message, true);
            self.view.paused = true;
            self.view.pending = false;
            return true;
        }
        false
    }
    pub(super) fn prepare_command(&mut self, cmd: &Command, stale: bool) -> bool {
        let skip = before_dispatch(self.view.blocks(cmd), cmd, stale, || {
            self.release_inputs();
            self.view.paused = true;
        });
        if skip && cmd.revoke_input() {
            // Une alerte apparue après le clic empêche de rouvrir l’aperçu.
            // L’arrêt des contrôleurs PC, lui, reste obligatoire.
            self.view.held = Mode::default();
            if let Err(e) = self.stop() {
                self.view.alert = Some(e);
            }
        }
        skip
    }
}

// L'arrêt des entrées est indépendant de l'état et de la file des sorties.
pub(super) fn before_dispatch(
    blocked: bool,
    cmd: &Command,
    stale: bool,
    revoke: impl FnOnce(),
) -> bool {
    if cmd.revoke_input() {
        revoke();
    }
    blocked || cmd.skip(stale)
}

pub struct UiControl {
    pub(super) view: Arc<Mutex<View>>,
    pub(super) tx: mpsc::Sender<Delivery>,
    pub(super) sent: Arc<AtomicU64>,
    #[cfg(feature = "mobile-studio-remote")]
    pub(super) mobile_busy: Arc<std::sync::atomic::AtomicBool>,
    pub(super) latest: Arc<AtomicU64>,
    pub(super) demand: Arc<AtomicU8>,
    pub(super) join: Option<thread::JoinHandle<Result<(), String>>>,
}

pub(super) fn revision(latest: &AtomicU64, cmd: &Command) -> u64 {
    if cmd.edit() {
        latest.load(Ordering::SeqCst)
    } else {
        latest.fetch_add(1, Ordering::SeqCst) + 1
    }
}

impl UiControl {
    pub fn new() -> Self {
        Self::spawn(Scene::Screen)
    }

    pub fn held(scene: Scene) -> Self {
        Self::spawn(scene)
    }

    fn spawn(initial: Scene) -> Self {
        let (tx, rx) = mpsc::channel();
        let view = Arc::new(Mutex::new(View {
            info: "Lecture du profil…".into(),
            brightness: 100,
            scene: initial,
            paused: initial.retired(),
            ..Default::default()
        }));
        let shared = view.clone();
        let latest = Arc::new(AtomicU64::new(0));
        let generation = latest.clone();
        let demand = Arc::new(AtomicU8::new(PREVIEW));
        let show = demand.clone();
        let sent = Arc::new(AtomicU64::new(0));
        #[cfg(feature = "mobile-studio-remote")]
        let worker_sent = sent.clone();
        let join = thread::spawn(move || {
            let result = worker(
                rx,
                &shared,
                &generation,
                &show,
                initial,
                #[cfg(feature = "mobile-studio-remote")]
                &worker_sent,
            );
            if let Err(e) = &result
                && let Ok(mut v) = shared.lock()
            {
                v.info = e.clone();
                v.mode = Mode::default();
                v.paused = true;
                v.pending = false;
            }
            result
        });
        Self {
            view,
            tx,
            sent,
            #[cfg(feature = "mobile-studio-remote")]
            mobile_busy: Default::default(),
            latest,
            demand,
            join: Some(join),
        }
    }

    #[cfg(feature = "mobile-studio-transport")]
    pub fn mobile_view(&self) -> Arc<Mutex<View>> {
        self.view.clone()
    }

    #[cfg(feature = "mobile-studio-remote")]
    pub(crate) fn mobile_lighting(&self) -> mobile::Control {
        mobile::Control::new(self.tx.clone(), self.sent.clone(), self.mobile_busy.clone())
    }

    pub fn snapshot(&self) -> View {
        let mut v = self.view.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // A stale snapshot can outlive a slow device teardown or a modal window.
        if v.source_epoch != desktop::output_epoch() {
            v.preview = Arc::default();
            v.preview_at = None;
            v.raw_preview = Arc::default();
            v.samples.clear();
            v.patch = None;
        }
        v.in_queue = v.completed != self.sent.load(Ordering::Acquire);
        v
    }

    pub fn visible(&self, foreground: bool, show: bool, raw: bool) {
        let request = if raw {
            RAW
        } else if show {
            PREVIEW
        } else if foreground {
            STATUS
        } else {
            IDLE
        };
        self.demand.store(request, Ordering::Release);
    }

    pub fn send(&self, c: Command) {
        self.send_at(c, desktop::output_epoch());
    }

    pub fn send_at(&self, c: Command, epoch: u64) {
        let id = revision(&self.latest, &c);
        let ticket = self.sent.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let _ = self.tx.send(Delivery {
            id,
            ticket,
            cmd: c,
            epoch,
        });
    }

    pub fn finish(&mut self) -> Result<(), String> {
        if let Some(j) = self.join.take() {
            self.send(Command::Close);
            j.join()
                .map_err(|_| "Le moteur s’est arrêté de façon inattendue.".to_string())??;
        }
        Ok(())
    }
}

impl Drop for UiControl {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

pub(super) const IDLE: u8 = 0;

pub(super) const STATUS: u8 = 1;

pub(super) const PREVIEW: u8 = 2;

pub(super) const RAW: u8 = 3;

pub(super) fn may_idle(demand: u8, v: &View) -> bool {
    demand == IDLE
        && v.mode == Mode::default()
        && !v.pending
        && !v.paused
        && !v.scene.needs_consent()
}

pub(super) struct Delivery {
    pub(super) id: u64,
    pub(super) ticket: u64,
    pub(super) cmd: Command,
    pub(super) epoch: u64,
}

// Les curseurs envoient des instantanés complets. Ne fusionner que les éditions
// consécutives de la même source, sans décision de consentement ni saut de piste.
pub(super) fn coalesce(
    mut first: Delivery,
    rx: &mpsc::Receiver<Delivery>,
    held: &mut Option<Delivery>,
) -> Delivery {
    let target = match &first.cmd {
        Command::Apply(l, false) if !l.scene.needs_consent() => (l.scene, l.display),
        _ => return first,
    };
    for _ in 0..64 {
        let Ok(next) = rx.try_recv() else { break };
        if first.id == next.id
            && first.epoch == next.epoch
            && matches!(&next.cmd,Command::Apply(l,false) if (l.scene,l.display)==target)
        {
            first = next;
        } else {
            *held = Some(next);
            break;
        }
    }
    first
}

pub(super) fn worker(
    rx: mpsc::Receiver<Delivery>,
    view: &Mutex<View>,
    latest: &AtomicU64,
    demand: &AtomicU8,
    initial: Scene,
    #[cfg(feature = "mobile-studio-remote")] sent: &AtomicU64,
) -> Result<(), String> {
    let mut rt = Runtime::preview();
    if initial.retired() {
        rt.look.scene = initial;
        rt.view.scene = initial;
        rt.view.paused = true;
    }
    #[cfg(feature = "mobile-studio-remote")]
    rt.commit_mobile_history(None, false);
    #[cfg(feature = "mobile-studio-remote")]
    let mut remote_revision = 0u64;
    let mut active_id = 0;
    let mut next = Instant::now();
    let mut publish = Instant::now();
    let mut retry = Instant::now();
    let mut parked = false;
    let mut held = None;
    loop {
        let now = Instant::now();
        let requested = demand.load(Ordering::Acquire);
        let showing = requested >= PREVIEW;
        let idle = may_idle(requested, &rt.view);
        if idle != parked {
            if idle {
                rt.park_preview();
            } else {
                next = now;
                retry = now;
            }
            parked = idle;
            publish = now;
        }
        // Une nouvelle demande d’image ou le passage à la source brute réveille le rendu.
        if showing && requested > rt.demand {
            publish = now;
            next = now;
        }
        rt.demand = requested;
        if !parked
            && active_id == latest.load(Ordering::SeqCst)
            && !rt.view.paused
            && now >= next.max(retry)
        {
            let interval = Duration::from_secs_f64(1. / rt.view.rate as f64);
            next += interval;
            if next < now {
                next = now + interval;
            }
            if let Err(e) = rt.tick() {
                let active = rt.view.mode != Mode::default();
                let private = rt.look.scene.needs_consent();
                rt.release_inputs();
                let end = rt.stop();
                rt.view
                    .interrupted(end.err().unwrap_or(e), active || private);
                rt.view.paused = private;
                retry = Instant::now() + Duration::from_secs(2);
                publish = now;
            }
        }
        if now >= publish {
            *view.lock().map_err(|_| "État de la fenêtre indisponible")? = rt.published_view();
            publish = now + Duration::from_millis(if showing { 15 } else { 500 });
        }
        let delay = if parked {
            Duration::from_millis(100)
        } else if rt.view.paused {
            Duration::from_secs(60)
        } else {
            next.max(retry).saturating_duration_since(Instant::now())
        };
        let Delivery {
            id,
            ticket,
            cmd,
            epoch,
        } = match held.take().map_or_else(|| rx.recv_timeout(delay), Ok) {
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_)
            | Ok(Delivery {
                cmd: Command::Close,
                ..
            }) => break,
            Ok(c) => coalesce(c, &rx, &mut held),
        };
        #[cfg(feature = "mobile-studio-remote")]
        let cmd = match cmd {
            Command::Mobile(job) => {
                if job.run(&mut rt, sent, ticket, &mut remote_revision, view)? {
                    next = Instant::now();
                }
                continue;
            }
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
            ))]
            Command::TargetedRgb(job) => {
                job.run(&mut rt, sent, ticket, || {});
                continue;
            }
            other => other,
        };
        // Appliquer le masque avec la connexion. Une commande Start annule les éditions en attente.
        #[cfg(feature = "mobile-trust-rgb-owner")]
        let (cmd, initial_lights) = match cmd {
            Command::StartLights(mode, scene, checked, mask, level) => (
                Command::Start(mode, mode.rope.enabled(), scene, checked),
                Some((mask, level)),
            ),
            other => (other, None),
        };
        let cancelled = || id != latest.load(Ordering::SeqCst);
        let stale = cancelled();
        let edit = cmd.edit();
        if !stale && !edit {
            active_id = id;
        }
        // Une commande d’arrêt déjà en file ne peut pas acquitter une alerte
        // produite pendant l'annulation. Seul le bouton dédié le peut.
        let skip = rt.prepare_delivery(&cmd, stale, epoch);
        if skip {
            rt.view.completed = ticket;
        }
        if cmd.revoke_input() || skip {
            *view.lock().map_err(|_| "État inaccessible")? = rt.published_view();
        }
        if skip {
            continue;
        }
        if matches!(cmd, Command::Start(..)) {
            let mut v = view.lock().map_err(|_| "État inaccessible")?;
            v.pending = true;
            v.info = "Vérification des sorties… Arrêter annule la demande.".into();
        }
        let source = rt.preview_source();
        let result = match cmd {
            Command::Acknowledge => {
                rt.view.acknowledge();
                Ok(())
            }
            Command::Pause => {
                rt.view.retain_for_pause();
                rt.view.info = "Capture et sorties arrêtées.".into();
                rt.stop()
            }
            #[cfg(feature = "mobile-trust-rgb-owner")]
            Command::GoveeLight(on, level) => rt.govee_light(on, level, cancelled),
            #[cfg(feature = "mobile-trust-rgb-owner")]
            Command::Freeze(on) => {
                rt.set_mobile_pause(on);
                Ok(())
            }
            #[cfg(feature = "mobile-trust-rgb-owner")]
            Command::LightMask(mask) => {
                rt.view.phone_outputs = true;
                rt.view.lights = mask;
                rt.settle = rt.settle.max(1);
                Ok(())
            }
            Command::Pair(binding) => {
                if rt.view.mode.rope.enabled() || rt.view.restoration.is_some() {
                    Err("Arrêter".into())
                } else {
                    rt.bind_lamp(binding);
                    rt.view.lamp_issue.clone().map_or(Ok(()), Err)
                }
            }
            Command::RefreshDevices => hardware::inventory().map(|list| {
                rt.view.usb = available(&list, &rt.p);
                rt.view.info = format!(
                    "Inventaire actualisé  ·  {} contrôleurs USB détectés",
                    rt.view.usb.len()
                );
            }),
            Command::Apply(look, consent) => rt.update_look(*look, consent, false, epoch),
            Command::Select(look, consent) => {
                rt.reference(None, Instant::now());
                rt.update_look(*look, consent, true, epoch)
            }
            Command::Reference(patch) => {
                rt.reference(patch, Instant::now());
                Ok(())
            }
            #[cfg(feature = "mobile-trust-rgb-owner")]
            Command::StartLights(..) => unreachable!("converted before dispatch"),
            Command::Preview | Command::Start(..) => {
                #[cfg(feature = "mobile-trust-rgb-owner")]
                if let Some((mask, level)) = initial_lights
                    && cmd.expected(rt.look.scene).is_ok()
                {
                    rt.view.phone_outputs = true;
                    rt.view.lights = mask;
                    rt.look.level = level;
                }
                #[cfg(feature = "mobile-trust-rgb-owner")]
                if initial_lights.is_none() {
                    rt.view.phone_outputs = false;
                    // Le PC rallume ce qu’il a choisi, même éteint plus tôt par le téléphone.
                    rt.view.lights.muted = 0;
                }
                rt.reconnect(cmd, epoch, cancelled)
            }
            #[cfg(feature = "mobile-studio-remote")]
            Command::Mobile(_) => unreachable!("acknowledged before regular native commands"),
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
            ))]
            Command::TargetedRgb(_) => {
                unreachable!("separate RGB handoff before normal tick dispatch")
            }
            Command::Close => break,
        };
        let source_changed = result.is_ok() && source != rt.preview_source();
        if let Err(e) = result {
            if !edit && rt.look.scene.needs_consent() {
                rt.release_inputs();
                rt.view.paused = true;
            }
            rt.view.alert = Some(e.clone());
            rt.view.info = e;
        }
        rt.view.completed = ticket;
        *view.lock().map_err(|_| "État inaccessible")? = rt.published_view();
        if !edit || source_changed {
            next = Instant::now();
            retry = next;
        }
    }
    rt.release_inputs();
    rt.stop()?;
    rt.view.finish()
}
