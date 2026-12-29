//! Source en cours : choix d’une scène, consentement, ouverture, lecture et remise à zéro.
use super::*;

pub(super) fn authorize(
    current: Scene,
    next: Scene,
    consent: bool,
    paused: bool,
) -> Result<(), String> {
    if next.retired() {
        return Err(String::new());
    }
    if next.needs_consent() && (paused || (current != next && !consent)) {
        return Err("Sélectionne de nouveau la source et confirme son activation.".into());
    }
    Ok(())
}

impl Runtime {
    pub(super) fn release_inputs(&mut self) {
        #[cfg(feature = "mobile-studio-remote")]
        self.set_mobile_pause(false);
        self.invalidate_source();
        self.park_preview();
    }
    /// Drop capture resources while minimized.
    pub(super) fn park_preview(&mut self) {
        self.audio = None;
        self.spectrum = [0.; 16];
        self.monitor = None;
        self.screen = Screen::new(self.p.display);
        self.clear_sampling();
        self.fetched = false;
        self.flush_pixels();
        self.reset_preview("Pause");
        self.settle = 0;
        if self.look.scene.needs_consent() {
            self.look.scene = Scene::Screen;
            self.view.scene = Scene::Screen;
        }
        self.pic = self.picture();
    }
    fn reset_preview(&mut self, status: &str) {
        self.clear_workers();
        self.view.clear_frame();
        self.view.screen = [0; 2];
        self.view.capture = status.into();
        self.cadence = (Instant::now(), 0);
    }
    fn clear_sampling(&mut self) {
        self.sampling = Default::default();
        self.view.fine = false;
        self.view.float_screens = 0;
        self.view.extra_screens = 0;
        self.view.waiting_screens = 0;
        self.working.resize(PIXELS, [0; 3]);
    }
    pub(super) fn clear_pending_colors(&mut self) {
        self.sampling.delays = Default::default();
        self.clear_workers();
    }
    fn clear_workers(&mut self) {
        let native = self.card.iter_mut().chain(&mut self.memory);
        for output in native.chain(&mut self.sdk) {
            output.clear();
        }
    }
    fn clear_source(&mut self) {
        self.invalidate_source();
        self.flush_pixels();
    }
    fn invalidate_source(&mut self) {
        self.view.source_generation = self.view.source_generation.wrapping_add(1);
        self.view.source_epoch = desktop::output_epoch();
    }
    fn flush_pixels(&mut self) {
        self.motion = Default::default();
        self.view.raw_preview = Arc::default();
        self.tracked.fill([0; 3]);
        self.working.fill([0; 3]);
    }
    pub(super) fn update_look(
        &mut self,
        look: Look,
        consent: bool,
        _selected: bool,
        epoch: u64,
    ) -> Result<(), String> {
        self.update_look_untracked(look, consent, epoch)?;
        #[cfg(feature = "mobile-studio-remote")]
        self.commit_mobile_history(None, _selected);
        Ok(())
    }
    pub(super) fn update_look_untracked(
        &mut self,
        look: Look,
        consent: bool,
        epoch: u64,
    ) -> Result<(), String> {
        let leaving = self.look.scene.needs_consent() && self.look.scene != look.scene;
        if leaving {
            self.release_inputs();
        }
        if let Err(e) = self.apply(look, consent, epoch) {
            if leaving {
                self.view.paused = true;
                self.stop()?;
            }
            return Err(e);
        }
        Ok(())
    }
    fn open_source(&mut self, source: Scene, epoch: u64) -> Result<(), String> {
        let check_epoch = || {
            if source.needs_consent() && epoch != desktop::output_epoch() {
                Err("Bureau indisponible. Activation refusée.")
            } else {
                Ok(())
            }
        };
        check_epoch()?;
        let audio = (source == Scene::Audio).then(Loopback::open).transpose()?;
        check_epoch()?;
        self.private_epoch = epoch;
        self.audio = audio;
        self.spectrum = [0.; 16];
        self.monitor = None;
        Ok(())
    }
    pub(super) fn apply(
        &mut self,
        look: Look,
        consent: bool,
        source_epoch: u64,
    ) -> Result<(), String> {
        if cfg!(feature = "mobile-studio-pilot") && !crate::local_api::public_scene(look.scene) {
            return Err("Source privée bloquée sur le pilote.".into());
        }
        if !look.valid() {
            return Err("Réglages incompatibles.".into());
        }
        authorize(self.look.scene, look.scene, consent, self.view.paused)?;
        let old = self.look.scene;
        let source = look.scene;
        let sampling = |l: &Look| {
            let plan = &l.sampling;
            (plan.quality, plan.hdr, plan.permission, l.follows_motion())
        };
        let change = source != old
            || self.look.display != look.display
            || (source == Scene::Screen && sampling(&self.look) != sampling(&look));
        if source.needs_consent()
            && (source_epoch != desktop::output_epoch()
                || (source == old && self.private_epoch != source_epoch)
                || (change && (!desktop::unlocked() || desktop::powered() == Some(false))))
        {
            return Err("Bureau indisponible. Activation refusée.".into());
        }
        // Changer un réglage n'accorde pas de droit sur une nouvelle source.
        if source != old {
            self.open_source(source, source_epoch)?;
        }
        let base = self.view.original.as_ref().ok_or("Profil indisponible")?;
        let filters = (self.p.smoothing, self.p.blur);
        // Le profil matériel reste fixe jusqu’au prochain rechargement du moteur.
        if look.same_layout(&self.look) {
            look.apply_capture(base, &mut self.p);
        } else {
            self.p = look.apply(base);
            self.view.layout = Arc::new(Layout::oriented(&self.p, &look.mirrored));
        }
        if let (Some(config), Some(areas)) = (&mut self.cfg, &self.view.original_areas) {
            config.areas = look.rope(areas);
        }
        if change {
            self.clear_source();
            self.clock = Instant::now();
            #[cfg(feature = "mobile-studio-remote")]
            {
                self.view.mobile.frozen = None;
            }
            self.screen = Screen::new(self.p.display);
            self.fetched = false;
            self.reset_preview("Chargement");
            self.clear_sampling();
        }
        let motion_changed = look.motion.mode != self.look.motion.mode;
        if motion_changed {
            self.motion = Default::default()
        }
        let previous = &self.look;
        let rebuild = change
            || motion_changed
            || filters != (self.p.smoothing, self.p.blur)
            || look.grade != previous.grade;
        if !change {
            // Keep physical timing through continuous color edits. A new route,
            // output mask or blackout must take effect without replaying old data.
            if (&previous.sampling.routes, &previous.paint) != (&look.sampling.routes, &look.paint)
                || [look.level, previous.level].contains(&0)
            {
                self.clear_pending_colors();
            }
            if rebuild {
                self.sampling.reset_filters(&self.p);
            }
        }
        let p = &self.p;
        self.view.display = p.display;
        self.view.rate = p.fps.min(60);
        self.view.scene = source;
        self.view.brightness = look.level;
        #[cfg(feature = "mobile-studio-remote")]
        {
            self.view.mobile.capture(&look);
            if look.level != 0 {
                self.mobile_level = look.level;
            }
        }
        self.view.settings = format!(
            "{}  ·  {} i/s  ·  lissage {}  ·  flou des LED {} px  ·  intensité {} %",
            source.name(),
            self.view.rate,
            p.smoothing,
            p.blur,
            look.level
        );
        // Sur une surface DXGI immobile, aucune trame ne viendra terminer
        // la transition d’un calque fixe. Laisse le filtre converger tout seul.
        let overlay = |l: &Look| {
            l.overlay.map(|style| {
                (
                    style,
                    l.first,
                    l.second,
                    l.speed,
                    l.vertical,
                    l.blend_mode,
                    l.opacity,
                )
            })
        };
        let layers_changed =
            look.layers != self.look.layers || overlay(&look) != overlay(&self.look);
        self.look = look;
        self.settle = if rebuild {
            self.pic = self.picture();
            1
        } else if layers_changed {
            self.settling_ticks()
        } else {
            self.settle.max(1)
        };
        Ok(())
    }
    pub(super) fn preview_source(&self) -> (Scene, Option<u32>) {
        let scene = self.look.scene;
        (scene, scene.uses_screen().then_some(self.p.display))
    }
    pub(super) fn mobile_frozen(&self) -> bool {
        #[cfg(feature = "mobile-studio-remote")]
        {
            self.view.mobile.frozen.is_some()
        }
        #[cfg(not(feature = "mobile-studio-remote"))]
        false
    }
    pub(super) fn visual_elapsed(&self) -> Duration {
        #[cfg(feature = "mobile-studio-remote")]
        if let Some(at) = self.view.mobile.frozen {
            return at.saturating_duration_since(self.clock);
        }
        self.clock.elapsed()
    }
    pub(super) fn read_source(&mut self) -> Result<bool, String> {
        let scene = self.look.scene;
        // Une image figée garde aussi la dernière lecture des sources en direct.
        let frozen = self.fetched && self.mobile_frozen();
        if scene.uses_screen() {
            return if frozen {
                Ok(false)
            } else {
                self.read_screens()
            };
        }
        scene.name().clone_into(&mut self.screen.name);
        self.screen.dimensions = [crate::engine::WIDTH as u32, crate::engine::HEIGHT as u32];
        let settled = self.fetched && self.settle == 0;
        if settled && frozen {
            return Ok(false);
        }
        let out = &mut self.screen.pixels;
        match scene {
            Scene::Audio => {
                if !frozen {
                    self.spectrum = self
                        .audio
                        .as_mut()
                        .ok_or("Sortie audio en pause")?
                        .sample(self.look.audio_response)?;
                }
                self.look.equalizer(self.spectrum, out);
            }
            Scene::Heat => {
                if settled && self.sampled.elapsed() < Duration::from_secs(1) {
                    return Ok(false);
                }
                let temp = self
                    .monitor
                    .get_or_insert_with(Monitor::new)
                    .sample()
                    .gpu_temp_c
                    .ok_or("Température GPU indisponible")?;
                self.sampled = Instant::now();
                out.fill(self.look.heat(temp as f32));
            }
            _ => {
                if settled && (self.look.speed == 0 || !scene.animates()) {
                    return Ok(false);
                }
                self.look
                    .draw(self.visual_elapsed().as_secs_f32(), &mut self.screen.pixels);
            }
        }
        Ok(true)
    }
}
