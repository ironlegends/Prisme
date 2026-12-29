//! Moteur : état de travail, conflits avec les autres programmes et chargement du profil. Le reste est dans runtime/.
use crate::{
    audio::Loopback,
    capture::{Capture, Pattern},
    desktop,
    engine::{Color, Frame, Layout, PIXELS, Picture},
    evga,
    govee::{Config, LampMode, Light},
    hardware::{self, Output},
    monitor::Monitor,
    openrgb::{Inventory, Server, stream::Output as RgbOutput},
    profile::{self, Profile},
    studio::{Areas, Look, Scene},
    usb, vengeance,
};
use serde::Serialize;
mod control;
mod inspect;
#[cfg(feature = "mobile-studio-remote")]
pub(crate) mod mobile;
mod outputs;
mod sampling;
mod screen;
mod source;
mod tick;
mod view;
#[cfg(any(test, feature = "mobile-studio-remote"))]
use control::Delivery;
pub use control::{Command, UiControl};
use control::{IDLE, PREVIEW, RAW};
#[cfg(test)]
use control::{STATUS, before_dispatch, coalesce, may_idle, revision};
#[cfg(test)]
pub use inspect::encoded_count;
#[cfg(any(test, feature = "studio-lab"))]
pub use inspect::fixture;
pub use inspect::{diagnostic, measure};
use outputs::available;
use screen::Screen;
#[cfg(test)]
use source::authorize;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
pub use view::View;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Mode {
    pub usb: u8,
    /// Carte graphique pilotée par Prisme.
    pub gpu: bool,
    /// RAM pilotée par Prisme.
    pub ram: bool,
    pub rope: LampMode,
    pub sdk: bool,
}

#[cfg(feature = "mobile-trust-rgb-owner")]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct LightMix {
    pub muted: u32,
    pub levels: [Option<u8>; crate::studio::ZONES.len()],
}

impl Mode {
    pub fn without_lamp(self) -> Self {
        Self {
            rope: LampMode::Off,
            ..self
        }
    }

    pub fn without_card(self) -> Self {
        Self { gpu: false, ..self }
    }

    pub fn without_memory(self) -> Self {
        Self { ram: false, ..self }
    }

    // Seul un conflit propre à la lampe ou à la RAM autorise une sélection partielle.
    pub fn available_without_conflict(self, owners: &[String]) -> Result<Self, String> {
        let Err(refused) = allowed(self, owners) else {
            return Ok(self);
        };
        let rest = self.without_memory();
        [self.without_lamp(), rest, rest.without_lamp()]
            .into_iter()
            .find(|mode| *mode != Self::default() && allowed(*mode, owners).is_ok())
            .ok_or(refused)
    }
}

/// Pourquoi Prisme laisse la RAM à un autre logiciel. Rien si elle est libre.
pub fn memory_conflict(owners: &[String]) -> Option<String> {
    let memory = Mode {
        ram: true,
        ..Default::default()
    };
    allowed(memory, owners).err()
}

/// Le service peut encore écrire sur le bus après la fermeture de l’application.
/// L’accès à la RAM par le SDK exige la même exclusion que l’accès natif.
pub(crate) fn check_memory_bus(owners: &[String]) -> Result<(), String> {
    for item in owners {
        match item.as_str() {
            "signalrgbservice.exe" => {
                return Err(
                    "Prisme n’éclaire pas la RAM tant que le service SignalRGB tourne.".into(),
                );
            }
            "asrpolychromergb.exe" | "asrpolychromergb64.exe" => {
                return Err(format!("Ferme {item} avant d’activer ces sorties."));
            }
            _ => (),
        }
    }
    Ok(())
}

pub fn allowed(req: Mode, owners: &[String]) -> Result<(), String> {
    if req.usb >= 1 << hardware::MODELS.len() {
        return Err("Sélection USB invalide.".into());
    }
    if req.sdk
        && owners
            .iter()
            .filter(|s| *s == "openrgb.exe")
            .nth(1)
            .is_some()
    {
        return Err("Une autre instance d’OpenRGB est active.".into());
    }
    if req.ram {
        check_memory_bus(owners)?;
    }
    for item in owners {
        let block = match item.as_str() {
            "signalrgb.exe" => req != Mode::default(),
            "signalrgbservice.exe" => false,
            "goveedesktop.exe" | "govee.exe" => req.rope.enabled(),
            // Deux programmes sur le bus de la mémoire : la cause la mieux connue de barrettes abîmées.
            "icue.exe" => req.sdk || req.ram,
            "openrgb.exe" => req.ram || (req.usb != 0 || req.gpu) && !req.sdk,
            "precisionx_x64.exe" => req.gpu,
            _ => req.usb != 0,
        };
        if block {
            return Err(format!("Ferme {item} avant d’activer ces sorties."));
        }
    }
    Ok(())
}

struct Runtime {
    working: Vec<Color>,
    tracked: Vec<Color>,
    motion: crate::motion::Tracker,
    p: Profile,
    cfg: Option<Config>,
    pic: Picture,
    screen: Screen,
    sampling: sampling::Bank,
    view: View,
    settle: u32,
    outputs: Vec<Output>,
    lamp: Option<Light>,
    sdk: Option<RgbOutput>,
    card: Option<RgbOutput>,
    memory: Option<RgbOutput>,
    output_epoch: u64,
    private_epoch: u64,
    last_owners: Instant,
    look: Look,
    #[cfg(feature = "mobile-studio-remote")]
    mobile_level: u8,
    #[cfg(feature = "mobile-studio-remote")]
    mobile_history: mobile::History,
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
    ))]
    rgb_overlay: Option<mobile::targeted_rgb::RgbOverlay>,
    #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
    rgb_fixture_epoch: Option<Arc<dyn Fn() -> Option<u64> + Send + Sync>>,
    audio: Option<Loopback>,
    spectrum: [f32; 16],
    monitor: Option<Monitor>,
    sampled: Instant,
    clock: Instant,
    cadence: (Instant, u32),
    demand: u8,
    fetched: bool,
}

impl Runtime {
    fn new() -> Result<Self, String> {
        let inventory = hardware::inventory()?;
        Ok(Self::from_devices(
            profile::load(&inventory)?,
            Config::load(),
            &inventory,
            hardware::owners()?,
        ))
    }
    fn preview() -> Self {
        #[cfg(not(feature = "mobile-studio-pilot"))]
        {
            Self::new().unwrap_or_else(Self::without_devices)
        }
        #[cfg(feature = "mobile-studio-pilot")]
        {
            let mut runtime = Self::without_devices(crate::backup::MISSING.into());
            runtime.look.scene = Scene::Aurora;
            runtime.view.scene = Scene::Aurora;
            #[cfg(feature = "mobile-studio-remote")]
            runtime.view.mobile.capture(&runtime.look);
            runtime
        }
    }
    fn without_devices(reason: String) -> Self {
        // L’aperçu reste indépendant des logiciels présents. Start réessaie
        // obligatoirement l’import normal avant d’autoriser la moindre sortie.
        let p = profile::standalone(&[]);
        let mut rt = Self::from_devices(p, Err(reason.clone()), &[], vec![]);
        rt.view.info = format!("Aperçu seul · {reason}");
        rt
    }
    fn from_devices(
        p: Profile,
        cfg: Result<Config, String>,
        endpoints: &[hardware::Endpoint],
        owners: Vec<String>,
    ) -> Self {
        let layout = Layout::new(&p);
        let mut warnings = p.warnings.clone();
        if let Err(e) = &cfg
            && e != crate::backup::MISSING
        {
            warnings.push(e.clone());
        }
        let view = View {
            original: Some(Arc::new(p.clone())),
            original_areas: cfg.as_ref().ok().map(|c| Arc::from(c.areas.as_slice())),
            info: warnings
                .first()
                .cloned()
                .unwrap_or_else(|| "Aperçu local. Aucune commande envoyée.".into()),
            usb: available(endpoints, &p),
            gpu: p.zones.get("gpu").is_some_and(|z| z.enabled) && evga::present(),
            ram: vengeance::STICKS
                .iter()
                .any(|s| p.zones.get(s.key).is_some_and(|z| z.enabled))
                && vengeance::present(),
            owners,
            display: p.display,
            rate: p.fps.min(60),
            brightness: 100,
            leds: layout.count(),
            layout: Arc::new(layout),
            rope_profile: cfg.is_ok(),
            settings: format!(
                "Écran {} · {} i/s · lissage {} · flou des LED {} px · intensité {} %",
                p.display + 1,
                p.fps.min(60),
                p.smoothing,
                p.blur,
                p.brightness
            ),
            sdk_profile: ["ram89", "ram91", "gpu", "keyboard", "pad", "base"]
                .into_iter()
                .filter(|k| p.zones.get(*k).is_some_and(|z| z.enabled))
                .map(String::from)
                .collect(),
            source_epoch: desktop::output_epoch(),
            zones: p.zones.len(),
            ..Default::default()
        };
        // Devices shows the detected outputs. Other supported models are optional.
        Self {
            screen: Screen::new(p.display),
            sampling: Default::default(),
            working: vec![[0; 3]; PIXELS],
            tracked: vec![[0; 3]; PIXELS],
            motion: Default::default(),
            pic: Picture::new(p.smoothing, p.blur),
            p,
            cfg: cfg.ok(),
            view,
            settle: 0,
            outputs: vec![],
            lamp: None,
            sdk: None,
            card: None,
            memory: None,
            output_epoch: desktop::output_epoch(),
            private_epoch: desktop::output_epoch(),
            last_owners: Instant::now(),
            look: Look::default(),
            #[cfg(feature = "mobile-studio-remote")]
            mobile_level: 100,
            #[cfg(feature = "mobile-studio-remote")]
            mobile_history: Default::default(),
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
            ))]
            rgb_overlay: None,
            #[cfg(all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab"))]
            rgb_fixture_epoch: None,
            audio: None,
            spectrum: [0.; 16],
            monitor: None,
            sampled: Instant::now(),
            clock: Instant::now(),
            cadence: (Instant::now(), 0),
            demand: IDLE,
            fetched: false,
        }
    }
    fn bind_lamp(&mut self, binding: Option<crate::govee::Binding>) {
        self.view.paired = binding;
        self.view.lamp_issue = None;
        self.view.held.rope = LampMode::Off;
        #[cfg(feature = "mobile-trust-rgb-owner")]
        {
            self.view.govee = None;
        }
        self.cfg = Config::for_lamp(binding).ok();
        // Les références exclusives au catalogue Desktop exigent aussi une preuve LAN locale.
        if let Some(b) = binding
            && let Err(e) = b.segments(self.cfg.as_ref())
        {
            self.view.paired = None;
            self.view.lamp_issue = Some(e);
        }
        self.view.original_areas = self.cfg.as_ref().map(|c| Arc::from(c.areas.as_slice()));
        self.view.rope_profile = self.cfg.is_some()
            && !binding.is_some_and(|b| matches!(b.layout, crate::govee::ZoneMap::Blend(_)));
        self.view.samples.remove("govee");
        self.sampling.delays.forget_lamp();
        self.view.patch = self.view.patch.filter(|p| p.key != "govee");
        self.settle = self.settle.max(1);
    }
    fn reload(&mut self, load: impl FnOnce() -> Result<Self, String>) -> Result<(), String> {
        // Ne transférer que la session multimédia. Les autorisations USB, SDK
        // et LAN sont toujours celles de la configuration fraîchement relue.
        let mut fresh = load()?;
        fresh.demand = self.demand;
        if self.view.paired.is_some() {
            fresh.bind_lamp(self.view.paired);
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        {
            fresh.view.lights = self.view.lights;
            fresh.view.govee = self.view.govee;
            fresh.view.phone_outputs = self.view.phone_outputs;
        }
        if self.look.scene.needs_consent() {
            fresh.look.scene = self.look.scene;
            fresh.look.display = self.look.display;
            fresh.audio = self.audio.take();
            fresh.spectrum = self.spectrum;
            fresh.private_epoch = self.private_epoch;
            std::mem::swap(&mut self.screen, &mut fresh.screen);
            fresh.fetched = self.fetched;
        }
        fresh.view.source_generation = self.view.source_generation.wrapping_add(1);
        #[cfg(feature = "mobile-studio-remote")]
        {
            fresh.mobile_level = self.mobile_level;
        }
        fresh.apply(self.look.clone(), false, self.private_epoch)?;
        fresh.clock = self.clock;
        fresh.pic = fresh.picture();
        #[cfg(feature = "mobile-studio-remote")]
        {
            fresh.mobile_history = std::mem::take(&mut self.mobile_history);
            fresh.commit_mobile_history(None, false);
        }
        *self = fresh;
        Ok(())
    }
    fn picture(&self) -> Picture {
        if self.look.scene.uses_screen() {
            Picture::new(self.p.smoothing, self.p.blur)
        } else {
            Picture::new(0, 0)
        }
    }
}

#[cfg(test)]
mod tests;
