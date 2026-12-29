//! Vérification explicite du serveur local, indépendante du moteur et des capteurs.
use super::*;
#[path = "direct_panel.rs"]
mod direct_panel;
#[cfg(test)]
use direct_panel::assign;
pub(super) fn choose_direct(hwnd: HWND, d: &mut Desk, v: &View) -> Result<(), String> {
    direct_panel::choose(hwnd, d, v)
}
use crate::openrgb::{self, Inventory};
use crate::openrgb_portable::{Approval, Portable, Scope};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const VALID_FOR: Duration = Duration::from_secs(120);
const AUTOMATIC: &str = "Démarrer OpenRGB automatiquement";
const DIALOG: &str = "Prisme · OpenRGB portable";
const VERIFY: &str = "Dans Appareils, vérifie le serveur OpenRGB avant de le sélectionner.";
type Resultat = Result<Inventory, String>;

#[derive(Default)]
pub struct Probe {
    /// Panneau ouvert depuis Appareils, quand Prisme pilote déjà la carte et la RAM.
    pub expanded: bool,
    package: Option<std::path::PathBuf>,
    scope: Scope,
    approval: Option<Approval>,
    managed: Option<Portable>,
    launching: Option<JoinHandle<Result<Portable, String>>>,
    task: Option<JoinHandle<Resultat>>,
    last: Option<(Instant, Resultat)>,
}
fn can_manage(v: &View, owned: bool) -> Result<(), String> {
    reject_if(v.busy(), "Attends la fin de la commande en cours.")?;
    // OpenRGB cherche la carte et la RAM à son ouverture, jamais pendant que Prisme les pilote.
    let kept = |m: Mode| m.sdk || m.gpu || m.ram || (!owned && m.usb != 0);
    if kept(v.mode) || kept(v.held) {
        return Err("Arrête d’abord la synchronisation dans le lecteur.".into());
    }
    if !owned {
        if v.owners.iter().any(|n| n == "openrgb.exe") {
            return Err("OpenRGB est déjà ouvert. Vérifie le serveur existant.".into());
        }
        crate::runtime::allowed(
            Mode {
                sdk: true,
                ..Default::default()
            },
            &v.owners,
        )?;
    }
    Ok(())
}

pub fn manage(hwnd: HWND, d: &mut Desk, v: &View) -> Result<(), String> {
    let p = &mut d.openrgb;
    can_manage(v, p.managed.is_some())?;
    reject_if(p.busy(), "OpenRGB est occupé.")?;
    if p.managed.is_some() {
        p.shutdown();
        p.last = None;
        d.mode.sdk = false;
        d.note = "Serveur OpenRGB de Prisme arrêté.".into();
        return Ok(());
    }
    let path = p
        .package
        .clone()
        .ok_or("OpenRGB portable indisponible (Prisme.json).")?;
    p.scope.check()?;
    if p.approval.is_some() || actions::ask(hwnd, DIALOG, &p.notice(false)) {
        p.launch(path)?;
        d.note = "Démarrage du serveur OpenRGB local…".into();
    }
    Ok(())
}
impl Drop for Probe {
    fn drop(&mut self) {
        if let Some(job) = self.launching.take() {
            drop(job.join())
        }
    }
}
impl Probe {
    pub fn has_kit(&self) -> bool {
        self.package.is_some() || self.approval.is_some()
    }
    fn notice(&self, automatic: bool) -> String {
        let mut lines = vec![
            if automatic {
                "Démarrer ce serveur sans autre confirmation à chaque ouverture de Prisme ?"
            } else if cfg!(feature = "studio-lab") {
                "Tester le serveur local sans lancer la détection matérielle ?"
            } else {
                "Démarrer OpenRGB 1.1 sur 127.0.0.1:6742 ?"
            },
            "",
        ];
        if automatic {
            lines.push("OpenRGB 1.1 x64 · 127.0.0.1:6742");
        }
        for (i, label) in Scope::GROUPS.into_iter().enumerate() {
            if self.scope.selected(i) {
                lines.push(label);
            }
        }
        if !cfg!(feature = "studio-lab") {
            lines.push(
                "OpenRGB examine les bus matériels et peut modifier l’éclairage dès la détection.",
            );
            if self.scope.selected(0) {
                lines.push("PawnIO");
                lines.push("Autorisation Windows requise");
            }
        }
        lines.push("");
        lines.push(
            "Les applications locales pourront accéder au serveur. Prisme le fermera en quittant.",
        );
        lines.join("\n")
    }
    fn launch(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        let scope = self.scope;
        let approval = self.approval;
        let epoch = crate::desktop::output_epoch();
        self.last = None;
        self.launching = Some(
            thread::Builder::new()
                .name("Ouverture OpenRGB".into())
                .spawn(move || Portable::launch(&path, scope, approval, epoch))
                .map_err(|e| e.to_string())?,
        );
        Ok(())
    }
    fn editable(&self, v: &View) -> Result<(), String> {
        reject_if(self.busy() || self.managed.is_some(), "OpenRGB est occupé.")?;
        can_manage(v, false)
    }
    pub fn toggle_group(&mut self, hwnd: HWND, v: &View, i: usize) -> Result<(), String> {
        self.editable(v)?;
        let renew = self.approval.is_some();
        if renew {
            self.revoke()?;
        }
        self.scope.toggle(i);
        if renew && self.scope.check().is_ok() {
            self.automatic(hwnd, v)?;
        }
        Ok(())
    }
    fn revoke(&mut self) -> Result<(), String> {
        Approval::revoke()?;
        self.approval = None;
        Ok(())
    }
    fn authorizable(&self, v: &View) -> Result<(), String> {
        reject_if(self.busy(), "OpenRGB est occupé.")?;
        if self.approval.is_some() {
            return Ok(());
        }
        self.scope.check()?;
        can_manage(v, self.managed.is_some())
    }
    pub fn automatic(&mut self, hwnd: HWND, v: &View) -> Result<(), String> {
        self.authorizable(v)?;
        if self.approval.is_some() {
            return self.revoke();
        }
        let path = self
            .package
            .as_ref()
            .ok_or(crate::openrgb_portable::INVALID)?;
        self.approval = Approval::request(path, self.scope, || {
            actions::ask(hwnd, DIALOG, &self.notice(true))
        })?;
        Ok(())
    }
    pub fn restore(&mut self, hwnd: HWND, held: bool, hidden: bool, note: &mut String) {
        MODAL.set(true);
        if let Err(err) = self.resume(hwnd, held, hidden) {
            self.failed(err, note);
        }
        MODAL.set(false);
    }
    fn resume(&mut self, hwnd: HWND, held: bool, hidden: bool) -> Result<(), String> {
        let Some(saved) = Approval::load()? else {
            return Ok(());
        };
        self.scope = saved.scope();
        self.approval = Some(saved);
        if held {
            return Ok(());
        }
        let path = self
            .package
            .clone()
            .ok_or(crate::openrgb_portable::INVALID)?;
        if !saved.matches(&path)? {
            self.revoke()?;
            if hidden || crate::desktop::away().is_some() {
                return Ok(());
            }
            self.automatic(hwnd, &snapshot())?;
            if self.approval.is_none() {
                return Ok(());
            }
        }
        self.launch(path)
    }
    fn failed(&mut self, mut err: String, note: &mut String) {
        if err == crate::openrgb_portable::INVALID
            && self.approval.is_some()
            && let Err(e) = self.revoke()
        {
            err = e;
        }
        *note = err.clone();
        self.last = Some((Instant::now(), Err(err)));
    }
    pub fn new() -> Self {
        let mut probe = Self::default();
        probe.package = crate::openrgb_portable::location();
        probe
    }
    pub fn shutdown(&mut self) {
        if let Some(job) = self.launching.take()
            && let Ok(Ok(owned)) = job.join()
        {
            self.managed = Some(owned);
        }
        if let Some(job) = self.task.take() {
            let _ = job.join();
        }
        self.managed = None;
    }
    fn launching(&self) -> bool {
        self.launching.is_some()
    }
    /// La synchronisation attend le démarrage, et la lecture si Prisme pilote la carte ou la RAM : OpenRGB les cherche aussi.
    pub fn holds(&self, v: &View) -> bool {
        self.launching() || (v.gpu || v.ram) && self.task.is_some()
    }
    fn busy(&self) -> bool {
        self.launching() || self.task.is_some()
    }
    pub fn devices<'a>(&'a self, v: &'a View) -> &'a [String] {
        if !v.sdk.is_empty() {
            &v.sdk
        } else {
            self.current().map_or(&[], |list| &list.targets)
        }
    }
    pub fn device_label(&self, v: &View) -> &'static str {
        let keys = self.devices(v);
        if keys
            .iter()
            .any(|k| k.starts_with("Direct #") || matches!(k.as_str(), "keyboard" | "pad" | "base"))
            || self.current().is_ok_and(|c| {
                c.direct_selected() > 0 || c.targets.is_empty() && !c.direct.is_empty()
            })
        {
            return "OpenRGB · Direct";
        }
        match keys {
            [only] if only == "gpu" => "EVGA RTX 3080",
            [only] if only == "ram89" => "Corsair Vengeance Pro A",
            [only] if only == "ram91" => "Corsair Vengeance Pro B",
            [_, _] if !keys.iter().any(|k| k == "gpu") => "Corsair Vengeance Pro",
            _ => "Corsair et EVGA",
        }
    }
    pub fn probe(&mut self, v: &View) -> Result<(), String> {
        can_manage(v, true)?;
        self.start()
    }
    fn start(&mut self) -> Result<(), String> {
        reject_if(self.busy(), "Lecture OpenRGB en cours…")?;
        let session = self.managed.as_ref().map(Portable::session);
        self.last = None;
        self.task = Some(
            thread::Builder::new()
                .name("Inventaire OpenRGB".into())
                .spawn(move || openrgb::Server::connect_to(session).map(|s| s.inventory()))
                .map_err(|e| format!("Échange OpenRGB interrompu ({e})."))?,
        );
        Ok(())
    }
    pub fn finish(&mut self, note: &mut String) {
        if self.task.is_none() && self.managed.as_mut().is_some_and(Portable::stopped) {
            self.shutdown();
            if !matches!(&self.last, Some((_, Err(_)))) {
                self.last = Some((Instant::now(), Err("Le serveur local s’est fermé.".into())));
            }
        }
        if self.launching.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = self.launching.take()
        {
            let result = job
                .join()
                .unwrap_or_else(|_| Err("Impossible d’ouvrir le serveur local.".into()))
                .and_then(|server| {
                    self.managed = Some(server);
                    self.start()
                });
            if let Err(e) = result {
                self.failed(e, note);
            } else {
                *note =
                    "Serveur démarré. Sélectionne les appareils reconnus avant de synchroniser."
                        .into();
            }
        }
        if self.task.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(job) = self.task.take()
        {
            let answer = job
                .join()
                .unwrap_or_else(|_| Err("Échange OpenRGB interrompu (thread).".into()));
            self.last = Some((Instant::now(), answer));
        }
    }
    pub fn current(&self) -> Result<&Inventory, String> {
        reject_if(self.busy(), "Lecture OpenRGB en cours…")?;
        let Some((at, value)) = &self.last else {
            return Err(VERIFY.into());
        };
        if at.elapsed() >= VALID_FOR {
            return Err("Inventaire expiré. Vérifie à nouveau OpenRGB dans Appareils.".into());
        }
        value.as_ref().map_err(Clone::clone)
    }
    pub fn ready(&self, usb: u8, v: &View) -> Result<(), String> {
        let list = self.current()?;
        list.validate(usb, |key| v.sdk_profile.iter().any(|n| n == key))?;
        list.claims().check(&v.owners)?;
        crate::runtime::allowed(
            Mode {
                usb,
                sdk: true,
                ..Default::default()
            },
            &v.owners,
        )
    }
    fn summary(&self, d: &Desk, v: &View) -> (String, u32) {
        match &self.last {
            None if self.launching() => ("Démarrage…".into(), ACCENT),
            None if self.task.is_some() => ("Vérification…".into(), ACCENT),
            None => ("Non vérifié".into(), SOFT),
            Some((at, _)) if at.elapsed() >= VALID_FOR => ("À vérifier de nouveau".into(), GOLD),
            Some((_, Err(e))) if e.contains("inaccessible") => ("Serveur hors ligne".into(), GOLD),
            Some((_, Err(_))) => ("Réponse incompatible".into(), DANGER),
            Some((_, Ok(list))) if list.active_targets() == 0 && !list.direct.is_empty() => {
                ("Choisir un appareil".into(), GOLD)
            }
            Some((_, Ok(list))) if list.active_targets() == 0 => {
                ("Aucune cible compatible".into(), GOLD)
            }
            Some((_, Ok(list))) if list.usb_conflict(d.mode.usb) => ("Conflit USB".into(), GOLD),
            Some((_, Ok(_))) if self.ready(d.mode.usb, v).is_err() => {
                ("Configuration à vérifier".into(), GOLD)
            }
            Some((_, Ok(list))) => (
                format!(
                    "{} cible{}  ·  {} LED",
                    list.active_targets(),
                    if list.active_targets() > 1 { "s" } else { "" },
                    list.active_points()
                ),
                SKY,
            ),
        }
    }
}

pub fn settings(s: &mut Sheet, d: &Desk, v: &View, [x, y, w, _]: Area) {
    let p = &d.openrgb;
    if !p.has_kit() {
        return;
    }
    s.text([x, y, w, 27], "Détection", 17, 650, INK);
    for (i, label) in Scope::GROUPS.into_iter().enumerate() {
        s.toggle(
            963 + i as u32,
            [x, y + 35 + 42 * i as i32, w, 36],
            label,
            p.scope.selected(i),
        )
        .require(p.editable(v));
    }
    s.toggle(967, [x, y + 218, w, 38], AUTOMATIC, p.approval.is_some())
        .require(p.authorizable(v));
}

pub fn card(s: &mut Sheet, d: &Desk, v: &View, [x, y, w, h]: Area) {
    // Avec la carte graphique ou la RAM à part, cette case porte aussi le choix du reste.
    let ready = d.openrgb.ready(d.mode.usb, v);
    let owned = d.openrgb.managed.is_some();
    let apart = v.gpu || v.ram || (d.openrgb.expanded && d.openrgb.has_kit());
    let usable = apart && (d.mode.sdk || owned || ready.is_ok());
    let (state, tint) = if apart && !v.sdk.is_empty() {
        ("En émission".into(), ACCENT)
    } else {
        d.openrgb.summary(d, v)
    };
    let busy = d.openrgb.busy();
    let c = y + (h - 40) / 2;
    s.marks.push(Mark::Block([x, y, w, h - 46], PANEL, 11));
    s.bg = PANEL;
    s.text(
        [x + 14, c - 57, w - 27, 27],
        "Serveur OpenRGB",
        17,
        650,
        INK,
    );
    s.meta([x + 14, c - 27, w - 26, 23], "127.0.0.1  ·  port 6742");
    s.dot([x + 15, c + 10, 8, 8], tint);
    s.text([x + 31, c - 1, w - 37, 30], &state, 14, 550, tint);
    let mapping = d.openrgb.current().is_ok_and(|l| !l.direct.is_empty());
    let side = if mapping {
        s.btn(961, [x + w - 97, c + 31, 88, 33], "Direct")
            .explain("Choisir un appareil")
            .require(can_manage(v, true));
        94
    } else if v.gpu != v.ram {
        let rest = [crate::evga::NAME, crate::vengeance::NAME][usize::from(v.gpu)];
        s.ico(847, [x + w - 78, c + 31, 33, 33], "Disposition", "\u{E7C2}")
            .explain(format!(
                "Placer {rest} sur le canevas. Les couleurs montrent l’aperçu calculé."
            ));
        s.ico(
            857,
            [x + w - 42, c + 31, 33, 33],
            "Peindre les LED",
            "\u{E790}",
        )
        .explain(format!("Peindre les LED de {rest}."));
        75
    } else {
        0
    };
    s.link(
        959,
        [x + 9, c + 31, w - 18 - side, 33],
        state_label(side > 0, "Détails", "Détails du serveur"),
        "\u{E946}",
    )
    .explain(format!(
        "OpenRGB · {state} · Connexion et contrôleurs reconnus"
    ));
    s.bg = BG;
    let refresh = [x + w - 37, y + h - 38, 36, 35];
    let check = if usable {
        let stop = if owned { 38 } else { 0 };
        s.toggle(
            86,
            [x + 1, y + h - 38, w - 42 - stop, 35],
            state_label(d.mode.sdk, "Sélectionné", "Utiliser"),
            d.mode.sdk,
        )
        .explain(format!(
            "Inclure {} à la prochaine synchronisation.",
            d.openrgb.device_label(v)
        ))
        .require(if d.mode.sdk { Ok(()) } else { ready });
        if owned {
            let area = [refresh[0] - stop, refresh[1], 36, 35];
            s.ico(960, area, "Arrêter OpenRGB", "\u{E71A}")
                .explain("Fermer uniquement le serveur lancé par Prisme.")
                .when(!busy, "Patiente pendant la vérification.")
                .require(can_manage(v, owned));
        }
        s.ico(958, refresh, "Vérifier OpenRGB", "\u{E72C}")
    } else if d.openrgb.package.is_some() {
        s.btn(
            960,
            [x + 1, y + h - 38, w - 42, 35],
            if d.openrgb.launching() {
                "Démarrage…"
            } else if owned {
                "Arrêter OpenRGB"
            } else {
                "Lancer OpenRGB"
            },
        )
        .explain(if owned {
            "Fermer uniquement le serveur lancé par Prisme."
        } else {
            "OpenRGB portable"
        })
        .when(!busy, "Patiente pendant la vérification.")
        .require(can_manage(v, owned))
        .require(d.openrgb.scope.check());
        s.ico(958, refresh, "Vérifier OpenRGB", "\u{E72C}")
    } else {
        s.btn(
            958,
            [x + 1, y + h - 38, w - 2, 35],
            state_label(busy, "Vérification…", "Vérifier OpenRGB"),
        )
    };
    check
        .explain("Consulter le SDK local sans piloter les appareils ni changer l’éclairage.")
        .when(!busy, "Patiente pendant la vérification.")
        .require(can_manage(v, true));
}

pub fn details(hwnd: HWND, d: &Desk, v: &View) {
    let (state, _) = d.openrgb.summary(d, v);
    let mut lines = vec![
        format!("OpenRGB  ·  SDK 6  ·  127.0.0.1:6742\n{state}"),
        String::new(),
    ];
    if let Some((_, Ok(list))) = &d.openrgb.last {
        for (key, label) in [
            ("ram89", "Corsair Vengeance Pro A"),
            ("ram91", "Corsair Vengeance Pro B"),
            ("gpu", "EVGA RTX 3080 FTW3"),
        ]
        .into_iter()
        .filter(|(key, _)| !if *key == "gpu" { v.gpu } else { v.ram })
        {
            let status = state_label(list.targets.iter().any(|n| n == key), "reconnu", "absent");
            lines.push(format!("• {label}  —  {status}"));
        }
        lines.push(format!(
            "Autres contrôleurs ignorés  ·  {}",
            list.other_count.saturating_sub(list.direct_selected())
        ));
        for p in list.direct.iter().filter(|p| p.mapping.is_some()) {
            lines.push(format!("• Direct #{}   ·   {} LED", p.id, p.leds));
        }
        lines.push(String::new());
    }
    if let Err(reason) = d.openrgb.ready(d.mode.usb, v) {
        lines.push(reason);
        lines.push(String::new());
    }
    if d.openrgb.package.is_some() {
        lines.push(d.openrgb.notice(false));
    } else {
        lines.push("Ferme iCUE, puis démarre le serveur SDK dans OpenRGB. Avec l’USB de Prisme, réserve OpenRGB à la RAM Corsair et à la carte EVGA.".into());
    }
    // SAFETY: texte valide durant l’appel modal, sans pointeur retenu.
    unsafe {
        MessageBoxW(
            hwnd,
            wide(&crate::i18n::tr(&lines.join("\n"))).as_ptr(),
            w!("Prisme · OpenRGB"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n;
    #[test]
    fn portable_settings_fit_the_compact_page_in_every_language() {
        let mut d = Desk::new();
        d.page = 3;
        d.openrgb.expanded = true;
        d.openrgb.package = Some("test".into());
        let v = View::default();
        for &(code, _) in i18n::LANGUAGES {
            i18n::test_language(code);
            let size = [MIN_W, MIN_H];
            let sheet = pages::compose(&d, &v, size);
            layout::assert_page_geometry(&sheet, size);
            assert!(sheet.control(967).unwrap().enabled);
            assert!(sheet.control(967).unwrap().name().contains("OpenRGB"));
        }
    }
    #[test]
    fn a_probe_cannot_use_the_sdk_while_a_frame_is_in_flight() {
        let mut panel = Probe::new();
        let mut v = View::default();
        v.mode.sdk = true;
        assert!(panel.probe(&v).is_err());
        assert!(panel.task.is_none());
        v.mode.sdk = false;
        v.held.sdk = true;
        assert!(panel.probe(&v).is_err());
        assert!(panel.task.is_none());
    }
    #[test]
    fn a_new_direct_device_waits_for_mapping_then_sync_and_rejects_mid_stream_edits() {
        let mut d = Desk::new();
        d.page = 3;
        d.mode = Mode::default();
        let mut v = View::default();
        let list = Inventory {
            direct: (0..5).map(openrgb::direct::fake).collect(),
            other_count: 5,
            ..Default::default()
        };
        d.openrgb.last = Some((Instant::now(), Ok(list)));
        let p = pages::compose(&d, &v, [950, 696]);
        assert!(p.control(961).is_some_and(|w| w.enabled));
        assert!(!p.control(86).unwrap().enabled);
        for i in 0..4 {
            assign(&mut d, &v, i, 1).unwrap();
        }
        assert!(assign(&mut d, &v, 4, 2).is_err());
        assert!(d.openrgb.ready(0, &v).is_ok());
        assert!(!d.mode.sdk);
        assert_eq!(d.openrgb.current().unwrap().active_points(), 800);
        assert!(d.openrgb.ready(1, &v).is_err());
        v.mode.sdk = true;
        assert!(assign(&mut d, &v, 0, 0).is_err());
        v.mode.sdk = false;
        assign(&mut d, &v, 0, 0).unwrap();
        assert_eq!(d.openrgb.current().unwrap().active_points(), 600);
        d.openrgb.last.as_mut().unwrap().0 = Instant::now() - VALID_FOR;
        assert!(assign(&mut d, &v, 0, 1).is_err());
    }

    #[test]
    fn only_matching_studio_layouts_are_offered_and_synapse_takes_precedence() {
        let mut d = Desk::new();
        let mut v = View::default();
        d.openrgb.last = Some((Instant::now(), Ok(openrgb::tests::razer_inventory())));
        assert!(assign(&mut d, &v, 3, 8).is_err());
        for (index, choice) in [(0, 8), (1, 6), (2, 6)] {
            assign(&mut d, &v, index, choice).unwrap();
        }
        assert!(!d.mode.sdk && d.openrgb.ready(0, &v).is_err());
        v.sdk_profile = ["keyboard", "pad", "base"].map(String::from).to_vec();
        d.openrgb.ready(0, &v).unwrap();
        assert!(d.openrgb.ready(1, &v).is_err());
        v.owners.push("rzsynapse.exe".into());
        assert!(d.openrgb.ready(0, &v).is_err());
        v.owners.clear();
        d.page = 3;
        v.mode.sdk = true;
        v.ram = true;
        v.sdk = vec!["keyboard".into()];
        crate::i18n::test_language("fr");
        let page = pages::compose(&d, &v, [950, 696]);
        let keyboard = page.control(840).unwrap();
        assert!(keyboard.enabled && keyboard.name().contains("En émission"));
        assert!(!page.control(841).unwrap().name().contains("En émission"));
    }
    #[test]
    fn a_memory_bus_conflict_applies_to_selected_dram_only() {
        let (server, peer) = openrgb::tests::memory_and_fans();
        let mut d = Desk::new();
        d.openrgb.last = Some((Instant::now(), Ok(server.inventory())));
        drop(server);
        peer.join().unwrap();
        let mut v = View::default();
        v.owners
            .extend(["openrgb.exe".to_owned(), "signalrgbservice.exe".to_owned()]);
        // Le hub propose un contour par ventilateur, la RAM reste une seule ligne.
        assert!(assign(&mut d, &v, 0, 6).is_err());
        assign(&mut d, &v, 1, 6).unwrap();
        d.openrgb.ready(0, &v).unwrap();
        assign(&mut d, &v, 0, 1).unwrap();
        assert!(d.openrgb.ready(0, &v).is_err());
        v.owners.pop();
        d.openrgb.ready(0, &v).unwrap();
    }
    #[test]
    fn a_partial_inventory_names_only_confirmed_devices() {
        let mut d = Desk::new();
        let mut view = View::default();
        d.openrgb.last = Some((
            Instant::now(),
            Ok(Inventory {
                session: None,
                controllers: vec![],
                direct: vec![],
                targets: vec!["gpu".into()],
                gpu_mask: 0b1111,
                points: 4,
                other_count: 0,
            }),
        ));
        assert_eq!(d.openrgb.device_label(&view), "EVGA RTX 3080");
        view.sdk = vec!["ram89".into()];
        assert_eq!(d.openrgb.device_label(&view), "Corsair Vengeance Pro A");
        view.sdk.push("ram91".into());
        assert_eq!(d.openrgb.device_label(&view), "Corsair Vengeance Pro");
    }
    #[test]
    fn consent_cannot_change_during_launch() {
        let mut p = Probe::default();
        let v = View::default();
        p.approval =
            Some(Approval::bind(std::path::Path::new("fixture"), p.scope, b"filter").unwrap());
        p.launching = Some(thread::spawn(|| Err("test".into())));
        assert!(p.authorizable(&v).is_err());
        assert!(p.automatic(std::ptr::null_mut(), &v).is_err());
        assert!(p.approval.is_some());
        p.shutdown();
        p.authorizable(&v).unwrap();
    }
    #[test]
    fn a_local_server_cannot_interrupt_an_existing_session() {
        let mut view = View::default();
        view.mode.usb = 1;
        assert!(can_manage(&view, false).is_err());
        view.mode.usb = 0;
        view.held.gpu = true;
        assert!(can_manage(&view, true).is_err());
        view.held.gpu = false;
        view.mode.ram = true;
        assert!(can_manage(&view, true).is_err());
        view.mode.ram = false;
        view.pending = true;
        assert!(can_manage(&view, false).is_err());
        view.pending = false;
        view.owners.push("openrgb.exe".into());
        assert!(can_manage(&view, false).is_err());
        assert!(can_manage(&view, true).is_ok());
        view.held.sdk = true;
        assert!(can_manage(&view, true).is_err());
    }
    #[test]
    fn the_probe_cannot_grant_permission_or_authorize_stale_or_conflicting_targets() {
        let mut d = Desk::new();
        let mut v = View::default();
        let list = Inventory {
            session: None,
            controllers: vec![],
            direct: vec![],
            targets: vec!["ram89".into()],
            gpu_mask: 0,
            points: 10,
            other_count: 1,
        };
        let plan = d.mode;
        d.openrgb.last = Some((Instant::now(), Ok(list.clone())));
        assert!(d.openrgb.ready(0, &v).is_err());
        v.sdk_profile.push("ram89".into());
        assert!(d.openrgb.ready(0, &v).is_ok());
        assert!(d.openrgb.ready(31, &v).is_err());
        v.owners.push("icue.exe".into());
        assert!(d.openrgb.ready(0, &v).is_err());
        v.owners.clear();
        d.openrgb.last = Some((Instant::now() - VALID_FOR, Ok(list)));
        assert!(d.openrgb.ready(0, &v).is_err());
        d.openrgb.last = Some((Instant::now(), Ok(Inventory::default())));
        assert!(d.openrgb.ready(0, &v).is_err());
        assert_eq!(d.mode, plan);
        assert!(v.active.is_empty());
    }
}
