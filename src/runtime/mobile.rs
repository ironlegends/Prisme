//! Typed private-mobile controls for an already-running, locally owned Studio.
use super::*;
use crate::studio::{PALETTES, ZONES};
use serde::Deserialize;
use std::{
    collections::VecDeque,
    sync::{LazyLock, atomic::AtomicBool},
};
use tokio::sync::oneshot;
#[cfg(test)]
pub(crate) mod preview_lab;
#[cfg(feature = "mobile-trust-router")]
pub(crate) mod public_preview;
#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
))]
pub(crate) mod targeted_rgb;

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Action {
    Brightness {
        value: u8,
    },
    Effect {
        index: usize,
    },
    Speed {
        scene: usize,
        value: u8,
    },
    Color {
        scene: usize,
        rgb: Color,
        #[serde(default)]
        slot: u8,
    },
    Orientation {
        scene: usize,
        vertical: bool,
    },
    Palette {
        scene: usize,
        index: u8,
    },
    Power {
        on: bool,
    },
    Pause {
        paused: bool,
    },
    Navigate {
        direction: Direction,
    },
    DeviceBrightness {
        id: String,
        value: u8,
    },
}

impl Action {
    fn look_edit(&self) -> Option<LookEdit> {
        use LookChange::*;
        let (scene, change) = match *self {
            Self::Brightness { value } => (None, Brightness(value)),
            Self::Speed { scene, value } => (Some(scene), Speed(value)),
            Self::Color { scene, rgb, slot } => (Some(scene), Color(rgb, slot)),
            Self::Orientation { scene, vertical } => (Some(scene), Orientation(vertical)),
            Self::Palette { scene, index } => (Some(scene), Palette(index)),
            _ => return None,
        };
        Some(LookEdit { scene, change })
    }
}

struct LookEdit {
    scene: Option<usize>,
    change: LookChange,
}

enum LookChange {
    Brightness(u8),
    Speed(u8),
    Color(Color, u8),
    Orientation(bool),
    Palette(u8),
}

impl LookEdit {
    fn for_scene(self, scene: Scene) -> Result<LookChange, StatusError> {
        if self
            .scene
            .is_some_and(|expected| scene_index(scene).map(|(actual, _)| actual) != Some(expected))
        {
            return Err(StatusError::Busy);
        }
        Ok(self.change)
    }
}

impl LookChange {
    fn apply(self, look: &mut Look) -> Result<(), StatusError> {
        let parameters = Parameters::from_scene(look.scene);
        match self {
            LookChange::Brightness(value) => look.level = bounded(value)?,
            LookChange::Speed(value) if parameters.speed => look.speed = bounded(value)?,
            LookChange::Color(rgb, slot) if slot < parameters.color_count => {
                let mut colors = look.colors();
                colors[usize::from(slot)] = rgb;
                [look.first, look.second] = colors;
            }
            LookChange::Orientation(vertical) if parameters.orientation => look.vertical = vertical,
            LookChange::Palette(index) if !parameters.palettes.is_empty() => {
                [look.first, look.second] = PALETTES
                    .get(usize::from(index))
                    .ok_or(StatusError::Invalid)?
                    .1;
            }
            _ => return Err(StatusError::Invalid),
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Direction {
    Previous,
    Next,
    Random,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub(crate) enum StatusError {
    Invalid = 400,
    Denied = 401,
    Busy = 409,
}

impl StatusError {
    pub(crate) fn status(self) -> u16 {
        self as u16
    }
}

enum PermitHost {
    Windows(Arc<desktop::MobileAccess>),
    #[cfg(test)]
    Synthetic(u64),
}

pub(crate) struct Permit {
    until: Instant,
    host: PermitHost,
    live: Mutex<bool>,
    #[cfg(any(
        feature = "mobile-trust-router",
        all(test, feature = "mobile-trust-preview-lab")
    ))]
    grant_clock: Option<(std::ops::Range<u64>, bool)>,
}

impl Permit {
    pub(crate) fn for_desktop(until: Instant, desktop: Arc<desktop::MobileAccess>) -> Self {
        Self::with_host(until, PermitHost::Windows(desktop))
    }

    #[cfg(test)]
    pub(crate) fn new(until: Instant, epoch: u64) -> Self {
        Self::with_host(until, PermitHost::Synthetic(epoch))
    }

    fn with_host(until: Instant, host: PermitHost) -> Self {
        Self {
            until,
            host,
            live: Mutex::new(true),
            #[cfg(any(
                feature = "mobile-trust-router",
                all(test, feature = "mobile-trust-preview-lab")
            ))]
            grant_clock: None,
        }
    }
    #[cfg(any(
        feature = "mobile-trust-router",
        all(test, feature = "mobile-trust-preview-lab")
    ))]
    pub(crate) fn with_grant_clock(mut self, valid: std::ops::Range<u64>, studio: bool) -> Self {
        self.grant_clock = Some((valid, studio));
        self
    }
    fn epoch(&self) -> u64 {
        match &self.host {
            PermitHost::Windows(desktop) => desktop.epoch(),
            #[cfg(test)]
            PermitHost::Synthetic(epoch) => *epoch,
        }
    }
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(
            test,
            feature = "mobile-trust-router",
            feature = "mobile-trust-panel-lab"
        )
    ))]
    pub(crate) fn is_local_rgb_candidate(
        &self,
        desktop: &Arc<desktop::MobileAccess>,
        until: Instant,
        grant: &std::ops::Range<u64>,
    ) -> bool {
        self.until <= until
            && self
                .grant_clock
                .as_ref()
                .is_some_and(|(valid, studio)| valid == grant && !studio)
            && matches!(&self.host, PermitHost::Windows(active) if Arc::ptr_eq(active, desktop))
    }

    pub(crate) fn revoke(&self) {
        if let Ok(mut live) = self.live.lock() {
            *live = false;
        }
    }
    fn commit<T>(
        &self,
        checked: impl FnOnce(u64) -> bool,
        work: impl FnOnce() -> Result<T, StatusError>,
    ) -> Result<T, StatusError> {
        self.commit_using(desktop::MobileAccess::confirmed, checked, work)
    }

    fn commit_using<T>(
        &self,
        desktop_check: impl FnOnce(&desktop::MobileAccess) -> bool,
        checked: impl FnOnce(u64) -> bool,
        work: impl FnOnce() -> Result<T, StatusError>,
    ) -> Result<T, StatusError> {
        // Keep the lock through an in-memory decision, never a physical send.
        let live = self.live.lock().map_err(|_| StatusError::Denied)?;
        let desktop_ready = || match &self.host {
            PermitHost::Windows(desktop) => desktop_check(desktop),
            #[cfg(test)]
            PermitHost::Synthetic(_) => true,
        };
        if !*live || !desktop_ready() || !checked(self.epoch()) || Instant::now() >= self.until {
            return Err(StatusError::Denied);
        }
        #[cfg(any(
            feature = "mobile-trust-router",
            all(test, feature = "mobile-trust-preview-lab")
        ))]
        if self.grant_clock.as_ref().is_some_and(|(valid, _)| {
            !std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .is_ok_and(|elapsed| valid.contains(&elapsed.as_secs()))
        }) {
            return Err(StatusError::Denied);
        }
        work()
    }
}

#[derive(Clone)]
pub(crate) struct Control {
    tx: mpsc::Sender<Delivery>,
    local_tickets: Arc<AtomicU64>,
    pending: Arc<AtomicBool>,
}

type Reply = Result<Snapshot, StatusError>;

impl Control {
    pub(super) fn new(
        tx: mpsc::Sender<Delivery>,
        local_tickets: Arc<AtomicU64>,
        pending: Arc<AtomicBool>,
    ) -> Self {
        Self {
            tx,
            local_tickets,
            pending,
        }
    }
    pub(crate) fn submit(
        &self,
        action: Action,
        permit: Arc<Permit>,
    ) -> Result<oneshot::Receiver<Reply>, StatusError> {
        self.enqueue(permit.epoch(), |reply, pending| {
            Command::Mobile(Job {
                action,
                permit,
                reply,
                use_by: Instant::now() + Duration::from_secs(1),
                pending,
            })
        })
    }

    fn enqueue<T>(
        &self,
        epoch: u64,
        build: impl FnOnce(oneshot::Sender<T>, Flight) -> Command,
    ) -> Result<oneshot::Receiver<T>, StatusError> {
        if self.pending.swap(true, Ordering::AcqRel) {
            return Err(StatusError::Busy);
        }
        let (reply, response) = oneshot::channel();
        self.tx
            .send(Delivery {
                id: 0,
                ticket: self.local_tickets.load(Ordering::Acquire),
                epoch,
                cmd: build(reply, Flight(self.pending.clone())),
            })
            .map_err(|_| StatusError::Busy)?;
        Ok(response)
    }

    pub(crate) async fn commit(&self, action: Action, permit: Arc<Permit>) -> Reply {
        tokio::time::timeout(Duration::from_millis(1200), self.submit(action, permit)?)
            .await
            .map_err(|_| StatusError::Busy)?
            .map_err(|_| StatusError::Busy)?
    }
}

struct Flight(Arc<AtomicBool>);

impl Drop for Flight {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub(crate) struct Job {
    action: Action,
    permit: Arc<Permit>,
    reply: oneshot::Sender<Reply>,
    use_by: Instant,
    pending: Flight,
}

impl Job {
    fn apply(
        self,
        rt: &mut Runtime,
        sent: &AtomicU64,
        ticket: u64,
        checked: impl FnOnce(u64) -> bool,
    ) -> (Reply, oneshot::Sender<Reply>, Flight) {
        let Self {
            action,
            permit,
            reply,
            use_by,
            pending,
        } = self;
        let result = permit.commit(
            |epoch| !reply.is_closed() && checked(epoch) && Instant::now() < use_by,
            || {
                #[cfg(any(
                    feature = "mobile-trust-router",
                    all(test, feature = "mobile-trust-preview-lab")
                ))]
                if let Some((_, studio)) = &permit.grant_clock
                    && (!rt.view.trusted_outputs_off()
                        || !rt.outputs.is_empty()
                        || rt.sdk.is_some()
                        || rt.card.is_some()
                        || rt.memory.is_some()
                        || rt.lamp.is_some()
                        || (*studio && !crate::local_api::public_scene(rt.look.scene)))
                {
                    return Err(StatusError::Denied);
                }
                if ticket != sent.load(Ordering::Acquire) || ticket != rt.view.completed {
                    return Err(StatusError::Busy);
                }
                rt.apply_mobile(action)
            },
        );
        (result, reply, pending)
    }
    pub(super) fn run(
        self,
        rt: &mut Runtime,
        sent: &AtomicU64,
        ticket: u64,
        revision: &mut u64,
        view: &Mutex<View>,
    ) -> Result<bool, String> {
        let actual = rt.view.source_epoch;
        let (result, reply, pending) = self.apply(rt, sent, ticket, |epoch| actual == epoch);
        let changed = result.is_ok();
        if changed {
            *revision = revision.wrapping_add(1);
            rt.view.mobile.receipt = Some((*revision, ticket));
            *view.lock().map_err(|_| "État inaccessible")? = rt.view.clone();
        }
        drop(pending); // The receiver can now issue its next action after seeing committed state.
        let _ = reply.send(result);
        Ok(changed)
    }
}

#[cfg(feature = "mobile-trust-router")]
#[derive(Clone)]
pub(crate) struct TrustedStudio {
    pub(crate) view: Arc<Mutex<View>>,
    pub(crate) control: Control,
}

#[cfg(feature = "mobile-trust-router")]
impl TrustedStudio {
    pub(crate) fn status(&self, desktop: Option<u64>) -> Result<serde_json::Value, StatusError> {
        let view = self.view.lock().map_err(|_| StatusError::Busy)?;
        if desktop != Some(view.source_epoch)
            || !view.trusted_outputs_off()
            || view.in_queue
            || view.patch.is_some()
        {
            return Err(StatusError::Busy);
        }
        let snapshot = Snapshot::from_view(&view).ok_or(StatusError::Busy)?;
        drop(view);
        Ok(snapshot.trusted_studio())
    }

    pub(crate) async fn edit(
        &self,
        action: public_preview::PublicAction,
        permit: Arc<Permit>,
    ) -> Result<serde_json::Value, StatusError> {
        if !matches!(permit.grant_clock, Some((_, true))) {
            return Err(StatusError::Denied);
        }
        self.control
            .commit(action.0, permit)
            .await
            .map(|s| s.trusted_studio())
    }
}

fn active_desktop(epoch: u64) -> bool {
    desktop::mobile_epoch() == Some(epoch)
}

#[derive(Default)]
pub(super) struct History {
    scenes: VecDeque<Scene>,
    cursor: usize,
}

impl History {
    fn commit(&mut self, scene: Scene, replay: Option<usize>, selected: bool) {
        if !crate::local_api::public_scene(scene) {
            return;
        }
        if let Some(index) = replay {
            debug_assert_eq!(self.scenes.get(index), Some(&scene));
            self.cursor = index;
            return;
        }
        let same = self.scenes.get(self.cursor) == Some(&scene);
        if selected || !same {
            self.scenes.truncate(self.cursor + 1);
        }
        if !same {
            if self.scenes.len() == 32 {
                self.scenes.pop_front();
            }
            self.scenes.push_back(scene);
            self.cursor = self.scenes.len() - 1;
        }
    }

    fn step(&self, scene: Scene, direction: Direction) -> Option<(usize, Scene)> {
        if self.scenes.get(self.cursor) != Some(&scene) {
            return None;
        }
        let index = match direction {
            Direction::Previous => self.cursor.checked_sub(1)?,
            Direction::Next => self.cursor + 1,
            Direction::Random => return None,
        };
        Some((index, *self.scenes.get(index)?))
    }

    fn available(&self) -> [bool; 2] {
        [self.cursor > 0, self.cursor + 1 < self.scenes.len()]
    }
}

#[derive(Clone, Debug)]
pub(super) struct Projection {
    colors: [Color; 2],
    raw_colors: [Color; 2],
    speed: u8,
    vertical: bool,
    levels: [u8; ZONES.len()],
    navigation: [bool; 2],
    pub(super) frozen: Option<Instant>,
    pub(super) receipt: Option<(u64, u64)>,
}

impl Default for Projection {
    fn default() -> Self {
        Self {
            colors: [[0; 3]; 2],
            raw_colors: [[0; 3]; 2],
            speed: 50,
            vertical: false,
            levels: [100; ZONES.len()],
            navigation: [false; 2],
            frozen: None,
            receipt: None,
        }
    }
}

impl Projection {
    pub(super) fn capture(&mut self, look: &Look) {
        self.colors = look.colors();
        self.raw_colors = [look.first, look.second];
        self.speed = look.speed;
        self.vertical = look.vertical;
        self.levels = ZONES.map(|(key, _)| zone_level(look, key));
    }
}

fn zone_level(look: &Look, key: &str) -> u8 {
    look.calibration
        .get(key)
        .map_or(100, |tone| tone.brightness)
}

#[derive(Debug, Serialize)]
pub(crate) struct Device {
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    brightness: u8,
    active: bool,
}

#[derive(Debug, Serialize)]
struct PaletteChoice {
    index: u8,
    name: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Parameters {
    speed: bool,
    color_count: u8,
    orientation: bool,
    palettes: &'static [PaletteChoice],
}

impl Parameters {
    fn from_scene(scene: Scene) -> Self {
        static CHOICES: LazyLock<[PaletteChoice; PALETTES.len()]> = LazyLock::new(|| {
            std::array::from_fn(|i| PaletteChoice {
                index: i as u8,
                name: PALETTES[i].0,
            })
        });
        let dual = scene != Scene::Solid;
        Self {
            speed: scene.animates(),
            color_count: 1 + u8::from(dual),
            // These two renderers fill the entire frame rather than use x/y.
            orientation: !matches!(scene, Scene::Solid | Scene::Breathe),
            palettes: if dual { &CHOICES[..] } else { &[] },
        }
    }
    fn palette(&self, raw_colors: [Color; 2]) -> Option<u8> {
        self.palettes
            .iter()
            .find(|choice| PALETTES[usize::from(choice.index)].1 == raw_colors)
            .map(|choice| choice.index)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    pub(crate) scene: usize,
    scene_name: &'static str,
    pub(crate) brightness: u8,
    pub(crate) paused: bool,
    pub(crate) power: bool,
    speed: u8,
    pub(crate) colors: [Color; 2],
    pub(crate) vertical: bool,
    parameters: Parameters,
    palette: Option<u8>,
    fps: Option<f32>,
    can_previous: bool,
    can_next: bool,
    pub(crate) output: &'static str,
    pub(crate) devices: Vec<Device>,
}

impl Snapshot {
    #[cfg(any(test, feature = "mobile-trust-router"))]
    pub(crate) fn public_preview(&self) -> serde_json::Value {
        serde_json::json!({
            "scene":self.scene,"sceneName":self.scene_name,"brightness":self.brightness,
            "paused":self.paused,"speed":self.speed,"colors":self.colors,
            "vertical":self.vertical,"palette":self.palette,"parameters":&self.parameters,
            "output":self.output, "canPrevious":self.can_previous, "canNext":self.can_next
        })
    }

    #[cfg(feature = "mobile-trust-router")]
    fn trusted_studio(&self) -> serde_json::Value {
        let mut look = Look::default_cover(crate::studio::SCENES[self.scene]);
        look.level = self.brightness;
        look.speed = self.speed;
        [look.first, look.second] = self.colors;
        look.vertical = self.vertical;
        let mut value = self.public_preview();
        value["thumbnail"] = serde_json::json!(public_preview::thumbnail(&look));
        value["target"] = serde_json::json!("studio");
        value
    }

    fn from_view(view: &View) -> Option<Self> {
        if view.pending || view.restoration.is_some() {
            return None;
        }
        let (scene, selected) = scene_index(view.scene)?;
        let parameters = Parameters::from_scene(selected);
        let palette = parameters.palette(view.mobile.raw_colors);
        let paused = view.paused || view.mobile.frozen.is_some();
        let can_navigate = view.permits_mobile(selected, false);
        let fps =
            (!paused && view.fps_ready && view.actual_fps.is_finite() && view.actual_fps >= 0.)
                .then_some(view.actual_fps);
        Some(Self {
            scene,
            scene_name: crate::i18n::english(selected.name()),
            brightness: view.brightness,
            paused,
            power: view.brightness != 0,
            speed: view.mobile.speed,
            colors: view.mobile.colors,
            vertical: view.mobile.vertical,
            parameters,
            palette,
            fps,
            can_previous: can_navigate && view.mobile.navigation[0],
            can_next: can_navigate && view.mobile.navigation[1],
            output: if view.mode == Mode::default() {
                "preview"
            } else {
                "active"
            },
            devices: view.mobile_devices().collect(),
        })
    }
}

fn scene_index(scene: Scene) -> Option<(usize, Scene)> {
    crate::local_api::scenes().find(|&(_, candidate)| candidate == scene)
}

fn bounded(value: u8) -> Result<u8, StatusError> {
    (value <= 100).then_some(value).ok_or(StatusError::Invalid)
}

impl View {
    #[cfg(any(
        feature = "mobile-trust-router",
        all(test, feature = "mobile-trust-preview-lab")
    ))]
    fn trusted_outputs_off(&self) -> bool {
        self.mode == Mode::default() && self.held == Mode::default()
    }

    fn mobile_devices(&self) -> impl Iterator<Item = Device> + '_ {
        ZONES.into_iter().enumerate().filter_map(|(i, (id, name))| {
            let (kind, detected, active) = if id == "govee" {
                let present = self.paired.is_some() && self.mode.rope.enabled();
                ("lan", present, present && !self.reconnecting)
            } else {
                if !self
                    .original
                    .as_ref()
                    .is_some_and(|p| p.zones.get(id).is_some_and(|zone| zone.enabled))
                {
                    return None;
                }
                if id == "gpu" && self.gpu {
                    ("nvidia", true, self.gpu_active())
                } else if let Some(stick) =
                    vengeance::STICKS.iter().find(|s| self.ram && s.key == id)
                {
                    ("smbus", true, self.stick_active(stick))
                } else if self.sdk_active(id) {
                    ("openrgb", true, true)
                } else {
                    let (bit, &(_, model)) = hardware::MODELS
                        .iter()
                        .enumerate()
                        .find(|(_, (device, _))| hardware::keys(*device).contains(&id))?;
                    let active = self.mode.usb & (1 << bit) != 0
                        && self.active.iter().any(|name| name == model);
                    (
                        "usb",
                        active || self.usb.iter().any(|name| name == model),
                        active,
                    )
                }
            };
            detected.then_some(Device {
                id,
                name,
                kind,
                brightness: self.mobile.levels[i],
                active,
            })
        })
    }
    fn permits_mobile(&self, scene: Scene, select: bool) -> bool {
        self.original.is_some()
            && !self.paused
            && !self.pending
            && !self.in_queue
            && self.restoration.is_none()
            && self.patch.is_none()
            && self.held == Mode::default()
            && (crate::local_api::public_scene(scene) || (select && scene.uses_screen()))
    }
    pub(crate) fn mobile_can_select(&self) -> bool {
        self.permits_mobile(self.scene, true) && active_desktop(self.source_epoch)
    }
    pub(crate) fn mobile_snapshot(&self) -> Option<Snapshot> {
        active_desktop(self.source_epoch)
            .then(|| Snapshot::from_view(self))
            .flatten()
    }
    pub(crate) fn reconcile_mobile(&self, look: &mut Look, seen: &mut u64) -> bool {
        let Some((revision, ticket)) = self.mobile.receipt else {
            return false;
        };
        if revision == *seen
            || ticket != self.completed
            || self.in_queue
            || self.source_epoch != desktop::output_epoch()
        {
            return false;
        }
        *seen = revision;
        // Update the remote-controlled fields only. Don't restore older layouts or layer state.
        look.scene = self.scene;
        look.level = self.brightness;
        look.speed = self.mobile.speed;
        look.vertical = self.mobile.vertical;
        [look.first, look.second] = self.mobile.raw_colors;
        for ((key, _), brightness) in ZONES.into_iter().zip(self.mobile.levels) {
            if zone_level(look, key) != brightness {
                look.calibration.entry(key.into()).or_default().brightness = brightness;
            }
        }
        true
    }
}

impl Runtime {
    pub(super) fn commit_mobile_history(&mut self, replay: Option<usize>, selected: bool) {
        self.mobile_history
            .commit(self.look.scene, replay, selected);
        self.view.mobile.navigation = self.mobile_history.available();
    }

    pub(super) fn set_mobile_pause(&mut self, paused: bool) {
        if paused == self.view.mobile.frozen.is_some() {
            return;
        }
        let now = Instant::now();
        if paused {
            self.view.mobile.frozen = Some(now);
        } else if let Some(at) = self.view.mobile.frozen.take() {
            self.clock += now.saturating_duration_since(at.max(self.clock));
        }
        self.settle = self.settle.max(1);
    }

    fn apply_mobile(&mut self, action: Action) -> Reply {
        let select = matches!(&action, Action::Effect { .. });
        if !self.view.permits_mobile(self.look.scene, select) {
            return Err(StatusError::Busy);
        }
        if let Action::Pause { paused } = action {
            self.set_mobile_pause(paused);
            return Snapshot::from_view(&self.view).ok_or(StatusError::Busy);
        }
        let edit = action
            .look_edit()
            .map(|edit| edit.for_scene(self.look.scene))
            .transpose()?;
        let mut look = self.look.clone();
        let play = matches!(&action, Action::Effect { .. } | Action::Navigate { .. });
        let per_device = matches!(&action, Action::DeviceBrightness { .. });
        let mut replay = None;
        match action {
            Action::Effect { index } => {
                look.scene = crate::local_api::scenes()
                    .find(|&(i, _)| i == index)
                    .ok_or(StatusError::Invalid)?
                    .1;
            }
            Action::Power { on } => {
                if !on {
                    look.level = 0;
                } else if look.level == 0 {
                    look.level = self.mobile_level;
                }
            }
            Action::Navigate {
                direction: Direction::Random,
            } => look.scene = shuffle(look.scene)?,
            Action::Navigate { direction } => {
                let (index, scene) = self
                    .mobile_history
                    .step(look.scene, direction)
                    .ok_or(StatusError::Busy)?;
                look.scene = scene;
                replay = Some(index);
            }
            Action::DeviceBrightness { id, value } => {
                let value = bounded(value)?;
                if !self.view.mobile_devices().any(|d| d.id == id && d.active) {
                    return Err(StatusError::Busy);
                }
                look.calibration.entry(id).or_default().brightness = value;
            }
            Action::Pause { .. } => unreachable!(),
            _ => edit.ok_or(StatusError::Invalid)?.apply(&mut look)?,
        }
        self.update_look_untracked(look, false, self.view.source_epoch)
            .map_err(|_| StatusError::Busy)?;
        self.commit_mobile_history(replay, play);
        if per_device {
            self.clear_pending_colors();
        }
        if play {
            self.set_mobile_pause(false);
        }
        Snapshot::from_view(&self.view).ok_or(StatusError::Busy)
    }
}

fn shuffle(current: Scene) -> Result<Scene, StatusError> {
    let options = || crate::local_api::scenes().filter(|&(_, scene)| scene != current);
    let count = options().count();
    let index = crate::studio::shuffled_index(count, None).ok_or(StatusError::Busy)?;
    options()
        .nth(index)
        .map(|(_, scene)| scene)
        .ok_or(StatusError::Busy)
}

#[cfg(test)]
mod tests;
