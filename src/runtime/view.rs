//! État publié à l’interface, au téléphone et à l’API : ce que Prisme montre du moteur.
use super::*;

#[derive(Clone, Debug, Default, Serialize)]
pub struct View {
    pub mode: Mode,
    #[serde(skip)]
    pub held: Mode,
    pub info: String,
    pub alert: Option<String>,
    pub restoration: Option<String>,
    pub capture: String,
    #[serde(skip)]
    pub(super) preview_interrupted: bool,
    pub usb: Vec<String>,
    /// Carte graphique présente, que Prisme sait éclairer.
    pub gpu: bool,
    pub gpu_frames: u64,
    /// Barrettes présentes, que Prisme sait éclairer.
    pub ram: bool,
    pub ram_frames: [u64; 2],
    pub sdk: Vec<String>,
    pub sdk_stats: crate::openrgb::Stats,
    pub owners: Vec<String>,
    pub active: Vec<String>,
    pub rate: u32,
    pub brightness: u8,
    pub leds: usize,
    pub zones: usize,
    #[serde(skip)]
    pub display: u32,
    pub screen: [u32; 2],
    pub fine: bool,
    pub float_screens: u16,
    pub extra_screens: u16,
    pub waiting_screens: u16,
    pub updates: u64,
    pub dxgi_frames: u64,
    pub packets: u64,
    pub paused: bool,
    pub rope_profile: bool,
    #[serde(skip)]
    pub paired: Option<crate::govee::Binding>,
    pub reconnecting: bool,
    pub settings: String,
    pub sdk_profile: Vec<String>,
    pub pending: bool,
    #[serde(skip)]
    pub(super) completed: u64,
    #[serde(skip)]
    pub in_queue: bool,
    pub scene: Scene,
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(
            test,
            feature = "mobile-trust-router",
            feature = "mobile-trust-panel-lab"
        )
    ))]
    #[serde(skip)]
    pub(super) local_rgb: u8,
    #[cfg(feature = "mobile-studio-remote")]
    #[serde(skip)]
    pub(super) mobile: mobile::Projection,
    pub actual_fps: f32,
    pub fps_ready: bool,
    pub lamp_issue: Option<String>,
    pub lamp_checks: u64,
    pub lamp_frames: u64,
    #[serde(skip)]
    pub raw_preview: Arc<Vec<Color>>,
    #[serde(skip)]
    pub source_epoch: u64,
    #[serde(skip)]
    pub source_generation: u64,
    pub controller_frames: [u64; 5],
    #[serde(skip)]
    pub preview: Arc<Vec<Color>>,
    #[serde(skip)]
    pub preview_at: Option<Instant>,
    #[serde(skip)]
    pub original: Option<Arc<Profile>>,
    #[serde(skip)]
    pub original_areas: Option<Arc<Areas>>,
    #[serde(skip)]
    pub samples: Frame,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    #[serde(skip)]
    pub lights: LightMix,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    #[serde(skip)]
    pub govee: Option<(bool, u8)>,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    #[serde(skip)]
    pub phone_outputs: bool,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    #[serde(skip)]
    pub locked_lighting: bool,
    /// Heure Unix de la connexion des sorties en cours.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    #[serde(skip)]
    pub since: Option<u64>,
    #[serde(skip)]
    pub patch: Option<crate::balance::Patch>,
    #[serde(skip)]
    pub layout: Arc<Layout>,
}

impl View {
    pub fn busy(&self) -> bool {
        self.pending || self.in_queue
    }

    pub fn sdk_active(&self, key: &str) -> bool {
        self.mode.sdk && self.sdk.iter().any(|k| k == key)
    }

    /// Carte graphique éclairée par Prisme, ou par un serveur OpenRGB externe.
    pub fn gpu_active(&self) -> bool {
        self.active.iter().any(|name| name == evga::NAME) || self.sdk.iter().any(|k| k == "gpu")
    }

    /// Barrette éclairée par Prisme, ou par un serveur OpenRGB externe.
    pub fn stick_active(&self, stick: &vengeance::Stick) -> bool {
        self.active.iter().any(|name| name == stick.name) || self.sdk.iter().any(|k| k == stick.key)
    }

    pub fn ram_active(&self) -> bool {
        vengeance::STICKS.iter().any(|s| self.stick_active(s))
    }

    pub fn permits_lamp(&self, mode: LampMode) -> bool {
        mode == LampMode::Off
            || self.paired.is_some_and(|b| {
                !b.device.warm_white() || matches!(b.layout, crate::govee::ZoneMap::Blend(_))
            }) && (mode == LampMode::Solid || self.rope_profile)
    }

    pub fn playing(&self) -> bool {
        !self.paused && !self.busy()
    }

    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn frozen(&self) -> bool {
        self.mobile.frozen.is_some()
    }

    pub fn reconcile(&self, requested: Scene) -> Scene {
        if !self.busy() && (requested.needs_consent() || self.scene.needs_consent()) {
            self.scene
        } else {
            requested
        }
    }

    pub(crate) fn remember(&mut self, lamp: &Light) {
        if let Some(fault) = &lamp.fault {
            self.restoration = Some(fault.clone());
        }
    }

    pub(crate) fn blocks(&self, cmd: &Command) -> bool {
        (self.restoration.is_some() || self.scene.retired())
            && matches!(cmd, Command::Start(..) | Command::Preview)
    }

    pub(crate) fn finish(&self) -> Result<(), String> {
        if let Some(e) = &self.restoration {
            Err(format!(
                "Vérifie la lampe dans Govee Home avant de relancer la synchronisation.\n\n{e}"
            ))
        } else {
            Ok(())
        }
    }

    pub(super) fn retain_for_pause(&mut self) {
        // La disponibilité des groupes SDK peut changer pendant la pause.
        // Une nouvelle connexion passe alors toujours par « Synchroniser ».
        if self.mode.sdk {
            self.held = Mode::default();
        } else if self.mode != Mode::default() {
            self.held = self.mode;
            self.held.gpu &= self.gpu_active();
            self.held.ram &= self.ram_active();
            for (i, (_, name)) in hardware::MODELS.iter().enumerate() {
                if !self.active.iter().any(|active| active == name) {
                    self.held.usb &= !(1 << i);
                }
            }
        }
    }

    /// Comme la lampe, la carte ou la RAM perdue ne doit pas éteindre le reste.
    pub(super) fn lose(
        &mut self,
        rest: Mode,
        lost: impl Fn(&str) -> bool,
        reason: String,
    ) -> Result<(), String> {
        self.active.retain(|name| !lost(name));
        if rest == Mode::default() {
            return Err(reason);
        }
        self.mode = rest;
        self.alert = Some(reason);
        Ok(())
    }

    pub(super) fn lose_memory(&mut self, reason: String) -> Result<(), String> {
        let ours = |name: &str| vengeance::STICKS.iter().any(|stick| stick.name == name);
        self.lose(self.mode.without_memory(), ours, reason)
    }

    pub(super) fn acknowledge(&mut self) {
        self.restoration = None;
        self.alert = None;
        self.info = "Alerte acquittée. Les sorties restent arrêtées.".into();
    }

    pub(super) fn interrupted(&mut self, error: String, was_active: bool) {
        if was_active {
            self.alert = Some(error.clone());
        }
        self.info = error;
        self.capture = "En attente".into();
        self.preview_interrupted = true;
        self.clear_frame();
    }

    pub(super) fn clear_frame(&mut self) {
        self.samples.clear();
        self.preview = Arc::default();
        self.preview_at = None;
        self.actual_fps = 0.;
        self.fps_ready = false;
    }

    pub(super) fn recover(&mut self) {
        if std::mem::take(&mut self.preview_interrupted) {
            self.info = "Aperçu rétabli. Synchroniser réactive les sorties.".into();
        }
    }
}
