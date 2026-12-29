//! Fiche d’un canal importé : jumelage, étalonnage, courbe et transfert possible.
use super::*;
use crate::cooling::{association, display_label};

pub(super) const SECTIONS: [&str; 8] = [
    "Sondes de vitesse",
    "Sondes de température",
    "Capteurs personnalisés",
    "Mesure et extensions",
    "Fenêtre et icônes",
    "Préférences",
    "Courbes et sources",
    "Autonomie et UEFI",
];
pub(super) const TRANSFER: usize = SECTIONS.len() - 1;

pub(super) fn number(v: &Json, unit: &str) -> String {
    v.as_number().map_or_else(
        || "—".into(),
        |n| format!("{n}{unit}").replace('.', crate::i18n::decimal()),
    )
}
fn flag(v: &Json) -> &'static str {
    match v.as_bool() {
        Some(true) => "Oui",
        Some(false) => "Non",
        None => "—",
    }
}
pub(super) fn rpm_bounds(cfg: &Json) -> Option<[i32; 2]> {
    crate::cooling::calibration::imported_bounds(&cfg["Calibration"])
}
pub(super) fn rpm_summary(cfg: &Json) -> (&'static str, Option<[i32; 2]>) {
    let bounds = rpm_bounds(cfg);
    let input = &cfg["Calibration"];
    let label = if bounds.is_some() {
        "Bornes des points importés utilisables"
    } else if input.is_null() || input.as_array().is_some_and(Vec::is_empty) {
        "Aucun étalonnage enregistré."
    } else {
        "Aucun point importé utilisable"
    };
    (label, bounds)
}
pub(super) fn max_rpm(cfg: &Json) -> Option<i32> {
    rpm_bounds(cfg).map(|[_, max]| max)
}
pub(super) fn pairing(data: &Cooling, i: usize) -> String {
    let fc = &data.settings[ROOT];
    let Some(id) = fc["Controls"][i]["PairedFanSensor"]["Identifier"].as_str() else {
        return crate::i18n::text("Sans sonde associée");
    };
    match association(fc, id) {
        Ok(Some((sensor, _))) => fc["FanSensors"][sensor]["NickName"]
            .as_str()
            .map_or_else(|| crate::i18n::text("Sonde associée"), display_label),
        Ok(None) => crate::i18n::text("Sans sonde associée"),
        Err(()) => crate::i18n::text("Association ambiguë"),
    }
}
pub(super) fn source(curve: &Json) -> &'static str {
    let cfg = &curve["SelectedTempSource"];
    let Some(key) = cfg["Identifier"].as_str() else {
        return if cfg.is_null() {
            "Sans source directe"
        } else {
            "Source personnalisée"
        };
    };
    if key.len() > 1024 {
        return "Sonde de température";
    }
    let id = key.to_ascii_lowercase();
    if id.contains("gpu") || id.contains("nvapi") {
        "Température GPU"
    } else if id.contains("cpu") {
        "Température CPU"
    } else if id.contains("/lpc/") {
        "Sonde de carte mère"
    } else {
        "Sonde de température"
    }
}

fn pair(s: &mut Sheet, [x, y, w, h]: Area, title: &str, value: impl Into<String>) {
    let m = w * 54 / 100;
    s.meta([x, y, m, h], title);
    s.right([x + m, y, w - m, h], value, 14, INK);
}

pub(in crate::ui::instruments) fn curve_details(
    s: &mut Sheet,
    p: &Cooler,
    data: &Cooling,
    a: Area,
) {
    let [x, y, w, h] = s.inspector(a, 16);
    s.title([x, y, w, 26], "Source et réponse");
    let curve = &data.settings[ROOT]["FanCurves"][p.curve];
    s.hint([x, y + 31, w, 25], source(curve));
    let hyst = &curve["HysteresisConfig"];
    let temp = |key: &str| number(&curve[key], " °C");
    let band = |key: &str| number(&hyst[key], " °C");
    let delay = |key: &str| number(&hyst[key], " s");
    let ignore = flag(&hyst["IgnoreHysteresisAtLimits"]);
    for (i, (title, n)) in [
        ("Hystérésis en hausse", band("HysteresisValueUp")),
        ("Délai en hausse", delay("ResponseTimeUp")),
        ("Hystérésis en baisse", band("HysteresisValueDown")),
        ("Délai en baisse", delay("ResponseTimeDown")),
        ("Ignorer aux limites", ignore.into()),
        ("Température min.", temp("MinimumTemperature")),
        ("Température max.", temp("MaximumTemperature")),
    ]
    .into_iter()
    .enumerate()
    {
        pair(s, [x, y + 61 + 25 * i as i32, w, 24], title, n);
    }
    s.fill([x, y + 249, w, 1], LINE);
    s.title([x, y + 261, w, 26], "Contrôles associés");
    let mut linked = data
        .channels
        .iter()
        .enumerate()
        .filter_map(|(i, ch)| (data.curve_for(i) == Some(p.curve)).then_some(ch))
        .peekable();
    if linked.peek().is_none() {
        s.meta([x, y + 295, w, 24], "Aucun contrôle associé.");
    }
    for (i, ch) in linked.take(((h - 296) / 25).max(0) as usize).enumerate() {
        s.verbatim([x, y + 295 + 25 * i as i32, w, 25], &ch.name, 14, 600, INK);
    }
}

pub(super) fn channel(s: &mut Sheet, p: &Cooler, data: &Cooling, i: usize) {
    let Some(ch) = data.channels.get(i) else {
        return;
    };
    let cfg = &data.settings[ROOT]["Controls"][i];
    let [[l, t, cw, _], right] = panels(s);
    s.combo(554, [l, t, cw, 36], "Contrôle", &ch.name);
    let (mode, tone) = if ch.enabled {
        (state_label(ch.manual, "Manuel", "Automatique"), SKY)
    } else {
        ("Inactif", SOFT)
    };
    let third = cw / 3;
    s.text([l, t + 47, third, 32], mode, 14, 600, tone);
    let linked = data.curve_for(i).is_some();
    s.btn(555, [l + third, t + 47, third - 6, 32], "Voir la courbe")
        .when(linked, "Aucune courbe unique associée.");
    let draft = p.drafts.contains_key(&(data.selected, i));
    let action = state_label(draft, "Reprendre", "Simuler");
    s.btn(558, [l + 2 * cw / 3, t + 47, third, 32], action);
    for (n, (title, key, unit)) in [
        ("Montée", "SelectedCommandStepUp", " %/s"),
        ("Descente", "SelectedCommandStepDown", " %/s"),
        ("Démarrage", "SelectedStart", " %"),
        ("Arrêt", "SelectedStop", " %"),
        ("Décalage", "SelectedOffset", " %"),
        ("Minimum", "MinimumPercent", " %"),
        ("Maximum", "MaximumPercent", " %"),
        ("Consigne manuelle", "ManualControlValue", " %"),
        ("Application forcée", "ForceApply", ""),
        ("Carte masquée", "IsHidden", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let value = if unit.is_empty() {
            flag(&cfg[key]).to_owned()
        } else {
            number(&cfg[key], unit)
        };
        pair(s, [l, t + 91 + 31 * n as i32, cw, 29], title, value);
    }
    let [l, t, cw, ch] = right;
    s.title([l, t, cw, 28], "Étalonnage");
    s.verbatim([l, t + 32, cw, 27], pairing(data, i), 14, 500, SOFT);
    let rows = cfg["Calibration"].as_array().map_or(&[][..], Vec::as_slice);
    let per = ((ch - 130) / 26).clamp(1, 24) as usize;
    let total = rows.len().div_ceil(per);
    let index = p.detail_page.get().min(total.saturating_sub(1));
    p.detail_page.set(index);
    if rows.is_empty() {
        s.hint([l, t + 70, cw, 26], "Aucun étalonnage enregistré.");
        return;
    }
    for (k, title) in ["Consigne", "Vitesse", "À éviter"].into_iter().enumerate() {
        s.meta(parts([l, t + 66, cw, 24], 3, k as i32, 8), title);
    }
    s.fill([l, t + 94, cw, 1], CONTROL_LINE);
    for (n, pt) in page(rows, index, per).iter().enumerate() {
        let row = [l, t + 98 + 26 * n as i32, cw, 25];
        for (k, value) in [
            number(&pt[0], " %"),
            number(&pt[1], " tr/min"),
            flag(&pt[2]).to_owned(),
        ]
        .into_iter()
        .enumerate()
        {
            s.text(parts(row, 3, k as i32, 8), value, 14, 500, INK);
        }
    }
    pager(s, 4164, [l, t + ch - 32, cw, 32], index, total);
}

struct SettingsPage {
    rows: Vec<(String, String)>,
    page: usize,
    total: usize,
}

impl SettingsPage {
    fn build(
        total: usize,
        requested: usize,
        per: usize,
        render: impl FnMut(usize) -> (String, String),
    ) -> Self {
        let page = requested.min(total.div_ceil(per).saturating_sub(1));
        let first = page * per;
        let rows = (first..total.min(first + per)).map(render).collect();
        Self { rows, page, total }
    }
}

// Ne formater que la page visible. Le fichier original reste complet dans la
// copie privée, sans présenter les identifiants ou chemins de modules tiers.
fn settings_page(data: &Cooling, section: usize, requested: usize, per: usize) -> SettingsPage {
    let fc = &data.settings[ROOT];
    if section <= 2 {
        let key = ["FanSensors", "TemperatureSensors", "CustomSensors"][section];
        let list = fc[key].as_array().map_or(&[][..], Vec::as_slice);
        return SettingsPage::build(list.len(), requested, per, |i| {
            let node = &list[i];
            let name = node["NickName"]
                .as_str()
                .or_else(|| node["Name"].as_str())
                .map_or_else(
                    || crate::i18n::text(format!("Sonde {}", i + 1)),
                    display_label,
                );
            let value = if section == 0 {
                match node["Identifier"].as_str().map(|id| association(fc, id)) {
                    Some(Ok(Some((_, j)))) => fc["Controls"][j]["NickName"]
                        .as_str()
                        .map_or_else(|| crate::i18n::text("Sans contrôle"), display_label),
                    Some(Err(())) => crate::i18n::text("Association ambiguë"),
                    _ => crate::i18n::text("Sans contrôle"),
                }
            } else if node["IsHidden"] == true {
                crate::i18n::text("Masquée")
            } else {
                crate::i18n::text("Visible")
            };
            (name, value)
        });
    }
    if section == 6 {
        return SettingsPage::build(data.curves.len(), requested, per, |i| {
            (
                data.curves[i].name.clone(),
                crate::i18n::text(source(&fc["FanCurves"][i])),
            )
        });
    }
    let preferences = &data.preferences;
    let mut options = Vec::new();
    let mut option = |node, key: &str, title| {
        let node: &Json = node;
        if !matches!(&node[key], Json::Object(_) | Json::Null) {
            options.push((title, &node[key]));
        }
    };
    if section == 3 {
        let sensors = &data.settings["Sensors"];
        option(&sensors["AdlxWrapperSettings"], "Enabled", "AMD ADLX");
        option(&sensors["NvAPIWrapperSettings"], "Enabled", "NVIDIA NVAPI");
        option(
            &sensors["NvAPIWrapperSettings"],
            "ZeroRPMOverride",
            "NVIDIA · mode zéro tour",
        );
        option(sensors, "DisabledPlugins", "Extensions désactivées");
        option(
            sensors,
            "DisableStorageSensors",
            "Sondes de stockage désactivées",
        );
        for (key, title) in [
            ("CPU", "Processeur"),
            ("GPU", "Carte graphique"),
            ("Controller", "Contrôleur"),
            ("EmbeddedEC", "Contrôleur intégré"),
            ("Memory", "Mémoire"),
            ("Motherboard", "Carte mère"),
            ("PowerMonitor", "Mesure de puissance"),
            ("PSU", "Alimentation"),
            ("Storage", "Stockage"),
            ("StorageUpdateInterval", "Intervalle des sondes de stockage"),
            ("ZeroRPMOverride", "Mode zéro tour"),
            ("ExcludeUsbStorage", "Exclure le stockage USB"),
        ] {
            option(&sensors["LibreHardwareMonitorSettings"], key, title);
        }
    } else if section == 4 {
        for (key, title) in [
            ("Fahrenheit", "Fahrenheit"),
            ("HideCalibration", "Étalonnage masqué"),
            ("HorizontalUIOrientation", "Disposition horizontale"),
            ("ShowHiddenCards", "Cartes masquées visibles"),
            ("SelectedTheme", "Thème"),
            ("PrimaryColor", "Couleur principale"),
            ("SecondaryColor", "Couleur secondaire"),
            ("SyncThemeWithWindows", "Thème de Windows"),
            (
                "SyncTrayIconColorWithWindows",
                "Couleur des icônes de Windows",
            ),
            ("TrayIconColor", "Couleur des icônes"),
            ("TrayIcons", "Icônes de notification"),
        ] {
            option(&data.settings["MainWindow"], key, title);
        }
    } else {
        for (key, title) in [
            ("CultureSymbol", "Langue"),
            ("FontFamily", "Police"),
            ("StartMinimized", "Démarrage réduit"),
            ("LeftDrawerOpen", "Volet ouvert"),
            ("DisableDonationPopup", "Rappel de don désactivé"),
            ("DisablePawnIoPopup", "Rappel PawnIO désactivé"),
            ("Width", "Largeur"),
            ("Height", "Hauteur"),
            ("Left", "Position horizontale"),
            ("Top", "Position verticale"),
            ("WindowState", "État de la fenêtre"),
        ] {
            option(&preferences["Main"], key, title);
        }
        option(
            &preferences["Updater"],
            "CheckForUpdateAtStartup",
            "Rechercher les mises à jour",
        );
    }
    SettingsPage::build(options.len(), requested, per, |i| {
        let (title, val) = options[i];
        let value = match val {
            Json::Bool(v) => crate::i18n::text(if *v { "Oui" } else { "Non" }),
            Json::Number(v) => v.to_string(),
            Json::String(v) => display_label(v),
            Json::Array(v) => v.len().to_string(),
            _ => unreachable!(),
        };
        (crate::i18n::text(title), value)
    })
}

fn transfer(s: &mut Sheet, p: &Cooler, data: &Cooling, [x, y, w, h]: Area, right: Area) {
    use crate::cooling::transfer::Exclusion::*;
    let count = data.channels.len();
    let i = p.detail_page.get().min(count.saturating_sub(1));
    p.detail_page.set(i);
    let Some(ch) = data.channels.get(i) else {
        s.hint([x, y + 52, w, 24], "Aucun contrôle associé.");
        return;
    };
    s.combo(554, [x, y + 44, w, 36], "Contrôle", &ch.name);
    s.verbatim([x, y + 86, w, 25], &ch.curve, 15, 600, INK);
    let check = data.transfer(i);
    let label = |reason| match reason {
        Protected => "Connecteur et repli non vérifiés",
        Control => "Contrôle protégé ou inactif",
        MissingPair => "Sans sonde associée",
        UnresolvedPair => "Association ambiguë",
        Curve => "Courbe non transférable",
        Points => "Aucun point importé utilisable",
        Source => "Source non vérifiée",
        StartStop => "Seuils de démarrage et d’arrêt",
        Limits => "Limites ou décalage",
        Response => "Délais et hystérésis",
        Ramp => "Vitesse de variation",
    };
    let probe = [MissingPair, UnresolvedPair]
        .into_iter()
        .find(|r| check.exclusions.contains(r))
        .map_or_else(|| pairing(data, i), |r| crate::i18n::text(label(r)));
    let probe = format!("{} · {probe}", tr("Sondes de vitesse"));
    s.verbatim([x, y + 111, w, 24], probe, 14, 400, SOFT);
    s.fill([x, y + 141, w, 1], LINE);
    s.hint([x, y + 147, w, 25], "Points du profil importé");
    let fc = &data.settings[ROOT];
    let ctrl = &fc["Controls"][i];
    let count_points = check.points.len() as i32;
    if check.points.is_empty() {
        s.meta([x, y + 178, w, 24], "Aucun point importé utilisable");
    } else {
        for (j, [temp, duty]) in check.points.into_iter().enumerate() {
            let cell = |dy| parts([x, y + dy, w, 24], count_points, j as i32, 6);
            s.verbatim(cell(175), format!("{temp} °C"), 14, 400, SOFT);
            s.verbatim(cell(199), format!("{duty} %"), 15, 600, INK);
        }
    }
    let row = |n| [x, y + 235 + n * 30, w, 26];
    let values = |cfg: &Json, a: &str, b: &str, unit| {
        format!("↑ {}    ↓ {}", number(&cfg[a], unit), number(&cfg[b], unit))
    };
    if !check.exclusions.contains(&Curve)
        && let Some(j) = data.curve_for(i)
    {
        let graph = &fc["FanCurves"][j];
        let band = &graph["HysteresisConfig"];
        let thermal = if check.exclusions.contains(&Source) {
            label(Source)
        } else {
            source(graph)
        };
        pair(s, row(0), "Source", thermal);
        let delay = values(band, "ResponseTimeUp", "ResponseTimeDown", " s");
        let hysteresis = values(band, "HysteresisValueUp", "HysteresisValueDown", " °C");
        pair(s, row(1), "Délai", delay);
        pair(s, row(2), "Hystérésis", hysteresis);
    }
    let ramp = values(
        ctrl,
        "SelectedCommandStepUp",
        "SelectedCommandStepDown",
        " %/s",
    );
    let thresholds = values(ctrl, "SelectedStart", "SelectedStop", " %");
    pair(s, row(3), "Vitesse de variation", ramp);
    pair(s, row(4), "Seuils de démarrage et d’arrêt", thresholds);
    s.btn(4166, [x, y + h - 32, w - 148, 32], "Détails et étalonnage");
    pager(s, 4164, [x, y + h - 32, w, 32], i, count);
    let [x, y, w, _] = inset(right, 16);
    s.text(
        [x, y, w, 26],
        "Aucune équivalence UEFI vérifiée",
        14,
        600,
        GOLD,
    );
    s.hint(
        [x, y + 28, w, 24],
        if cfg!(prisme_live) {
            "Un seul logiciel de ventilation à la fois."
        } else {
            "Garde ton logiciel de ventilation actif."
        },
    );
    s.fill([x, y + 62, w, 1], LINE);
    for (j, reason) in check.exclusions.into_iter().enumerate() {
        s.hint([x, y + 72 + j as i32 * 30, w, 26], label(reason));
    }
}

pub(super) fn settings(s: &mut Sheet, p: &Cooler, data: &Cooling, live: simulation::Live<'_>) {
    let (left, right) = s.stage();
    let [x, y, w, h] = s.inspector(left, 16);
    s.panel(right);
    s.combo(553, [x, y, w, 36], "Réglages importés", SECTIONS[p.section]);
    if p.section == TRANSFER {
        return transfer(s, p, data, [x, y, w, h], right);
    }
    let fc = &data.settings[ROOT];
    let top = if p.section == 0 { 70 } else { 49 };
    let per = ((h - top - 38) / 28).clamp(1, 128) as usize;
    let SettingsPage { rows, page, total } =
        settings_page(data, p.section, p.detail_page.get(), per);
    p.detail_page.set(page);
    if rows.is_empty() {
        s.hint(
            [x, y + 52, w, 24],
            "Aucune valeur enregistrée pour cette rubrique.",
        );
    } else {
        let split = if p.section <= 2 || p.section == 6 {
            w / 2
        } else {
            w * 2 / 3
        };
        if p.section == 0 {
            s.meta([x, y + 43, split - 8, 24], "Sonde");
            s.meta([x + split, y + 43, w - split, 24], "Contrôle associé");
        }
        for (n, (title, value)) in rows.iter().enumerate() {
            let t = y + top + n as i32 * 28;
            s.verbatim([x, t, split - 8, 26], title, 13, 400, SOFT);
            s.verbatim([x + split, t, w - split, 26], value, 14, 600, INK);
        }
        pager(s, 4164, [x, y + h - 32, w, 32], page, total.div_ceil(per));
    }
    let [x, y, w, _] = inset(right, 16);
    s.title([x, y, w, 29], "Bibliothèque locale");
    s.hint([x, y + 39, w, 24], "Profil actif à l’import");
    let current = if data.current.is_empty() {
        "—"
    } else {
        &data.current
    };
    s.verbatim([x, y + 63, w, 28], current, 15, 600, INK);
    for (i, (title, n)) in [
        ("Profils", data.profiles.len()),
        ("Contrôles", data.channels.len()),
        ("Courbes", data.curves.len()),
        (
            "Sondes de vitesse",
            fc["FanSensors"].as_array().map_or(0, Vec::len),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        pair(s, [x, y + 107 + i as i32 * 27, w, 26], title, n.to_string());
    }
    s.meta(
        [x, y + 230, w, 24],
        if data.demo {
            DEMO_ONLY
        } else if cfg!(feature = "studio-lab") {
            "Banc d’essai en lecture seule."
        } else {
            "Copie chiffrée pour ton compte Windows."
        },
    );
    s.meta(
        [x, y + 254, w, 24],
        "Consulter ces réglages ne change aucune vitesse.",
    );
    let board = fresh_board(live);
    let source = board.map_or("—", |b| b.source);
    s.fill([x, y + 284, w, 1], LINE);
    s.title([x, y + 291, w - 86, 26], "Carte mère");
    s.right([x + w - 86, y + 291, 86, 26], source, 14, INK);
    for (n, metric) in [
        Metric::CpuTemperature,
        Metric::CpuRpm,
        Metric::CaseRpm,
        Metric::PumpRpm,
    ]
    .into_iter()
    .enumerate()
    {
        let unit = if metric == Metric::CpuTemperature {
            "°C".into()
        } else {
            crate::i18n::tr("tr/min")
        };
        let value = live
            .and_then(|v| metric.live(v.metrics, v.now))
            .map_or_else(|| "—".into(), |n| format!("{n} {unit}"));
        let row = [x, y + 320 + n as i32 * 25, w, 25];
        pair(s, row, metric.title(), value);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn displayed_rpm_excludes_avoided_points_and_rejects_bad_tables() {
        let cfg = |values| json!({"Calibration":values});
        let avoided = cfg(json!([
            [20, 0, false],
            [50, 1650, false],
            [100, 2400, true]
        ]));
        let duplicate = cfg(json!([
            [30, 900, false],
            [30, 1500, false],
            [70, 2000, false]
        ]));
        let excluded = cfg(json!([[30, 900, true], [60, 1500, true], [70, 2000, true]]));
        assert_eq!(max_rpm(&avoided), Some(1650));
        assert_eq!(max_rpm(&duplicate), None);
        let unusable = ("Aucun point importé utilisable", None);
        assert_eq!(rpm_summary(&excluded), unusable);
        let sparse = cfg(json!([
            [0, 0, false],
            [25, 800, true],
            [50, 1650, false],
            [90, 1900, true]
        ]));
        assert_eq!(
            rpm_summary(&sparse),
            ("Bornes des points importés utilisables", Some([0, 1650]))
        );
        let table =
            crate::cooling::calibration::Calibration::read(&sparse["Calibration"], None).unwrap();
        assert_eq!(
            (table.rpm(0), table.rpm(25), table.duty(800)),
            (Some(0), None, None)
        );
        assert_eq!(
            rpm_summary(&cfg(json!([]))),
            ("Aucun étalonnage enregistré.", None)
        );
        assert_eq!(rpm_summary(&cfg(json!("invalid"))), unusable);
    }
    use super::*;
    use serde_json::json;

    fn settings_desk(data: Cooling, section: usize) -> Desk {
        let mut d = Desk::new();
        d.page = 4;
        d.cooler.refresh(Ok(data));
        d.cooler.view = FanView::Settings;
        d.cooler.section = section;
        d
    }

    #[test]
    fn transfer_never_identifies_a_rejected_sensor_from_its_leftover_name() {
        for mode in ["None", "unknown"] {
            let mut data = Cooling::example("Canal", "Courbe");
            let fc = &mut data.settings[ROOT];
            fc["Controls"][0]["Identifier"] = json!("/lpc/chip/control/0");
            fc["Controls"][0]["NickName"] = json!("Canal A");
            fc["Controls"][0]["PairedFanSensor"] =
                json!({"Mode":mode,"Identifier":"/lpc/chip/fan/0"});
            fc["FanSensors"] =
                json!([{"Identifier":"/lpc/chip/fan/0","NickName":"Old tachometer"}]);
            let graph = &mut fc["FanCurves"][0];
            graph["IsHidden"] = json!(false);
            graph["Points"] = json!(["40,35", "80,100"]);
            graph["SelectedTempSource"] = json!({"Identifier":"custom/gpu"});
            let mut d = settings_desk(data, TRANSFER);
            let page = pages::compose(&d, &View::default(), [950, MIN_H]);
            assert!(page.control(554).is_some());
            for text in [
                "Old tachometer",
                crate::i18n::tr("Température GPU").as_ref(),
            ] {
                assert!(!texts(&page).any(|v| v.contains(text)), "{text}");
            }
            super::super::click(std::ptr::null_mut(), &mut d, 4166).unwrap();
            assert!(matches!(d.cooler.view, FanView::Channel(0)));
            let channel = pages::compose(&d, &View::default(), [950, MIN_H]);
            assert!(
                !texts(&channel).any(|v| v.contains("Old tachometer")),
                "{mode}"
            );
            let settings = settings_page(d.cooler.data.as_ref().unwrap(), 0, 0, 1);
            assert_ne!(settings.rows[0].1, "Canal A");
        }
    }

    #[test]
    fn transfer_pages_stay_read_only_and_reach_every_group() {
        let mut data = Cooling::example("Canal", "Courbe");
        let curve = &mut data.settings[ROOT]["FanCurves"][0];
        curve["IsHidden"] = json!(false);
        curve["Points"] = json!(["40,35", "50,45", "60,55", "70,70", "80,100"]);
        curve["HysteresisConfig"] = json!({"ResponseTimeUp":4,"ResponseTimeDown":10});
        let before = data.settings.clone();
        let section = SECTIONS
            .iter()
            .position(|s| *s == "Autonomie et UEFI")
            .unwrap();
        let mut d = settings_desk(data, section);
        for size in [[950, MIN_H], [1344, 836]] {
            let page = pages::compose(&d, &View::default(), size);
            layout::assert_page_geometry(&page, size);
            assert_eq!(page.control(554).unwrap().title, "Canal A");
            for expected in ["40 °C", "35 %", "80 °C", "100 %", "4 s", "10 s"] {
                assert!(texts(&page).any(|v| v.contains(expected)), "{expected}");
            }
            assert!(!page.control(4164).unwrap().enabled);
            super::super::click(std::ptr::null_mut(), &mut d, 4165).unwrap();
            let next = pages::compose(&d, &View::default(), size);
            assert_eq!(next.control(554).unwrap().title, "Canal B");
            assert!(!next.control(4165).unwrap().enabled);
            super::super::click(std::ptr::null_mut(), &mut d, 4164).unwrap();
        }
        super::super::click(std::ptr::null_mut(), &mut d, 4166).unwrap();
        assert!(matches!(d.cooler.view, FanView::Channel(0)));
        assert_eq!(d.cooler.data.as_ref().unwrap().settings, before);
        assert!(d.cooler.drafts.is_empty() && !d.cooler.modified());
    }

    #[test]
    fn previous_page_after_resize_uses_the_displayed_page() {
        let data = Cooling {
            settings: json!({(ROOT):{
                "FanSensors": (0..48).map(|i| json!({"Name": format!("Sonde {i}")})).collect::<Vec<_>>()
            }}),
            ..Default::default()
        };
        let mut d = settings_desk(data, 0);
        let v = View::default();
        for _ in 0..3 {
            let compact = pages::compose(&d, &v, [950, MIN_H]);
            assert!(compact.control(4165).unwrap().enabled);
            super::super::click(std::ptr::null_mut(), &mut d, 4165).unwrap();
        }
        let size = [1920, 1080];
        let large = pages::compose(&d, &v, size);
        assert!(large.control(4164).unwrap().enabled);
        assert!(!large.control(4165).unwrap().enabled);
        super::super::click(std::ptr::null_mut(), &mut d, 4164).unwrap();
        let first = pages::compose(&d, &v, size);
        assert!(!first.control(4164).unwrap().enabled);
        assert!(first.control(4165).unwrap().enabled);
    }

    #[test]
    fn settings_only_format_visible_rows_and_never_guess_ambiguous_pairs() {
        let mut data = Cooling {
            settings: json!({(ROOT):{
                "Controls":[{"NickName":"é".repeat(1024),"PairedFanSensor":{"Identifier":"shared"}}],
                "FanSensors":(0..64).map(|i|json!({"Identifier":"shared","NickName":format!("Sonde {i}")})).collect::<Vec<_>>()
            }}),
            preferences: json!({"Main":{"CultureSymbol":"fr", "FontFamily":"é".repeat(1024)}}),
            ..Default::default()
        };
        let page = settings_page(&data, 0, 3, 5);
        assert_eq!((page.page, page.total, page.rows.len()), (3, 64, 5));
        assert_eq!(page.rows[0].0, "Sonde 15");
        assert!(
            page.rows
                .iter()
                .all(|(_, v)| v == &crate::i18n::text("Association ambiguë"))
        );
        assert_eq!(pairing(&data, 0), crate::i18n::text("Association ambiguë"));
        let last = settings_page(&data, 0, usize::MAX, 5);
        assert_eq!((last.page, last.rows.len()), (12, 4));
        let prefs = settings_page(&data, 5, 1, 1);
        assert_eq!((prefs.total, prefs.rows.len()), (2, 1));
        assert!(prefs.rows[0].1.chars().count() <= 128);
        data.settings[ROOT]["FanSensors"] =
            json!([{"Identifier":"shared","NickName":"è".repeat(1024)}]);
        let page = settings_page(&data, 0, 0, 5);
        assert!(page.rows[0].0.chars().count() <= 128);
        assert!(page.rows[0].1.chars().count() <= 128);
        assert!(pairing(&data, 0).chars().count() <= 128);
        let mut visited = Vec::new();
        let _ = SettingsPage::build(4096, 2, 5, |i| {
            visited.push(i);
            Default::default()
        });
        assert_eq!(visited, [10, 11, 12, 13, 14]);
    }
}
