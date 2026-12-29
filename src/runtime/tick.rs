//! Un tour du moteur : composer l’image, prélever les couleurs, puis publier l’état.
use super::*;

impl Runtime {
    pub(super) fn tick(&mut self) -> Result<(), String> {
        let current = desktop::output_epoch();
        let result = self.tick_at(current);
        // Les lumières du téléphone survivent à l’écran. S’il change pendant l’image,
        // le passage suivant réarme la source.
        if self.phone_outputs() && desktop::output_epoch() != current {
            return Ok(());
        }
        result
    }
    fn tick_at(&mut self, current: u64) -> Result<(), String> {
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if self.view.phone_outputs {
            let locked = desktop::away().is_some();
            // Le réveil de l’écran modifie souvent l’affichage une seconde fois.
            let moved = !locked && self.view.source_epoch != current;
            if locked || self.view.locked_lighting || moved {
                if locked != self.view.locked_lighting || moved {
                    self.release_inputs();
                    self.clear_pending_colors();
                    self.view.clear_frame();
                    self.view.locked_lighting = locked;
                    self.settle = 1;
                }
                self.output_epoch = current;
                self.view.source_epoch = current;
                if locked {
                    return self.ambient_lights();
                }
            }
        }
        if self.view.source_epoch != current
            || (self.view.mode != Mode::default() && self.output_epoch != current)
            || (self.look.scene.needs_consent() && self.private_epoch != current)
        {
            return Err("Bureau indisponible, sorties annulées.".into());
        }
        if desktop::powered() == Some(false) {
            return Err("Arrêt lié à la veille de l’écran. Après le réveil, clique sur Synchroniser pour réactiver les sorties.".into());
        }
        let started = Instant::now();
        let result = self.sample();
        self.record_time(started.elapsed());
        result
    }
    pub(super) fn settling_ticks(&self) -> u32 {
        if self.p.smoothing == 0 || !self.look.scene.uses_screen() {
            1
        } else {
            (0.001f64.ln() / (1. - crate::hd::weight(self.p.smoothing as f64)).ln()).ceil() as u32
                + 1
        }
    }
    pub(super) fn reference(&mut self, patch: Option<crate::balance::Patch>, now: Instant) {
        self.sampling.delays = Default::default();
        // Never open an input or a device for a test. A delayed command expires in the queue.
        self.view.patch = patch.filter(|p| {
            !self.view.paused
                && self.view.samples.contains_key(p.key)
                && !self.look.paint.off(p.key)
                && p.active(now)
        });
        self.settle = self.settle.max(1);
    }
    pub(super) fn expire_reference(&mut self, now: Instant) {
        if let Some(p) = self.view.patch
            && (!p.active(now) || self.look.paint.off(p.key))
        {
            self.reference(None, now);
        }
    }
    pub(super) fn needs_composition(&self) -> bool {
        self.settle > 0
            || self.sampling.fading()
            || (self.look.follows_motion() && self.motion.fading())
            || (!self.mobile_frozen()
                && ((self.look.overlay.is_some()
                    && self.look.opacity != 0
                    && self.look.speed != 0)
                    || self.look.layers.iter().any(|layer| layer.animates())))
    }
    pub(super) fn compose(&mut self) {
        if self.look.scene == Scene::Screen {
            self.compose_screens();
            return;
        }
        let look = &self.look;
        let raw = &self.screen.pixels;
        if !look.follows_motion() && look.grade.neutral() && !look.has_visible_layers() {
            self.pic.update(raw);
            return;
        }
        let elapsed = self.visual_elapsed();
        let src = if look.follows_motion() {
            self.tracked.copy_from_slice(raw);
            self.motion.render(
                &look.motion,
                self.view.rate,
                &mut self.tracked,
                elapsed.as_secs_f32(),
            );
            &self.tracked
        } else {
            raw
        };
        look.grade.process(src, &mut self.working);
        look.compose_layers(
            elapsed.as_secs_f32(),
            &mut self.working,
            self.audio.as_ref().map(|_| &self.spectrum),
        );
        self.pic.update(&self.working);
    }
    pub(super) fn update_capture_status(&mut self, fresh: bool) {
        self.fetched |= fresh;
        if self.fetched {
            self.view.recover();
            self.view.screen = self.screen.dimensions;
            self.view.capture.clone_from(&self.screen.name);
        }
    }
    #[cfg(feature = "mobile-trust-rgb-owner")]
    fn ambient_lights(&mut self) -> Result<(), String> {
        self.check_owners()?;
        // Sans mire hors du bureau, le masque doit s’appliquer dès la première image.
        self.view.patch = None;
        // Hors du bureau, utiliser uniquement les couleurs internes, jamais l’écran ou le micro.
        let scene = self.look.scene;
        let steady = matches!(scene, Scene::Screen | Scene::Audio | Scene::Heat);
        let changed = !self.fetched
            || self.settle > 0
            || (!steady && scene.animates() && self.look.speed != 0);
        if changed {
            if steady {
                self.screen.pixels.fill(self.look.first);
            } else {
                self.look
                    .draw(self.visual_elapsed().as_secs_f32(), &mut self.screen.pixels);
            }
            self.pic.update(&self.screen.pixels);
            self.view.samples = self.sample_frame(false);
            self.look.tune(&mut self.view.samples);
            self.fetched = true;
            self.settle = 0;
            self.view.capture = "Éclairage sans capture".into();
        }
        self.deliver(changed)
    }
    pub(super) fn compose_frame(&mut self) {
        self.view.samples = self.routed_frame();
        let pc = self.p.brightness;
        let rope = self.cfg.as_ref().map_or(100, |c| c.brightness);
        let level = self.view.brightness;
        let samples = &mut self.view.samples;
        self.look.paint.apply(samples, pc, rope, level);
        if let Some(patch) = self.view.patch {
            patch.draw(samples, pc, rope, level);
        }
        self.look.tune(samples);
        self.look.paint.map_outputs(samples);
    }
    pub(super) fn sample(&mut self) -> Result<(), String> {
        self.check_owners()?;
        if !desktop::unlocked() {
            return Err("Sorties suspendues après une perte d’accès au bureau. Clique sur Synchroniser pour les réactiver.".into());
        }
        let fresh = self.read_source()?;
        if self.view.source_epoch != desktop::output_epoch() {
            return Err("Bureau indisponible, sorties annulées.".into());
        }
        self.update_capture_status(fresh);
        if !self.fetched {
            // Recueillir aussi une erreur du dernier envoi pendant le changement de source.
            return self.deliver_workers(false);
        }
        self.cadence.1 += u32::from(fresh);
        let elapsed = self.cadence.0.elapsed().as_secs_f32();
        if elapsed >= 1.0 {
            self.view.actual_fps = self.cadence.1 as f32 / elapsed;
            self.view.fps_ready = true;
            self.cadence = (Instant::now(), 0);
        }
        if fresh {
            self.view.updates += 1;
            self.view.dxgi_frames +=
                u64::from(self.look.scene.uses_screen() && self.sampling.fresh_dxgi);
        }
        if fresh || (self.look.follows_motion() && (self.motion.fading() || self.sampling.fading()))
        {
            self.settle = self.settling_ticks();
        }
        self.expire_reference(Instant::now());
        let changed = self.needs_composition();
        if changed {
            self.compose();
            self.compose_frame();
            self.settle = self.settle.saturating_sub(1);
        }
        let show_preview = self.demand >= PREVIEW;
        let publish = |image: &mut Arc<Vec<Color>>, show: bool, update: bool, data: &[Color]| {
            if show && (update || image.is_empty()) {
                *image = Arc::new(crate::engine::preview(data));
            } else if !show && !image.is_empty() {
                *image = Arc::default();
            }
        };
        publish(
            &mut self.view.raw_preview,
            self.demand == RAW,
            fresh,
            &self.screen.pixels,
        );
        publish(
            &mut self.view.preview,
            show_preview,
            changed,
            self.pic.pixels(),
        );
        // A static scene can still have a fresh frame. A stalled renderer cannot.
        self.view.preview_at = (show_preview && !self.view.preview.is_empty()).then(Instant::now);
        if self.view.source_epoch != desktop::output_epoch() {
            return Err("Bureau indisponible, sorties annulées.".into());
        }
        let changed = if self.view.patch.is_none() {
            self.sampling.delays.advance(
                &self.look.sampling,
                &mut self.view.samples,
                changed,
                Instant::now(),
            )
        } else {
            changed
        };
        self.deliver(changed)
    }
    pub(super) fn published_view(&self) -> View {
        let view = self.view.clone();
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(
                test,
                feature = "mobile-trust-router",
                feature = "mobile-trust-panel-lab"
            )
        ))]
        let view = View {
            local_rgb: mobile::targeted_rgb::local_zones(self),
            ..view
        };
        view
    }
}
