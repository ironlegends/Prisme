//! Page Appareils : état, zones et détail de chaque sortie.
use super::*;
use crate::vengeance;

pub(super) fn output_keys(row: usize) -> &'static [&'static str] {
    match row {
        0..=4 => crate::hardware::keys(crate::hardware::MODELS[row].0),
        5 => &["govee"],
        6 => &["ram89", "ram91", "gpu"],
        _ => &[],
    }
}

// Dix points du tampon calculé. Ils ne mesurent pas la lumière physique.
pub(super) fn output_samples(v: &View, keys: &[&str]) -> [u32; 10] {
    let points = keys.iter().filter_map(|k| v.samples.get(*k));
    let n: usize = points.clone().map(Vec::len).sum();
    if n == 0 {
        return [LINE; 10];
    }
    std::array::from_fn(|i| {
        let mut offset = i * (n - 1) / 9;
        for zone in points.clone() {
            if let Some(&c) = zone.get(offset) {
                return rgb(c);
            }
            offset -= zone.len();
        }
        LINE
    })
}

/// Bouton d’un appareil que Prisme pilote lui-même : 87 pour la carte, 88 pour la RAM.
fn native(v: &View, row: usize) -> Option<u32> {
    let mut own = [(v.gpu, 87), (v.ram, 88)].into_iter().filter(|o| o.0);
    own.nth(row.checked_sub(6)?).map(|(_, id)| id)
}

fn device_keys(d: &Desk, v: &View, row: usize) -> Vec<&'static str> {
    if row < 6 {
        return output_keys(row).to_vec();
    }
    let mut keys = output_keys(6).to_vec();
    match native(v, row) {
        Some(id) => keys.retain(|&k| (k == "gpu") == (id == 87)),
        // Le serveur garde ce que Prisme ne pilote pas.
        None => keys.retain(|&k| if k == "gpu" { !v.gpu } else { !v.ram }),
    }
    if native(v, row).is_none() {
        let targets = d.openrgb.devices(v);
        if !targets.is_empty() {
            keys.retain(|&k| targets.iter().any(|id| id == k));
        } else if d.openrgb.current().is_ok_and(|l| !l.direct.is_empty()) {
            keys.clear();
        }
    }
    keys
}

pub(super) fn zone_label(v: &View, (key, name): (&str, &str)) -> String {
    format!("{name}  ·  {} LED", point_count(v, key))
}

const NO_ZONE: &str = "Aucune zone dans ce profil.";

pub(super) fn inspect(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    let paint = id >= 850;
    let keys = device_keys(d, v, (id % 10) as usize);
    let choices = keys
        .iter()
        .filter_map(|key| ZONES.iter().position(|(k, _)| k == key))
        .collect::<Vec<_>>();
    let choice = match choices.as_slice() {
        [] => return Err(NO_ZONE.into()),
        [only] => Some(*only),
        many => native::choose(hwnd, id, many, d.zone, |i| zone_label(v, ZONES[i])),
    };
    let Some(zone) = choice else { return Ok(()) };
    placement::select(d, zone);
    d.segment = 0;
    actions::navigate(d, if paint { 15 } else { 2 });
    Ok(())
}

fn output_detail(d: &Desk, v: &View, row: usize, title: &str, keys: &[&str]) -> String {
    if row == 5 {
        return if v.paired.is_none() {
            "LAN · Choisir un appareil".into()
        } else if v.lamp_issue.is_some() {
            "Hors synchronisation".into()
        } else if v.reconnecting {
            "Reconnexion…".into()
        } else {
            lamp_detail(v)
        };
    }
    let total = keys.iter().map(|k| paint::count(k)).sum::<usize>();
    match native(v, row) {
        Some(87) => return format!("NVIDIA  ·  {total} LED"),
        Some(_) if d.memory.is_some() => return "Démarrage…".into(),
        Some(_) if !v.ram_active() && v.owners.iter().any(|name| name.starts_with("signalrgb")) => {
            return "Bloquée par SignalRGB".into();
        }
        Some(_) if !vengeance::ready() => return "Autorisation Windows requise".into(),
        Some(_) if vengeance::exposed() => return vengeance::WARNING.into(),
        Some(_) => return format!("SMBus  ·  {total} LED"),
        None => {}
    }
    if row == 6 {
        if let Ok(list) = d.openrgb.current()
            && list.active_targets() > 0
        {
            return format!("OpenRGB  ·  {} LED", list.active_points());
        }
        return "Profils  ·  RAM et GPU".into();
    }
    if !v.usb.iter().any(|n| n == title) {
        return "USB non détecté".into();
    }
    let count = keys.len();
    let plural = if count > 1 { "s" } else { "" };
    format!("USB  ·  {count} zone{plural}  ·  {total} LED")
}

pub fn outputs(s: &mut Sheet, d: &Desk, v: &View) {
    let area @ [x, y, w, height] = s.centered(1120);
    if lan::panel(s, d, v, area) {
        return;
    }
    let gap = (w / 45).clamp(14, 24);
    let h = ((height - 106 - gap) / 2).min((w - 3 * gap) / 4 + 72);
    let cell = |i: i32| parts([x, y + 75 + (h + gap) * (i / 4), w, h], 4, i % 4, gap);
    // La carte et la RAM ont chacune leur case : le serveur, devenu facultatif, passe derrière un lien.
    let apart = v.gpu && v.ram;
    let settings = apart || d.openrgb.has_kit();
    if d.openrgb.expanded && settings {
        s.text([x, y, w - 170, 36], "Serveur OpenRGB", 22, 650, INK);
        s.link(962, [x + w - 154, y, 154, 36], "Appareils", "\u{E72B}");
        openrgb_panel::card(s, d, v, cell(0));
        let [l, t, ..] = cell(1);
        return openrgb_panel::settings(s, d, v, [l, t, x + w - l, height - 75]);
    }
    let heading = [x, y, w - 458, 37];
    s.text(heading, "Contrôleurs et périphériques", 22, 650, INK);
    let usb = format!("USB  ·  {} sur 5", d.mode.usb.count_ones());
    s.toggle(10, [x + w - 327, y, 174, 35], usb, d.mode.usb != 0)
        .explain("Retirer les sorties USB ou rétablir la dernière sélection.");
    let link = if settings { 164 } else { 0 };
    s.meta([x,y+39,w-link,25],"Clique sur un appareil pour le placer. La sélection des sorties s’applique à la synchronisation.");
    if settings {
        s.link(962, [x + w - 154, y + 38, 154, 30], "OpenRGB", "\u{E968}")
            .explain("Serveur OpenRGB");
    }
    let lamp = v.paired.map(|b| format!("Govee {}", b.device.sku));
    for i in 0..7 + usize::from(apart) {
        let [l, t, cw, ch] = cell(i as i32);
        let keys = device_keys(d, v, i);
        let own = native(v, i);
        let (title, chosen, live) = match (i, own) {
            (5, _) => (
                lamp.as_deref().unwrap_or("Govee"),
                d.mode.rope.enabled(),
                v.mode.rope.enabled() && !v.reconnecting,
            ),
            (_, Some(87)) => (crate::evga::NAME, d.mode.gpu, v.gpu_active()),
            (_, Some(_)) => (vengeance::NAME, d.mode.ram, v.ram_active()),
            (6, _) => (d.openrgb.device_label(v), d.mode.sdk, !v.sdk.is_empty()),
            _ => {
                let title = crate::hardware::MODELS[i].1;
                (
                    title,
                    d.mode.usb & (1 << i) != 0,
                    v.active.iter().any(|n| n == title) || keys.iter().any(|k| v.sdk_active(k)),
                )
            }
        };
        let detail = if live {
            "En émission".into()
        } else {
            output_detail(d, v, i, title, &keys)
        };
        let art = match keys.as_slice() {
            ["gpu"] => 8,
            ["ram89", "ram91"] => 7,
            ["ram89"] | ["ram91"] => 9,
            _ => i,
        };
        let card = Kind::Device(detail, output_samples(v, &keys), art, keys.len());
        let editable =
            !keys.is_empty() && (i != 5 || v.paired.is_none() || v.original_areas.is_some());
        s.add(840 + i as u32, [l, t, cw, ch - 46], title, card)
            .explain(format!(
                "Placer {title} sur le canevas. Les couleurs montrent l’aperçu calculé."
            ))
            .when(editable, NO_ZONE);
        let by = t + ch - 38;
        let paint = [l + cw - 33, by, 33, 35];
        s.ico(850 + i as u32, paint, "Peindre les LED", "\u{E790}")
            .explain(format!("Peindre les LED de {title}."))
            .when(editable, NO_ZONE);
        let row = [l + 1, by, cw - 38, 35];
        if i == 5 {
            let compact = cw < 235;
            let side = if compact { 42 } else { 55 };
            let area = [
                [l, by, side, 35],
                [l + side + 1, by, cw - 2 * side - 40, 35],
                [l + cw - side - 38, by, side, 35],
            ];
            let zones = format!("{} zones", segments(v));
            let names = [
                "Arrêt",
                if compact || !v.rope_profile {
                    "Zones"
                } else {
                    &zones
                },
                "Unie",
            ];
            let help = [
                "Retirer la Govee de la prochaine synchronisation.",
                "Chaque segment suit sa zone de l’image.",
                if v.paired.is_some_and(|b| b.device.warm_white()) {
                    "Luminosité"
                } else if v.original_areas.is_some() {
                    "La lampe prend la couleur moyenne des zones."
                } else {
                    "Unie"
                },
            ];
            for (n, mode) in ROPE_MODES.into_iter().enumerate() {
                s.tab(473 + n as u32, area[n], names[n], d.mode.rope == mode)
                    .explain(help[n])
                    .when(
                        v.permits_lamp(mode),
                        if v.paired.is_none() {
                            "LAN · Choisir un appareil"
                        } else if v.paired.is_some_and(|b| b.device.warm_white()) {
                            "Moyenne"
                        } else {
                            "Profil Govee absent. Vérifie les réglages importés."
                        },
                    );
            }
        } else {
            let action = if chosen { "Sélectionné" } else { "Utiliser" };
            let id = own.unwrap_or(80 + i as u32);
            let control = s
                .toggle(id, row, action, chosen)
                .explain(format!("Inclure {title} à la prochaine synchronisation."));
            if id == 88 && !vengeance::ready() {
                control
                    .explain("Windows demande une autorisation à chaque ouverture de Prisme.")
                    .when(d.memory.is_none(), "Démarrage…");
            } else if id == 86
                && !chosen
                && let Err(reason) = d.openrgb.ready(d.mode.usb, v)
            {
                control.when(false, &reason);
            }
        }
    }
    if !apart {
        openrgb_panel::card(s, d, v, cell(7));
    }
}
