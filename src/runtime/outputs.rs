//! Sorties réelles : démarrage, envoi, reconnexion et arrêt des appareils, de la lampe, de la carte graphique, de la RAM et d’OpenRGB.
use super::*;

// Contrôleurs USB présents que le profil sait éclairer.
pub(super) fn available(list: &[hardware::Endpoint], p: &Profile) -> Vec<String> {
    hardware::MODELS
        .iter()
        .filter(|(d, _)| {
            hardware::eligible(list, *d)
                && hardware::keys(*d)
                    .iter()
                    .all(|key| p.zones.get(*key).is_some_and(|z| z.enabled))
        })
        .map(|(_, n)| n.to_string())
        .collect()
}

impl Runtime {
    fn stop_lamp(&mut self) -> Result<(), String> {
        self.view.mode.rope = LampMode::Off;
        self.view.reconnecting = false;
        if let Some(mut lamp) = self.lamp.take() {
            let result = lamp.stop();
            self.view.remember(&lamp);
            result?;
        }
        Ok(())
    }
    pub(super) fn detach_lamp(&mut self, reason: String) -> Result<(), String> {
        let result = self.stop_lamp();
        self.view.lamp_issue = Some(reason.clone());
        if self.view.mode == Mode::default() {
            return Err(result.err().unwrap_or(reason));
        }
        // Une anomalie de restauration reste affichée jusqu’à son acquittement.
        self.view.info = "La synchronisation du PC continue sans la Govee.".into();
        Ok(())
    }
    pub(super) fn stop(&mut self) -> Result<(), String> {
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
        ))]
        let _ = self.rgb_overlay.take();
        self.view.patch = None;
        self.outputs.clear();
        let end = |output: Option<RgbOutput>| output.map_or(Ok(()), RgbOutput::finish);
        let native = end(self.card.take()).and(end(self.memory.take()));
        let bus = end(self.sdk.take()).and(native);
        self.view.active.clear();
        self.view.lamp_issue = None;
        self.view.sdk.clear();
        self.view.mode = Mode::default();
        #[cfg(feature = "mobile-trust-rgb-owner")]
        {
            self.view.since = None;
        }
        let lamp = self.stop_lamp();
        match (bus, lamp) {
            (Err(bus), Err(lamp)) => Err(format!("{bus}\n{lamp}")),
            (Err(bus), Ok(())) => {
                if let Some(previous) = &self.view.restoration {
                    Err(format!("{bus}\n{previous}"))
                } else {
                    Err(bus)
                }
            }
            (_, result) => result,
        }
    }
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(super) fn govee_light(
        &mut self,
        on: bool,
        level: Option<u8>,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), String> {
        if self.view.restoration.is_some() {
            return Err("Vérifie l’état de la lampe puis acquitte l’alerte.".into());
        }
        let lamp_only = Mode {
            rope: LampMode::Solid,
            ..Default::default()
        };
        allowed(lamp_only, &hardware::owners()?)?;
        let mut lamp = if let Some(lamp) = self.lamp.take() {
            self.view.mode.rope = LampMode::Off;
            self.view.reconnecting = false;
            lamp
        } else {
            Light::find(
                self.view.paired.ok_or("Choisir un appareil")?,
                self.cfg.as_ref(),
                &cancelled,
            )?
        };
        let result = lamp.manual_light(on, level, &cancelled);
        self.view.remember(&lamp);
        self.view.govee = Some((lamp.on, lamp.level));
        result?;
        self.view.lamp_issue = None;
        self.view.alert = None;
        self.view.info = if lamp.on {
            format!("Govee · {} %", lamp.level)
        } else {
            "Govee éteinte.".to_owned()
        };
        Ok(())
    }
    pub(super) fn phone_outputs(&self) -> bool {
        #[cfg(feature = "mobile-trust-rgb-owner")]
        return self.view.phone_outputs;
        #[cfg(not(feature = "mobile-trust-rgb-owner"))]
        false
    }
    fn start_lamp(
        &mut self,
        m: Mode,
        wake: bool,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Light, String> {
        let binding = self.view.paired.ok_or("Choisir un appareil")?;
        if m.rope == LampMode::Zones && !self.view.rope_profile {
            return Err("Découpage Govee absent.".into());
        }
        let mut lamp = Light::find(binding, self.cfg.as_ref(), cancelled)?;
        let started = lamp.start(wake, m.rope, || {
            if cancelled() {
                return Err("Activation annulée.".into());
            }
            if !self.phone_outputs() && (!desktop::unlocked() || desktop::powered() == Some(false))
            {
                return Err("Bureau indisponible, activation annulée.".into());
            }
            allowed(m.without_memory(), &hardware::owners()?)
        });
        self.view.remember(&lamp);
        started?;
        Ok(lamp)
    }
    pub(super) fn reconnect(
        &mut self,
        cmd: Command,
        epoch: u64,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), String> {
        self.stop()?;
        cmd.expected(self.look.scene)?;
        let Command::Start(mode, wake, _, checked) = cmd else {
            return self.reload(|| Ok(Self::preview()));
        };
        self.reload(Self::new)?;
        if epoch != desktop::output_epoch() {
            return Err("Bureau indisponible, sorties annulées.".into());
        }
        self.tick()?;
        if !self.fetched {
            return Err("Source en attente. Réessaie après la première image.".into());
        }
        self.start(mode, wake, checked.as_ref(), epoch, cancelled)
    }
    fn start(
        &mut self,
        m: Mode,
        wake: bool,
        checked: Option<&Inventory>,
        authorized: u64,
        cancelled: impl Fn() -> bool,
    ) -> Result<(), String> {
        let cancelled = || cancelled() || authorized != desktop::output_epoch();
        self.stop()?;
        if cancelled() {
            return Ok(());
        }
        if !self.phone_outputs() && desktop::powered() == Some(false) {
            return Err(
                "La veille a empêché la connexion. Réessaie après le réveil de l’écran.".into(),
            );
        }
        if !self.phone_outputs() && !desktop::unlocked() {
            return Err(
                "Bureau inaccessible au démarrage. Réessaie après le déverrouillage.".into(),
            );
        }
        self.view.owners = hardware::owners()?;
        let requested = m;
        let mut m = m.available_without_conflict(&self.view.owners)?;
        let mut warnings = vec![];
        let mut alert = None;
        if requested.rope != m.rope {
            self.view.lamp_issue = Some("Govee Desktop utilise la lampe.".into());
        }
        let mut active = vec![];
        let mut devices = vec![];
        let mut sdk = None;
        if m.sdk {
            if cancelled() {
                return Ok(());
            }
            let mut server = Server::connect_to(checked.and_then(|list| list.session))?;
            server.confirm(checked, m.usb, |k| {
                self.p.zones.get(k).is_some_and(|z| z.enabled)
            })?;
            let checked = checked.ok_or("Choisir un appareil")?;
            checked.claims().check(&self.view.owners)?;
            if m.rope.enabled() && checked.controllers.iter().any(|c| c.govee) {
                return Err("Ferme OpenRGB avant d’activer ces sorties.".into());
            }
            devices = server.devices();
            sdk = Some(RgbOutput::new(server)?);
        }
        // Un serveur externe qui annonce la carte ou la RAM la garde : jamais deux pilotes sur elle.
        let served = sdk.as_ref().is_some_and(|output| output.claims.memory);
        if requested.ram != m.ram && !served {
            alert = memory_conflict(&self.view.owners);
        }
        let mut card = None;
        if m.gpu && !devices.iter().any(|key| key == "gpu") {
            if cancelled() {
                return Ok(());
            }
            match evga::Card::open().and_then(RgbOutput::card) {
                Ok(output) => {
                    card = Some(output);
                    active.push(evga::NAME.to_string());
                }
                Err(e) if m.without_card() == Mode::default() => return Err(e),
                Err(e) => {
                    m.gpu = false;
                    alert = Some(e);
                }
            }
        }
        let mut memory = None;
        if m.ram && !served {
            if cancelled() {
                return Ok(());
            }
            let opened = vengeance::recognise()
                .and_then(|found| Ok((found, RgbOutput::memory(found, vengeance::show)?)));
            match opened {
                Ok((found, output)) => {
                    memory = Some(output);
                    for (i, stick) in vengeance::STICKS.iter().enumerate() {
                        if !self.p.zones.get(stick.key).is_some_and(|z| z.enabled) {
                            continue;
                        }
                        if found & 1 << i != 0 {
                            active.push(stick.name.into());
                        } else {
                            alert = alert.or(Some(vengeance::failed(stick.name)));
                        }
                    }
                }
                Err(e) if m.without_memory() == Mode::default() => return Err(e),
                Err(e) => {
                    m.ram = false;
                    alert = alert.or(Some(e));
                }
            }
        }
        let mut outputs = vec![];
        if m.usb != 0 {
            let list = hardware::inventory()?;
            if cancelled() {
                return Ok(());
            }
            let (drivers, skipped) = Output::open(&list, &self.p, m.usb)?;
            if drivers.is_empty() {
                if card.is_none() && memory.is_none() {
                    return Err(alert.unwrap_or("Aucun périphérique USB disponible".into()));
                }
                m.usb = 0;
            }
            if !skipped.is_empty() {
                warnings.push(format!("Appareils ignorés ({}).", skipped.join(", ")));
            }
            active.extend(drivers.iter().map(|d| d.name().to_string()));
            outputs = drivers;
        }
        // Ne dégrader que la lampe. Réexaminer les conflits globaux, le verrouillage
        // et l’annulation après l’attente réseau, même en cas d’échec de la lampe.
        if m.rope.enabled() {
            if cancelled() {
                return Ok(());
            }
            match self.start_lamp(m, wake, &cancelled) {
                Ok(lamp) => self.lamp = Some(lamp),
                Err(e) if m.without_lamp() != Mode::default() => {
                    self.view.lamp_issue = Some(e);
                    m = m.without_lamp();
                }
                Err(e) => return Err(e),
            }
        }
        let check = || -> Result<Vec<String>, String> {
            if authorized != desktop::output_epoch()
                || (!self.phone_outputs()
                    && (!desktop::unlocked() || desktop::powered() == Some(false)))
            {
                return Err("Bureau indisponible, sorties annulées.".into());
            }
            let owners = hardware::owners()?;
            if let Some(output) = &sdk {
                output.claims.check(&owners)?;
            }
            m.available_without_conflict(&owners).map(|_| owners)
        };
        if cancelled() {
            return self.stop_lamp();
        }
        let owners = match check() {
            Ok(owners) => owners,
            Err(e) => {
                self.stop_lamp()?;
                return Err(e);
            }
        };
        if cancelled() {
            return self.stop_lamp();
        }
        if let Some(reason) = &self.view.lamp_issue {
            warnings.push(format!(
                "La synchronisation du PC continue sans la Govee. · {reason}"
            ));
        }
        self.outputs = outputs;
        self.view.sdk = devices;
        self.view.sdk_stats = Default::default();
        self.sdk = sdk;
        self.card = card;
        self.memory = memory;
        self.output_epoch = authorized;
        self.view.active = active;
        self.view.mode = m;
        self.view.alert = alert;
        #[cfg(feature = "mobile-trust-rgb-owner")]
        {
            if m.rope.enabled() {
                self.view.govee = None;
            }
            self.view.since = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|t| t.as_secs());
        }
        self.view.info = if warnings.is_empty() {
            "Synchronisation active. Ferme Prisme avant de relancer SignalRGB.".into()
        } else {
            warnings.join(" · ")
        };
        self.settle = self.settle.max(1);
        self.last_owners = Instant::now();
        // Un logiciel lancé pendant la connexion reprend la lampe ou la RAM avant la première image.
        self.yield_to(owners)
    }
    pub(super) fn check_owners(&mut self) -> Result<(), String> {
        if !cfg!(feature = "mobile-studio-pilot")
            && self.last_owners.elapsed() >= Duration::from_millis(750)
        {
            self.yield_to(hardware::owners()?)?;
            self.last_owners = Instant::now();
        }
        Ok(())
    }
    /// Laisse la lampe ou la RAM à l’autre logiciel qui la pilote, sans éteindre le reste.
    pub(super) fn yield_to(&mut self, owners: Vec<String>) -> Result<(), String> {
        let mode = self.view.mode;
        let mut free = mode.available_without_conflict(&owners);
        if let Some(output) = &self.sdk {
            free = output.claims.check(&owners).and(free);
        }
        // Annuler le reste de l’image avant de publier le conflit ou de libérer les sources.
        if free.is_err() {
            self.clear_pending_colors();
        }
        let before = memory_conflict(&self.view.owners);
        let conflict = memory_conflict(&owners);
        self.view.owners = owners;
        // Le conflit est fini : la page propose de nouveau d’appliquer la sélection.
        if conflict.is_none() && self.view.alert == before {
            self.view.alert = None;
        }
        let free = free?;
        if free.rope != mode.rope {
            self.detach_lamp("Govee Desktop utilise la lampe.".into())?;
        }
        if free.ram != mode.ram
            && let Some(reason) = conflict
        {
            self.memory = None;
            self.view.lose_memory(reason)?;
        }
        Ok(())
    }
    pub(super) fn deliver(&mut self, changed: bool) -> Result<(), String> {
        // Atténuation en sortie, indépendante de la scène et du calibrage.
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if changed {
            for (i, (key, _)) in crate::studio::ZONES.iter().enumerate() {
                // La mire de repérage reste visible sur un appareil éteint.
                if self.view.patch.is_some_and(|p| p.key == *key) {
                    continue;
                }
                let level = if self.view.lights.muted & (1 << i) != 0 {
                    0
                } else {
                    self.view.lights.levels[i].unwrap_or(100)
                };
                if level < 100
                    && let Some(pixels) = self.view.samples.get_mut(*key)
                {
                    for pixel in pixels {
                        *pixel = crate::engine::dim(*pixel, level);
                    }
                }
            }
        }
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
        ))]
        let authority = mobile::targeted_rgb::OutputAuthority::for_tick(self);
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
        ))]
        authority.check_fast()?;
        if let Some(l) = &mut self.lamp {
            let result = self
                .view
                .samples
                .get("govee")
                .ok_or_else(|| "Zones de la lampe manquantes".to_string())
                .and_then(|pixels| l.frame(pixels));
            self.view.lamp_checks = l.checks;
            self.view.reconnecting = l.recovering;
            match result {
                Ok(true) => {
                    self.view.packets += 1;
                    self.view.lamp_frames += 1;
                }
                Err(e) => self.detach_lamp(e)?,
                Ok(false) => {}
            }
        }
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
        ))]
        let overridden = mobile::targeted_rgb::RgbOverlay::on_tick(self, changed, &authority)?;
        if changed {
            for out in &mut self.outputs {
                #[cfg(any(
                    feature = "mobile-trust-rgb-owner",
                    all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
                ))]
                if overridden
                    .as_ref()
                    .is_some_and(|target| target.matches(out))
                {
                    continue;
                }
                #[cfg(any(
                    feature = "mobile-trust-rgb-owner",
                    all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
                ))]
                let written = out.update_guarded(&self.view.samples, || authority.check())?;
                #[cfg(not(any(
                    feature = "mobile-trust-rgb-owner",
                    all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
                )))]
                let written = out.update(&self.view.samples)?;
                if written {
                    self.view.packets += 1;
                    if let Some(i) = hardware::MODELS.iter().position(|&(_, n)| n == out.name()) {
                        self.view.controller_frames[i] += 1;
                    }
                }
            }
        }
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
        ))]
        authority.check_fast()?;
        self.deliver_workers(changed)
    }
    // Envois confiés à un autre fil : un bus lent ne retient jamais l’image.
    pub(super) fn deliver_workers(&mut self, changed: bool) -> Result<(), String> {
        let (view, pic) = (&mut self.view, &self.pic);
        let send = |output: &mut Option<RgbOutput>, view: &View| match output {
            Some(output) => output.tick(
                &view.samples,
                changed,
                pic,
                view.brightness,
                view.source_epoch,
            ),
            None => Ok(None),
        };
        match send(&mut self.card, view) {
            Ok(Some(stats)) => {
                view.gpu_frames = stats.frames[0];
                view.packets += 1;
            }
            Ok(None) => {}
            Err(e) => {
                self.card = None;
                view.lose(view.mode.without_card(), |name| name == evga::NAME, e)?;
            }
        }
        match send(&mut self.memory, view) {
            Ok(Some(stats)) => {
                view.ram_frames = [stats.frames[1], stats.frames[2]];
                view.packets += 1;
            }
            Ok(None) => {}
            Err(e) => {
                self.memory = None;
                view.lose_memory(e)?;
            }
        }
        if let Some(stats) = send(&mut self.sdk, view)? {
            self.view.sdk_stats = stats;
            self.view.packets += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lan::Mapping, openrgb::direct::Map::Strip};

    #[test]
    fn a_conflict_during_the_gpu_ack_cancels_ram_in_the_same_frame() {
        use std::sync::mpsc;
        let (sent, wait) = mpsc::channel();
        let (ack, hold) = mpsc::channel();
        let timeout = Duration::from_secs(2);
        let (mut server, peer) = crate::openrgb::tests::delayed_gpu(move || {
            sent.send(()).unwrap();
            hold.recv_timeout(timeout).unwrap();
        });
        let mut list = server.inventory();
        list.direct[0].mapping = Some(Strip(Mapping::Solid, false));
        server.confirm(Some(&list), 0, |_| true).unwrap();
        let mut rt = Runtime::without_devices("essai local".into());
        rt.view.mode.sdk = true;
        rt.view.source_epoch = desktop::output_epoch();
        rt.view.samples.insert("gpu".into(), vec![[0; 3]; 4]);
        rt.sdk = Some(RgbOutput::new(server).unwrap());
        rt.deliver_workers(true).unwrap();
        wait.recv_timeout(timeout).unwrap();
        assert!(rt.yield_to(vec!["signalrgbservice.exe".into()]).is_err());
        ack.send(()).unwrap();
        let start = Instant::now();
        while rt.view.packets == 0 {
            rt.deliver_workers(false).unwrap();
            assert!(start.elapsed() < timeout);
            std::thread::yield_now();
        }
        assert_eq!(rt.view.sdk_stats.frames, [1, 0, 0]);
        assert_eq!(rt.view.sdk_stats.direct_frames, 0);
        rt.stop().unwrap();
        peer.join().unwrap();
    }

    #[test]
    fn a_new_memory_owner_blocks_only_sessions_using_the_sdk_memory_bus() {
        for memory in [false, true] {
            let (mut server, peer) = crate::openrgb::tests::memory_and_fans();
            let mut list = server.inventory();
            list.direct[usize::from(!memory)].mapping = Some(Strip(Mapping::Solid, false));
            server.confirm(Some(&list), 0, |_| true).unwrap();
            let mut rt = Runtime::without_devices("essai local".into());
            rt.view.mode.sdk = true;
            rt.view.sdk = server.devices();
            rt.sdk = Some(RgbOutput::new(server).unwrap());
            rt.yield_to(vec!["openrgb.exe".into()]).unwrap();
            for name in ["signalrgbservice.exe", "asrpolychromergb64.exe"] {
                let conflict = rt.yield_to(vec!["openrgb.exe".into(), name.into()]);
                assert_eq!(conflict.is_err(), memory, "{name}");
            }
            rt.stop().unwrap();
            peer.join().unwrap();
        }
    }
}
