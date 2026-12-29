//! Langue, import et confidentialité sans activation des sorties.
use super::*;
use crate::{
    i18n,
    signal_import::{self, Report, Snapshot},
};
mod compare;
mod manager;
mod snapshots;

const GROUPS: [&str; 5] = [
    "Appliqués",
    "Conservés",
    "Absents",
    "À vérifier",
    "Appareils",
];
const PAGE: usize = 7;
const WAIT: &str = "Reviens en aperçu avant de changer de profil.";

#[derive(Default)]
pub struct Settings {
    pub imported: Option<Report>,
    pub invalid: bool,
    pub signal_view: bool,
    pub fan: usize,
    pub curve: usize,
    pub points_page: usize,
    details: bool,
    group: usize,
    page: usize,
    manager: Option<manager::Manager>,
    comparison: Option<compare::Comparison>,
    snapshots: Option<snapshots::Browser>,
    #[cfg(feature = "mobile-trust-experimental")]
    pub(super) trust: trust_settings::Panel,
}

fn report_groups(r: &Report) -> [&[String]; 5] {
    [
        &r.mapped,
        &r.retained,
        &r.missing,
        &r.warnings,
        &r.device_rows,
    ]
}

impl Settings {
    fn rows(&self) -> &[String] {
        let Some(r) = &self.imported else { return &[] };
        report_groups(r)
            .get(self.group)
            .copied()
            .unwrap_or(&r.warnings)
    }
    fn pages(&self) -> usize {
        self.rows().len().div_ceil(PAGE).max(1)
    }
    pub fn locale(&self) -> Option<&str> {
        self.imported.as_ref()?.presentation.locale.as_deref()
    }
    pub fn cooling(&self) -> Option<&signal_import::Reference> {
        let r = &self.imported.as_ref()?.presentation.cooling;
        (!r.fans.is_empty() || !r.curves.is_empty()).then_some(r)
    }
    pub fn grid(&self) -> Option<u16> {
        self.imported.as_ref()?.presentation.grid
    }
    pub fn leave(&mut self) {
        #[cfg(feature = "mobile-studio-transport")]
        mobile::leave();
        #[cfg(feature = "mobile-trust-experimental")]
        self.trust.leave();
        self.snapshots = None;
        self.comparison = None;
        self.details = false;
        self.manager = None;
    }
}

pub fn apply_preferences(d: &mut Desk) {
    let settings = d.preferences.imported.as_ref().map(|r| &r.presentation);
    d.interval = settings.and_then(|p| p.interval).unwrap_or(30);
    d.studio.collapsed = settings.and_then(|p| p.expanded) == Some(false);
    if let Some(p) = settings.filter(|p| p.visibility != 0) {
        d.studio.hidden = (d.studio.hidden & !p.visibility) | p.hidden;
        d.studio.group = Default::default();
        if d.zone < 16 {
            d.studio.solo = false;
            let visible = p.visibility & !p.hidden;
            if d.studio.hidden & (1 << d.zone) != 0 {
                d.studio.deselected = visible == 0;
                if visible != 0 {
                    d.zone = visible.trailing_zeros() as usize;
                    d.studio.point = 0;
                }
            }
        }
    }
    d.studio
        .favorites
        .import(settings.map_or(&[], |p| p.favorites.as_slice()));
    d.preferences.curve = 0;
    d.preferences.fan = 0;
    d.preferences.signal_view = false;
    d.preferences.points_page = 0;
}
fn available(v: &View) -> bool {
    !v.in_queue
        && !v.pending
        && !v.paused
        && v.restoration.is_none()
        && v.mode == Mode::default()
        && v.held == Mode::default()
        && !v.scene.needs_consent()
        && !v.scene.retired()
}

impl Settings {
    pub fn load() -> (Self, Option<Look>, Option<String>) {
        let mut state = Self::default();
        match signal_import::saved() {
            Ok(Some(saved)) => {
                state.imported = Some(saved.report());
                (state, Some(saved.look()), None)
            }
            Ok(None) => (state, None, None),
            Err(e) => {
                state.invalid = true;
                (state, None, Some(e))
            }
        }
    }
}

fn page_rows<T>(rows: &[T], page: usize, size: usize) -> impl Iterator<Item = (usize, &T)> {
    rows.iter().skip(page * size).take(size).enumerate()
}

fn turn_page(page: usize, pages: usize, next: bool) -> usize {
    if next {
        (page + 1).min(pages - 1)
    } else {
        page.saturating_sub(1)
    }
}

fn pager(
    s: &mut Sheet,
    id: u32,
    [end, y]: [i32; 2],
    [previous, width, label, label_width, next]: [i32; 5],
    page: usize,
    pages: usize,
) {
    s.btn(id, [end - previous, y, width, 38], "Page précédente")
        .when(page > 0, "Première page");
    s.right(
        [end - label, y, label_width, 38],
        format!("{} / {}", page + 1, pages),
        14,
        INK,
    );
    s.btn(id + 1, [end - next, y, next, 38], "Page suivante")
        .when(page + 1 < pages, "Dernière page");
}

fn detail(s: &mut Sheet, pref: &Settings, v: &View, r: &Report) {
    let [x, y, w, h] = s.work;
    let copies_x = x + w - if pref.cooling().is_some() { 636 } else { 334 };
    s.title([x, y, copies_x - x - 12, 36], "Profil SignalRGB");
    s.btn(4900, [copies_x, y, 168, 36], "Copies locales");
    if pref.cooling().is_some() {
        s.link(
            4250,
            [x + w - 458, y, 294, 36],
            "Ouvrir les courbes SignalRGB",
            "\u{E9D9}",
        );
    }
    s.btn(4216, [x + w - 156, y, 156, 36], "Retour");
    let count = report_groups(r);
    for (i, label) in GROUPS.iter().enumerate() {
        let name = format!("{}  ·  {}", i18n::tr(label), count[i].len());
        s.tab(
            if i == 4 { 4910 } else { 4210 + i as u32 },
            parts([x, y + 55, w, 38], 5, i as i32, 8),
            name,
            pref.group == i,
        );
    }
    let step = ((h - 197) / PAGE as i32).min(52);
    let top = y + 111;
    let accent = [SKY, SOFT, GOLD, DANGER, SKY][pref.group];
    for (i, item) in page_rows(pref.rows(), pref.page, PAGE) {
        let line = top + i as i32 * step;
        s.dot([x + 9, line + (step - 6) / 2, 6, 6], accent);
        s.text([x + 32, line, w - 48, step], item, 15, 400, INK);
        s.fill([x, line + step - 1, w, 1], LINE);
    }
    if pref.rows().is_empty() {
        s.hint(
            [x + 8, top + 6, w - 16, 36],
            "Aucun élément dans cette catégorie.",
        );
    }
    let bot = y + h - 55;
    s.btn(4203, [x, bot, 245, 38], "Revenir au profil initial")
        .when(available(v), WAIT);
    s.btn(4913, [x + 255, bot, 143, 38], "Comparer");
    let layout = [440, 177, 260, 65, 178];
    pager(s, 4214, [x + w, bot], layout, pref.page, pref.pages());
}

pub fn compose(s: &mut Sheet, d: &Desk, v: &View) {
    #[cfg(feature = "mobile-trust-experimental")]
    if d.preferences.trust.compose(s) {
        return;
    }
    #[cfg(feature = "mobile-studio-transport")]
    if mobile::compose(s) {
        return;
    }
    let pref = &d.preferences;
    if let Some(snapshot) = &pref.snapshots {
        snapshot.compose(s);
        return;
    }
    if let Some(compare) = &pref.comparison {
        compare.compose(s, v);
        return;
    }
    if pref.details
        && let Some(r) = &pref.imported
    {
        detail(s, pref, v, r);
        return;
    }
    if let Some(manager) = &pref.manager {
        manager.compose(s, pref, v);
        return;
    }
    let [x, y, w, h] = s.centered(1160);
    let step = ((h - 54) / 5).clamp(89, 118);
    let side = (w * 36 / 100).clamp(296, 370);
    let anchor = x + w - side;
    let saved = pref.imported.is_some();
    // Le pilote mobile ouvre un port local : la ligne Accès local le dit et laisse place au bouton.
    #[cfg(feature = "mobile-studio-transport")]
    let pilot = mobile::entry();
    #[cfg(not(feature = "mobile-studio-transport"))]
    let pilot = false;
    #[cfg(feature = "mobile-trust-experimental")]
    let trust = trust_launch_requested();
    #[cfg(not(feature = "mobile-trust-experimental"))]
    let trust = false;
    let lines = [
        ("Langue", "Interface de Prisme"),
        (
            "Profil SignalRGB",
            if pref.invalid {
                "Copie locale à vérifier."
            } else if saved {
                "Copie locale importée."
            } else {
                "Lecture du profil actif."
            },
        ),
        ("Cooling", "Archiver et relire les profils"),
        (
            "Accès local",
            if trust {
                "Téléphones approuvés et accès mobile privé."
            } else if pilot {
                "Canal privé Windows ; l’aperçu mobile ouvre un port local temporaire."
            } else {
                "Canal privé Windows, sans port réseau."
            },
        ),
        ("Données locales", "Profils, scènes et dispositions"),
    ];
    for (i, (key, desc)) in lines.iter().enumerate() {
        let pos = y + step * i as i32;
        let mid = pos + step / 2;
        let left_width = w
            - side
            - 24
            - match i {
                1 => 311,
                3 if pilot || trust => 178,
                4 => 178,
                _ => 0,
            };
        s.title([x + 4, mid - 26, left_width, 27], *key);
        s.hint([x + 4, mid + 2, left_width, 26], *desc);
        if i < 4 {
            s.fill([x, pos + step - 1, w, 1], LINE);
        }
        let rect = [anchor, mid - 20, side, 40];
        match i {
            0 => {
                s.combo(4200, rect, "Langue", i18n::LANGUAGES[i18n::current()].1);
            }
            1 => {
                s.btn(4911, [anchor - 311, mid - 20, 123, 40], "Comparer");
                s.btn(4900, [anchor - 178, mid - 20, 168, 40], "Copies locales");
                let half = (side - 10) / 2;
                let paired = saved || pref.invalid;
                s.primary(
                    4201,
                    [anchor, mid - 20, if paired { half } else { side }, 40],
                    if saved { "Recharger" } else { "Importer" },
                )
                .when(available(v), WAIT);
                if saved {
                    s.btn(4202, [anchor + half + 10, mid - 20, half, 40], "Détails");
                } else if pref.invalid {
                    s.btn(
                        4203,
                        [anchor + half + 10, mid - 20, half, 40],
                        "Réinitialiser",
                    )
                    .when(available(v), WAIT);
                }
            }
            2 => {
                s.btn(4204, rect, "Configurer");
            }
            3 => {
                let entry = [anchor - 178, mid - 20, 168, 40];
                #[cfg(feature = "mobile-trust-experimental")]
                if trust {
                    s.btn(trust_settings::ENTRY, entry, "Téléphones approuvés");
                }
                if pilot && !trust {
                    s.btn(4940, entry, "Aperçu mobile");
                }
                s.toggle(580, rect, "API locale", d.studio.api.is_some()).explain("L’API peut changer la scène, la couleur ou l’intensité et mettre le moteur en pause.");
            }
            _ => {
                s.btn(4920, [anchor - 178, mid - 20, 168, 40], "Instantanés");
                s.btn(165, rect, "Ouvrir les fichiers locaux");
            }
        }
    }
    s.meta(
        [x + 4, y + h - 42, w - 225, 30],
        if saved && !available(v) {
            WAIT
        } else {
            "L’activation des appareils reste manuelle."
        },
    );
    s.right(
        [x + w - 221, y + h - 42, 221, 30],
        format!("Prisme {}   ·   Windows x64", env!("CARGO_PKG_VERSION")),
        13,
        SOFT,
    );
}

fn reload(hwnd: HWND, d: &mut Desk, v: &View, clear: bool) -> Result<(), String> {
    reject_if(!available(v), WAIT)?;
    let message = state_label(
        clear,
        "Supprimer la copie SignalRGB de Prisme et relire le profil actif ?\n\nLes réglages d’origine resteront intacts.",
        "Relire les réglages de SignalRGB et remplacer la copie locale de Prisme ?\n\nLa scène et la disposition importées seront utilisées en aperçu. Les sorties resteront arrêtées.",
    );
    if !actions::ask(hwnd, "Prisme · SignalRGB", message) {
        return Ok(());
    }
    if clear {
        activate(hwnd, d, None)
    } else {
        activate(hwnd, d, Some(signal_import::read_current()?))
    }
}

fn activate(hwnd: HWND, d: &mut Desk, import: Option<Snapshot>) -> Result<(), String> {
    let look = match &import {
        Some(snap) => snap.look(),
        None => d.lib.startup.as_deref().cloned().unwrap_or_default(),
    };
    reject_if(
        !look.valid() || look.scene.needs_consent(),
        "Réglages invalides",
    )?;
    let fresh = snapshot();
    reject_if(!available(&fresh), WAIT)?;
    if let Some(snap) = import {
        snap.persist()?;
        let report = snap.report();
        d.note = report.summary();
        d.preferences = Settings {
            imported: Some(report),
            details: true,
            ..Default::default()
        };
    } else {
        signal_import::forget()?;
        d.preferences = Settings::default();
        d.note = "Lecture du profil actif.".into();
    }
    apply_preferences(d);
    i18n::init(d.preferences.locale());
    if look.scene.retired() {
        d.look = look;
        actions::stop_playback(d, true);
    } else {
        d.stop_aux();
        command(Command::Preview);
        actions::choose(hwnd, d, &fresh, look, false)?;
        d.playlist = false;
    }
    Ok(())
}

pub fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    #[cfg(feature = "mobile-trust-experimental")]
    if d.page == 16 && trust_settings::handles(id) {
        let auxiliary_active = d.auxiliary_active();
        return d.preferences.trust.click(
            hwnd,
            id,
            auxiliary_active,
            #[cfg(feature = "mobile-trust-thermal-owner")]
            Some(&d.sensors),
        );
    }
    #[cfg(feature = "mobile-studio-transport")]
    if (4940..=4946).contains(&id) || (cfg!(feature = "mobile-studio-remote") && id == 4949) {
        return mobile::click(
            hwnd,
            id,
            #[cfg(feature = "mobile-studio-remote")]
            d,
        );
    }
    if d.preferences.snapshots.is_some() || (4920..=4927).contains(&id) {
        return snapshots::click(hwnd, d, id);
    }
    if d.preferences.comparison.is_some() || (4911..=4919).contains(&id) {
        return compare::click(hwnd, d, v, id);
    }
    match id {
        4200 => {
            let order = i18n::language_order();
            if let Some(language) =
                native::choose(hwnd, id, &order, i18n::current(), |i| i18n::LANGUAGES[i].1)
            {
                i18n::select(language)?;
            }
        }
        4201 | 4203 => return reload(hwnd, d, v, id == 4203),
        4202 if d.preferences.imported.is_some() => d.preferences.details = true,
        4204 => actions::navigate(d, 4),
        4210..=4213 | 4910 => {
            d.preferences.group = if id == 4910 { 4 } else { (id - 4210) as usize };
            d.preferences.page = 0;
        }
        4214 | 4215 => {
            d.preferences.page = turn_page(d.preferences.page, d.preferences.pages(), id == 4215)
        }
        4216 => d.preferences.leave(),
        4900..=4908 => return manager::click(hwnd, d, v, id),
        _ => return Err("Commande indisponible.".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_open_from_the_local_data_row_in_every_language() {
        let mut d = Desk::new();
        d.page = 16;
        d.preferences = Settings::default();
        let v = View::default();
        for &(code, _) in i18n::LANGUAGES {
            i18n::test_language(code);
            let layout = pages::compose(&d, &v, [MIN_W, MIN_H]);
            let ctrl = layout.control(4920).unwrap();
            assert!(ctrl.enabled);
            assert!(ctrl.pos[0] + ctrl.pos[2] < layout.control(165).unwrap().pos[0]);
            if code == "en" {
                assert_eq!(ctrl.title, "Snapshots");
            }
        }
        i18n::test_language("en");
    }

    #[test]
    fn signal_import_comparison_is_read_only_and_reachable_from_each_entry_point() {
        let mut d = Desk::new();
        d.page = 16;
        d.preferences = Settings::default();
        let mut v = View::default();
        let layout = |d: &Desk, v: &View| pages::compose(d, v, [MIN_W, MIN_H]);
        assert!(layout(&d, &v).control(4911).is_some_and(|b| b.enabled));
        d.preferences.manager = Some(manager::Manager::default());
        assert!(!layout(&d, &v).control(4912).unwrap().enabled);
        d.preferences.manager = None;
        d.preferences.details = true;
        d.preferences.imported = Some(Report::default());
        v.mode.usb = 1;
        assert!(layout(&d, &v).control(4913).is_some_and(|b| b.enabled));
        assert_eq!(click(null_mut(), &mut d, &v, 4917), Err(WAIT.into()));
    }

    #[test]
    fn settings_remain_available_but_import_waits_for_preview() {
        let state = Settings::default();
        let mut v = View::default();
        assert_eq!(state.pages(), 1);
        assert!(available(&v));
        v.mode.sdk = true;
        assert!(!available(&v));
        v.mode.sdk = false;
        v.held.usb = 3;
        assert!(!available(&v));
        v.held.usb = 0;
        v.restoration = Some("à vérifier".into());
        assert!(!available(&v));
        v.restoration = None;
        v.scene = Scene::Camera;
        assert!(!available(&v));
        v.scene = Scene::Screen;
        v.in_queue = true;
        assert!(!available(&v));
    }
    #[test]
    fn imported_groups_are_reachable_in_the_compact_layout() {
        let mut d = Desk::new();
        d.page = 16;
        let v = View::default();
        let report = Report {
            retained: (0..15).map(|n| format!("Groupe {n}")).collect(),
            ..Default::default()
        };
        d.preferences = Settings {
            imported: Some(report),
            ..Default::default()
        };
        let layout = |d: &Desk| pages::compose(d, &v, [MIN_W, MIN_H]);
        for id in [4200, 4201, 4202, 4204, 580, 165] {
            assert!(layout(&d).control(id).is_some(), "{id}");
        }
        for id in [4202, 4211, 4215, 4215, 4215] {
            fields::click(null_mut(), &mut d, &v, id).unwrap();
        }
        assert_eq!(d.preferences.page, 2);
        assert!(!layout(&d).control(4215).unwrap().enabled);
        assert!(
            layout(&d)
                .marks
                .iter()
                .any(|m| matches!(m, Mark::Text(_,s,..) if s=="Groupe 14"))
        );
        fields::click(null_mut(), &mut d, &v, 4213).unwrap();
        assert_eq!(d.preferences.page, 0);
        assert!(!layout(&d).control(4214).unwrap().enabled);
        fields::click(null_mut(), &mut d, &v, 4216).unwrap();
        assert!(layout(&d).control(4200).is_some());
        assert_eq!(d.mode.usb, 31);
    }

    #[test]
    fn signal_import_copies_are_accessible_without_the_active_copy_even_during_sync() {
        let mut d = Desk::new();
        d.page = 16;
        d.preferences = Settings::default();
        let mut v = View::default();
        v.mode.usb = 1;
        let initial = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(!initial.control(4201).unwrap().enabled);
        assert!(initial.control(4900).is_some_and(|b| b.enabled));
        d.preferences.manager = Some(manager::Manager::default());
        for size in [[MIN_W, MIN_H], [1344, 836], [1920, 1080]] {
            let sheet = pages::compose(&d, &v, size);
            let [x, y, w, h] = sheet.work;
            for id in [
                4201, 4901, 4902, 4903, 4904, 4905, 4906, 4907, 4908, 4216, 165,
            ] {
                let b = sheet.control(id).unwrap();
                let [left, top, width, height] = b.pos;
                assert!(
                    left >= x && top >= y && left + width <= x + w && top + height <= y + h,
                    "{id}"
                );
                for other in sheet.controls.iter().filter(|b| b.id != id) {
                    let [a, b, c, e] = other.pos;
                    assert!(
                        left + width <= a || a + c <= left || top + height <= b || b + e <= top,
                        "{id} overlaps {}",
                        other.id
                    );
                }
            }
            assert!(!sheet.control(4903).unwrap().enabled);
            assert!(!sheet.control(4905).unwrap().enabled);
            assert!(!sheet.control(4908).unwrap().enabled);
        }
        for id in [4201, 4905, 4908] {
            assert_eq!(fields::click(null_mut(), &mut d, &v, id), Err(WAIT.into()));
        }
        fields::click(null_mut(), &mut d, &v, 4216).unwrap();
        assert!(
            pages::compose(&d, &v, [MIN_W, MIN_H])
                .control(4200)
                .is_some()
        );
    }

    #[test]
    fn signal_import_report_has_a_local_device_view_and_a_shortcut_to_copies() {
        let mut d = Desk::new();
        d.page = 16;
        d.preferences = Settings {
            details: true,
            imported: Some(Report {
                device_rows: (0..16).map(|n| format!("LED {n}")).collect(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let v = View::default();
        for id in [4910, 4215, 4215] {
            fields::click(null_mut(), &mut d, &v, id).unwrap();
        }
        let sheet = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(sheet.control(4900).is_some_and(|b| b.enabled));
        assert!(!sheet.control(4215).unwrap().enabled);
        assert!(
            sheet
                .marks
                .iter()
                .any(|m| matches!(m,Mark::Text(_,s,..) if s=="LED 15"))
        );
    }
}
