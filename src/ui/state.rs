//! État de la fenêtre et fil des capteurs. Rien n’est enregistré ici sans demande.
use super::*;
use crate::cooling::{Cooling, Curve};
use crate::monitor::{Metrics, Monitor};
use crate::rules::{Action, Book, Matcher, Rule, Trigger};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

pub(super) const SENSOR_HISTORY_GAP_S: u64 = 3;
pub(super) const SENSOR_HISTORY_CAPACITY: usize = 90;

pub enum Job {
    Sample(bool),
    Processes(crate::rules::Scan, Sender<crate::rules::Scan>),
    Cooling,
    ImportFans(std::path::PathBuf),
    Export(cooling::Installed, String, Vec<[f32; 2]>, Vec<[f32; 2]>),
    Finish,
}
enum Answer {
    Cooling(Result<Box<Cooling>, String>),
    Notice(String),
}
#[derive(Default)]
pub struct SensorLog {
    pub archive: crate::history::History,
    recent: VecDeque<(u64, Metrics)>,
    #[cfg(feature = "mobile-studio-remote")]
    mobile_latest: Option<(Instant, Metrics)>,
    cleared: Option<Instant>,
}
impl SensorLog {
    fn record(&mut self, began: Instant, time: u64, reading: Metrics) {
        if self.cleared.is_some_and(|t| began <= t) {
            return;
        }
        self.archive.push(time, &reading);
        #[cfg(feature = "mobile-studio-remote")]
        {
            self.mobile_latest = Some((began, reading.clone()));
        }
        if self.recent.len() >= 90 {
            self.recent.pop_front();
        }
        self.recent.push_back((time, reading));
    }
    #[cfg(feature = "mobile-studio-remote")]
    fn mobile_at(&self, now: Instant) -> Option<Metrics> {
        let (at, reading) = self.mobile_latest.as_ref()?;
        (now.checked_duration_since(*at)? < Duration::from_secs(SENSOR_HISTORY_GAP_S))
            .then(|| reading.clone())
    }
    pub fn clear(&mut self, when: Instant) {
        self.cleared = Some(when);
        self.recent.clear();
        self.archive.clear();
        #[cfg(feature = "mobile-studio-remote")]
        {
            self.mobile_latest = None;
        }
    }
}
pub struct Sensors {
    log: Arc<Mutex<SensorLog>>,
    tx: Sender<Job>,
    rx: Receiver<Answer>,
    join: Option<thread::JoinHandle<()>>,
    active: bool,
}
impl Sensors {
    pub fn log(&self) -> MutexGuard<'_, SensorLog> {
        self.log.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn new() -> Self {
        let (tx, jobs) = channel();
        let (send, rx) = channel();
        let log = Arc::new(Mutex::new(SensorLog::default()));
        let samples = log.clone();
        let join = thread::spawn(move || {
            let mut monitor = None;
            let mut next = Instant::now();
            loop {
                let delay = if monitor.is_some() {
                    next.saturating_duration_since(Instant::now())
                } else {
                    Duration::from_secs(86400)
                };
                let result = match jobs.recv_timeout(delay) {
                    Err(RecvTimeoutError::Disconnected) | Ok(Job::Finish) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        if let Some(sensor) = monitor.as_mut() {
                            // Les appels aux pilotes ne tiennent jamais le verrou du tableau.
                            let began = Instant::now();
                            let reading = Monitor::sample_instruments(sensor);
                            samples.lock().unwrap_or_else(|e| e.into_inner()).record(
                                began,
                                dashboard::now(),
                                reading,
                            );
                            next = Instant::now() + Duration::from_secs(1);
                        }
                        continue;
                    }
                    Ok(Job::Processes(scan, reply)) => {
                        scan.run(reply);
                        continue;
                    }
                    Ok(Job::Sample(v)) => {
                        monitor = if v { Some(Monitor::new()) } else { None };
                        next = Instant::now();
                        continue;
                    }
                    Ok(Job::Cooling) => {
                        let _ = send.send(Answer::Cooling(cooling::load().map(Box::new)));
                        continue;
                    }
                    Ok(Job::ImportFans(path)) => {
                        let _ =
                            send.send(Answer::Cooling(cooling::import(Some(&path)).map(Box::new)));
                        continue;
                    }
                    Ok(Job::Export(current, name, initial, edited)) => {
                        cooling::export_points(&current, &name, &initial, &edited).map(|path| {
                            format!(
                                "Copie créée dans Prisme\\Ventilation · {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            )
                        })
                    }
                };
                let _ = send.send(Answer::Notice(result.unwrap_or_else(|e| e)));
            }
        });
        Self {
            log,
            tx,
            rx,
            join: Some(join),
            active: false,
        }
    }
    #[cfg(feature = "mobile-studio-remote")]
    pub fn mobile_feed(&self) -> impl Fn() -> Option<Metrics> + Send + Sync + 'static {
        let log = self.log.clone();
        move || log.try_lock().ok()?.mobile_at(Instant::now())
    }
    pub(super) fn scan(&self, scan: crate::rules::Scan, reply: Sender<crate::rules::Scan>) {
        let _ = self.tx.send(Job::Processes(scan, reply));
    }
    pub fn watch(&mut self, wanted: bool) {
        if self.active != wanted {
            self.active = wanted;
            let _ = self.tx.send(Job::Sample(wanted));
        }
    }
}
impl Drop for Sensors {
    fn drop(&mut self) {
        let _ = self.tx.send(Job::Finish);
        if let Some(h) = self.join.take() {
            let _ = h.join();
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum FanView {
    #[default]
    Cards,
    Editor,
    Local,
    Channel(usize),
    Simulation(usize),
    TimeAverage(usize, i32),
    Settings,
}
impl FanView {
    pub(super) fn average_duration(self, i: usize) -> Option<i32> {
        match self {
            Self::TimeAverage(channel, seconds) if channel == i => Some(seconds),
            _ => None,
        }
    }

    pub(super) fn close_time_average(&mut self) {
        if let Self::TimeAverage(i, _) = *self {
            *self = Self::Simulation(i);
        }
    }
}
#[derive(Default)]
pub struct Cooler {
    #[cfg(prisme_live)]
    pub tuner: Option<instruments::Tuner>,
    #[cfg(prisme_live)]
    pub deck: instruments::Deck,
    pub local: instruments::Workshop,
    pub plans: instruments::Plans,
    pub sim_tab: usize,
    pub card_step: Option<[i32; 2]>,
    pub data: Option<Cooling>,
    pub issue: String,
    pub curve: usize,
    pub point: usize,
    pub view: FanView,
    pub show_hidden: bool,
    pub channel_page: usize,
    pub expanded: std::collections::BTreeSet<usize>,
    pub curve_page: usize,
    pub section: usize,
    // Le nombre de lignes change au redimensionnement. La navigation part
    // toujours de la page effectivement visible au dernier dessin.
    pub detail_page: std::cell::Cell<usize>,
    pub drafts: std::collections::BTreeMap<(usize, usize), instruments::Simulation>,
    pub points: Vec<[f32; 2]>,
    pub busy: bool,
}
impl Cooler {
    /// Seuls les profils importés montrent les relevés du moniteur : les vues actives lisent le moteur
    /// de ventilation. NVML reste en mémoire jusqu’à la fermeture, même après son arrêt.
    fn shows_sensors(&self) -> bool {
        #[cfg(prisme_live)]
        if self.tuner.is_some() || self.deck.visible() {
            return false;
        }
        self.data.as_ref().is_some_and(|data| !data.demo)
    }
    pub fn selected(&self) -> Option<&Curve> {
        self.data.as_ref()?.curves.get(self.curve)
    }
    pub fn modified(&self) -> bool {
        self.selected().is_some_and(|c| c.points != self.points)
    }
    pub fn editable(&self) -> bool {
        self.selected()
            .is_some_and(|c| self.data.as_ref().is_some_and(|d| d.can_export(&c.name)))
    }
    pub fn refresh(&mut self, answer: Result<Cooling, String>) {
        self.busy = false;
        match answer {
            Ok(data) => {
                self.drafts.clear();
                self.plans = instruments::Plans::read();
                self.issue = data.notice.clone();
                self.data = Some(data);
                self.profile_changed();
            }
            Err(e) => {
                self.issue = e;
            }
        }
    }
    pub fn profile_changed(&mut self) {
        self.view = FanView::Cards;
        self.expanded.clear();
        self.channel_page = 0;
        self.curve_page = 0;
        self.section = 0;
        self.sim_tab = 0;
        self.card_step = None;
        self.restore_simulations();
        self.detail_page.set(0);
        self.curve = 0;
        if let Some(d) = &self.data {
            self.show_hidden = d.settings["MainWindow"]["ShowHiddenCards"]
                .as_bool()
                .unwrap_or(false);
            self.curve = d
                .curves
                .iter()
                .position(|c| d.can_export(&c.name))
                .unwrap_or(0);
        }
        self.reset();
    }
    pub fn reset(&mut self) {
        self.points = self
            .selected()
            .map(|c| c.points.clone())
            .unwrap_or_default();
        self.point = self
            .points
            .iter()
            .position(|p| p[1] > 0. && p[1] < 100.)
            .unwrap_or(0);
    }
    pub fn set_point(&mut self, value: f32) {
        if !self.editable() {
            return;
        }
        let i = self.point;
        if let Some([_, floor]) = self.selected().and_then(|c| c.points.get(i)).copied()
            && floor > 0.
            && let Some(p) = self.points.get_mut(i)
        {
            p[1] = value.round().clamp(floor, 100.);
        }
    }
}
pub const TRIGGERS: [(Trigger, &str, &str); 9] = [
    (
        Trigger::Foreground,
        "Premier plan",
        "Nom de l’application, par exemple jeu.exe",
    ),
    (
        Trigger::Start,
        "Lancement",
        "Nom de l’application, par exemple jeu.exe",
    ),
    (
        Trigger::Exit,
        "Fermeture",
        "Nom de l’application, par exemple jeu.exe",
    ),
    (Trigger::Idle, "Inactivité", "Durée en secondes"),
    (Trigger::Resume, "Retour au clavier", "Durée en secondes"),
    (
        Trigger::Clock,
        "Heure locale",
        "Heure au format 24 h, par exemple 18:30",
    ),
    (Trigger::Shortcut, "Raccourci", "Ctrl + Alt + 1–9 / F1–F11"),
    (
        Trigger::Power,
        "Alimentation",
        "AC = secteur · DC = batterie",
    ),
    (
        Trigger::BatteryBelow,
        "Batterie faible",
        "Seuil de batterie de 1 à 100 %",
    ),
];
pub fn action_name(action: Action, library: &Library) -> String {
    match action {
        Action::Next => "Scène suivante".into(),
        Action::Previous => "Scène précédente".into(),
        Action::Scene(i) => SCENES
            .get(i)
            .map(|s| s.name())
            .unwrap_or("Scène absente")
            .into(),
        Action::Saved(i) => library
            .profile(i)
            .map(|s| format!("Profil · {}", s.name))
            .unwrap_or("Profil retiré".into()),
        Action::TogglePlaylist => "Alterner la lecture".into(),
        Action::Level(n) => format!("Intensité {n} %"),
        Action::Pause => "Mettre en pause".into(),
        Action::Media(i) => [
            "Lecture ou pause média",
            "Piste précédente",
            "Piste suivante",
            "Couper ou rétablir le son",
        ]
        .get(i as usize)
        .unwrap_or(&"Média")
        .to_string(),
    }
}
pub fn rule_name(r: &Rule) -> String {
    if r.name.is_empty() {
        rule_trigger(r)
    } else {
        r.name.clone()
    }
}
pub fn rule_trigger(r: &Rule) -> String {
    let trigger = TRIGGERS
        .iter()
        .find(|a| a.0 == r.trigger)
        .map(|a| a.1)
        .unwrap_or_default();
    format!("{trigger} · {}", r.value)
}
#[derive(Default)]
pub struct Automation {
    pub layers: Vec<Book>,
    pub layer: usize,
    pub index: usize,
    pub trigger: usize,
    pub editing: Option<usize>,
    pub draft: crate::rules::Editor,
    pub managing: bool,
    pub active: bool,
    pub matcher: Matcher,
    pub playback: crate::rules::Playback,
    pub registered: Vec<i32>,
    pub invalid: bool,
}
impl Automation {
    pub fn reset_editor(&mut self) {
        self.draft = Default::default();
        self.editing = None;
        self.managing = false;
    }
    pub fn load() -> Self {
        match studio::folder(false).and_then(|folder| crate::rules::files::load(&folder)) {
            Ok(layers) => Self {
                layers,
                ..Self::default()
            },
            Err(_) => Self {
                layers: vec![Book::default()],
                invalid: true,
                ..Self::default()
            },
        }
    }
    pub fn save(&self) -> Result<(), String> {
        reject_if(self.invalid, "Fichier de macros invalide")?;
        crate::rules::files::save(&studio::folder(true)?, &self.layers)
    }
    pub fn book(&self) -> &Book {
        &self.layers[self.layer]
    }
    #[cfg(test)]
    pub fn selected(&self) -> Option<&Rule> {
        self.book().rules.get(self.index)
    }
    pub(super) fn visible_rules<'a>(
        &'a self,
        lib: &'a Library,
    ) -> impl Iterator<Item = (usize, &'a Rule)> {
        self.book()
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| !rule.retired(lib))
    }
    pub(super) fn visible_selected<'a>(&'a self, lib: &'a Library) -> Option<(usize, &'a Rule)> {
        self.book()
            .rules
            .get(self.index)
            .filter(|rule| !rule.retired(lib))
            .map(|rule| (self.index, rule))
            .or_else(|| self.visible_rules(lib).next())
    }
    pub fn actions(&self, lib: &Library) -> Vec<Action> {
        let mut v = vec![
            Action::Next,
            Action::Previous,
            Action::TogglePlaylist,
            Action::Pause,
        ];
        v.extend(
            SCENES.iter().enumerate().filter_map(|(i, s)| {
                (!s.needs_consent() && !s.retired()).then_some(Action::Scene(i))
            }),
        );
        v.extend(lib.automatic_profiles().map(|(i, _)| Action::Saved(i)));
        v.extend((0..=10).map(|n| Action::Level(n * 10)));
        if TRIGGERS[self.trigger].0 == Trigger::Shortcut && self.draft.steps.len() == 1 {
            v.extend((0..4).map(Action::Media));
        }
        v
    }
}
pub struct Desk {
    pub preferences: settings::Settings,
    pub lan: crate::lan::Session,
    pub govee: super::lan::Search,
    pub page: u8,
    pub history_pages: VecDeque<u8>,
    pub studio: workbench::Studio,
    pub gallery: usize,
    pub original: bool,
    pub mode: Mode,
    pub look: Look,
    pub zone: usize,
    pub segment: usize,
    pub note: String,
    pub lib: Library,
    pub lib_error: bool,
    pub collection: usize,
    pub playlist: bool,
    pub interval: u64,
    pub shuffle: bool,
    pub next: Instant,
    pub playhead: Option<usize>,
    pub rules: Automation,
    pub cooler: Cooler,
    pub history: VecDeque<Metrics>,
    pub last_sample: Option<u64>,
    pub monitor_background: bool,
    pub alert_test: Option<(u8, usize, crate::history::Metric, Instant)>,
    pub focus_card: usize,
    pub apps: instruments::Panel,
    pub sensors: Sensors,
    pub openrgb: openrgb_panel::Probe,
    /// Question de Windows en cours pour l’éclairage de la RAM.
    pub memory: Option<std::thread::JoinHandle<Result<(), String>>>,
    pub drag: Option<Drag>,
}
#[derive(Clone, Copy)]
pub enum Drag {
    Paint(usize),
    Mask(Pt),
    Knot(usize, Pt),
    Card((usize, [Area; 4])),
    Place(crate::ui::devices::Move),
    Graph,
    Crop([i32; 2]),
}
impl Drag {
    pub fn uses_release_position(&self) -> bool {
        use Drag::*;
        matches!(self, Place(_) | Knot(..) | Paint(_) | Card(_) | Crop(_))
    }
}
impl Desk {
    pub fn stop_aux(&mut self) {
        self.rules.matcher = Matcher::default();
        self.rules.playback.stop();
        self.lan.stop();
    }
    pub fn auxiliary_active(&self) -> bool {
        self.lan.active()
    }

    pub fn needs_sensors(&self, visible: bool, lab: bool) -> bool {
        self.monitor_background
            || visible
                && match self.page {
                    4 => !self.preferences.signal_view && self.cooler.shows_sensors() && !lab,
                    5 => true,
                    _ => false,
                }
    }

    pub fn new() -> Self {
        let lib = Library::load();
        let (preferences, imported, warning) = settings::Settings::load();
        let note = warning
            .or_else(|| lib.as_ref().err().cloned())
            .unwrap_or_default();
        let mut look = lib
            .as_ref()
            .ok()
            .and_then(|lib| lib.startup.as_deref().cloned())
            .or(imported)
            .unwrap_or_default();
        if cfg!(feature = "mobile-studio-pilot")
            && !look.scene.retired()
            && !crate::local_api::public_scene(look.scene)
        {
            look.scene = Scene::Aurora;
        }
        let mut desk = Self {
            preferences,
            lan: Default::default(),
            govee: Default::default(),
            page: 0,
            history_pages: VecDeque::new(),
            studio: workbench::Studio::new(),
            gallery: 0,
            original: false,
            mode: Mode {
                usb: 31,
                gpu: crate::evga::present(),
                ..Mode::default()
            },
            look,
            zone: 0,
            segment: 0,
            note,
            lib_error: lib.is_err(),
            lib: lib.unwrap_or_default(),
            collection: 0,
            playlist: false,
            interval: 30,
            shuffle: false,
            next: Instant::now(),
            playhead: None,
            rules: Automation::load(),
            cooler: Cooler {
                local: instruments::Workshop::read(),
                ..Default::default()
            },
            history: VecDeque::new(),
            last_sample: None,
            monitor_background: false,
            alert_test: None,
            focus_card: 0,
            apps: Default::default(),
            sensors: Sensors::new(),
            openrgb: openrgb_panel::Probe::new(),
            memory: None,
            drag: None,
        };
        settings::apply_preferences(&mut desk);
        desk
    }
    pub fn collect(&mut self) {
        self.openrgb.finish(&mut self.note);
        if let Some(asked) = self.memory.take_if(|job| job.is_finished()) {
            match asked.join() {
                Ok(Ok(())) => self.mode.ram = true,
                Ok(Err(reason)) => self.note = reason,
                Err(_) => {}
            }
        }
        // Le second Prisme peut s’être arrêté : son accord est à redemander.
        self.mode.ram &= crate::vengeance::ready();
        for (t, mut s) in self.sensors.log().recent.drain(..) {
            if self
                .last_sample
                .is_some_and(|last| t < last || t - last > SENSOR_HISTORY_GAP_S)
            {
                self.history.clear();
            }
            self.last_sample = Some(t);
            s.sampled_at = Some(t);
            if self.history.len() >= SENSOR_HISTORY_CAPACITY {
                self.history.pop_front();
            }
            self.history.push_back(s);
        }
        while let Ok(a) = self.sensors.rx.try_recv() {
            match a {
                Answer::Cooling(r) => self.cooler.refresh(r.map(|v| *v)),
                Answer::Notice(v) => {
                    self.note = v;
                    self.cooler.busy = false;
                }
            }
        }
    }
    pub fn job(&mut self, job: Job) {
        if self.cooler.busy {
            self.note = "Import ou opération en cours…".into();
            return;
        }
        self.cooler.busy = self.sensors.tx.send(job).is_ok();
        if !self.cooler.busy {
            self.note = "Relevé indisponible".into();
        }
    }
    pub fn ready(&self) -> impl Iterator<Item = usize> {
        (0..self.lib.slots.len()).filter(|&i| self.lib.in_playlist(i))
    }
    pub fn key(&self) -> &'static str {
        ZONES[self.zone].0
    }
    pub fn capture(&self, v: &View) -> Option<studio::CaptureSettings> {
        v.original.as_ref().map(|p| self.look.capture(p))
    }
    pub fn screen_number(&self, v: &View) -> u32 {
        self.look
            .display
            .or_else(|| v.original.as_ref().map(|p| p.display))
            .unwrap_or(0)
            + 1
    }
    pub fn selection(&self) -> &'static str {
        ZONES[self.zone].1
    }
}
pub fn step(current: usize, forward: bool, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    if forward {
        (current % len + 1) % len
    } else {
        (current % len + len - 1) % len
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cooling_demo_alone_never_requests_sensor_collection_in_production_or_lab() {
        let mut d = Desk::new();
        d.preferences.signal_view = false;
        d.page = 4;
        assert!(!d.needs_sensors(true, false));
        d.cooler.data = Some(Cooling::example("Fan", "Curve"));
        for lab in [false, true] {
            d.page = 4;
            assert!(!d.needs_sensors(true, lab));
            assert!(!d.needs_sensors(false, lab));
            d.monitor_background = true;
            assert!(d.needs_sensors(false, lab));
            d.monitor_background = false;
            d.page = 5;
            assert!(d.needs_sensors(true, lab));
            assert!(!d.needs_sensors(false, lab));
        }
        d.page = 4;
        d.cooler.data = Some(Cooling::default());
        assert!(d.needs_sensors(true, false));
        assert!(!d.needs_sensors(true, true));
        assert!(!d.needs_sensors(false, false));
        d.preferences.signal_view = true;
        assert!(!d.needs_sensors(true, false));
    }

    #[test]
    fn cooling_history_keeps_real_capture_times_through_the_sensor_queue() {
        let mut d = Desk::new();
        let began = Instant::now();
        let times = [100, 102, 104, 106, 108];
        for time in times {
            d.sensors.log().record(began, time, Metrics::default());
        }
        d.collect();
        let captured: Vec<_> = d.history.iter().map(|m| m.sampled_at).collect();
        assert_eq!(captured, times.map(Some));
        assert_eq!(d.last_sample, Some(108));
    }

    #[cfg(feature = "mobile-studio-remote")]
    #[test]
    fn a_mobile_thermal_read_uses_only_fresh_cached_values() {
        use serde_json::{Value, json};
        let began = Instant::now();
        let board = cooling::readings::decode(
            br#"{"unix_s":100,"cpu_temp_c":51,"fans":[
            {"id":"cpu-fixture","role":"cpu","rpm":0},{"id":"case-a","role":"case","rpm":720},
            {"id":"case-b","role":"case","rpm":820}]}"#,
            100,
        );
        let mut log = SensorLog::default();
        log.record(
            began,
            100,
            Metrics {
                cpu_pct: Some(25),
                gpu_temp_c: Some(62),
                board,
                ..Default::default()
            },
        );
        let read = |seconds, wall| {
            crate::mobile_telemetry::cached_thermals(
                log.mobile_at(began + Duration::from_secs(seconds)).as_ref(),
                wall,
            )
        };
        assert_eq!(
            read(1, 101),
            json!({"cpuPct":25,"cpuTempC":51,"gpuTempC":62,"cpuFanRpm":0,"caseFanMaxRpm":820,"pumpRpm":null})
        );
        let stale_board = read(1, 104);
        assert_eq!(stale_board["cpuPct"], 25);
        assert!(
            ["cpuTempC", "cpuFanRpm", "caseFanMaxRpm"]
                .iter()
                .all(|name| stale_board[name].is_null())
        );
        assert!(
            read(3, 101)
                .as_object()
                .unwrap()
                .values()
                .all(Value::is_null)
        );
    }

    #[test]
    fn a_modal_dialog_does_not_grow_the_queue_or_bring_back_cleared_samples() {
        let mut log = SensorLog::default();
        let start = Instant::now();
        let reading = Metrics {
            ram_pct: Some(67),
            ..Default::default()
        };
        for s in 0..180 {
            log.record(start, s, reading.clone());
        }
        assert_eq!(log.recent.len(), 90);
        assert_eq!(log.archive.len(180), 3);
        log.clear(start + Duration::from_secs(1));
        log.record(start, 180, reading.clone());
        assert!(log.recent.is_empty());
        #[cfg(feature = "mobile-studio-remote")]
        assert!(log.mobile_at(start + Duration::from_secs(1)).is_none());
        assert_eq!(log.archive.len(180), 0);
        log.record(start + Duration::from_secs(2), 181, reading);
        assert_eq!(log.recent.len(), 1);
        assert_eq!(log.archive.len(181), 1);
        #[cfg(feature = "mobile-studio-remote")]
        {
            log.recent.clear();
            assert_eq!(
                log.mobile_at(start + Duration::from_secs(3))
                    .unwrap()
                    .ram_pct,
                Some(67)
            );
            assert!(log.mobile_at(start + Duration::from_secs(5)).is_none());
        }
    }
}
