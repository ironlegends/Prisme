//! Fenêtre de diagnostic : sorties détectées, capture et compteurs.
use super::*;
use crate::vengeance::STICKS;
pub fn show(hwnd: HWND, current: &View) {
    let mut lines = vec![
        current.settings.clone(),
        format!(
            "{} zones de profil · {} points PC",
            current.zones, current.leds
        ),
        String::new(),
        "USB détecté avec profil compatible".to_string(),
    ];
    if current.scene.uses_screen() && current.screen[0] > 0 {
        lines.insert(
            1,
            format!(
                "Écran {} · {} · {} × {}",
                current.display + 1,
                current.capture,
                current.screen[0],
                current.screen[1]
            ),
        );
    }
    for (_, name) in crate::hardware::MODELS {
        let state = if current.active.iter().any(|v| v == name) {
            "actif"
        } else if current.usb.iter().any(|v| v == name) {
            "prêt"
        } else {
            "absent ou incompatible"
        };
        lines.push(format!("• {name}  —  {state}"));
    }
    if current.gpu {
        let state = state_label(current.gpu_active(), "actif", "prêt");
        lines.push(format!("\n• {}  —  {state}", crate::evga::NAME));
    }
    for stick in STICKS.iter().filter(|_| current.ram) {
        let state = if current.stick_active(stick) {
            "actif"
        } else if crate::vengeance::ready() {
            "prêt"
        } else {
            "Autorisation Windows requise"
        };
        lines.push(format!("• {}  —  {state}", stick.name));
    }
    if current.ram {
        let conflict = crate::runtime::memory_conflict(&current.owners);
        lines.extend(
            conflict.filter(|why| !current.ram_active() && current.alert.as_ref() != Some(why)),
        );
        if crate::vengeance::exposed() {
            lines.push(crate::vengeance::WARNING.into());
        }
    }
    lines.push(String::new());
    let lamp = current.paired.map_or_else(
        || "LAN · Choisir un appareil".into(),
        |b| {
            let status = if current.reconnecting {
                "Reconnexion…"
            } else if current.mode.rope.enabled() {
                "En émission"
            } else {
                "Inactif"
            };
            format!("{}  ·  {status}", b.device.sku)
        },
    );
    lines.push(format!("Govee · {lamp}"));
    lines.push(String::new());
    if let Some(why) = &current.lamp_issue {
        lines.push(why.clone());
    }
    if !(current.gpu && current.ram) {
        lines.push("Profils OpenRGB · serveur SDK 6 local requis".into());
    }
    for (key, name) in [
        ("ram89", "Corsair Vengeance Pro · 0x59"),
        ("ram91", "Corsair Vengeance Pro · 0x5B"),
        ("gpu", "EVGA RTX 3080 FTW3"),
    ]
    .into_iter()
    .filter(|(key, _)| {
        !if *key == "gpu" {
            current.gpu
        } else {
            current.ram
        }
    }) {
        let state = if current.sdk.iter().any(|v| v == key) {
            "actif"
        } else if current.sdk_profile.iter().any(|v| v == key) {
            "profil uniquement"
        } else {
            "profil absent"
        };
        lines.push(format!("• {name}  —  {state}"));
    }
    lines.push(String::new());
    lines.push(format!(
        "Images DXGI reçues depuis l’actualisation · {}",
        current.dxgi_frames
    ));
    let frames = state_label(current.lamp_frames == 1, "trame", "trames");
    let checks = state_label(
        current.lamp_checks == 1,
        "état périodique confirmé",
        "états périodiques confirmés",
    );
    lines.push(format!(
        "Govee · {} {frames} · {} {checks}",
        current.lamp_frames, current.lamp_checks
    ));
    lines.push(format!(
        "USB · mises à jour par contrôleur {:?}",
        current.controller_frames
    ));
    if current.gpu_frames > 0 {
        let count = [current.gpu_frames];
        lines.push(format!("{} · trames {count:?}", crate::evga::NAME));
    }
    if current.ram_frames != [0; 2] {
        let count = current.ram_frames;
        lines.push(format!("{} · trames {count:?}", crate::vengeance::NAME));
    }
    if current.sdk_stats.direct_frames > 0 {
        lines.push(format!(
            "OpenRGB Direct · {}",
            current.sdk_stats.direct_frames
        ));
    }
    if current.sdk_stats.frames != [0; 3] {
        let st = &current.sdk_stats;
        lines.push(format!(
            "OpenRGB · RTX / RAM A / RAM B · trames {:?}",
            st.frames
        ));
        lines.push(format!("Couleurs modifiées {:?}", st.changes));
        lines.push(format!("Images OpenRGB remplacées · {}", st.replaced));
    }
    if let Some(alert) = current.restoration.as_ref().or(current.alert.as_ref()) {
        lines.push(String::new());
        lines.push(alert.clone());
    }
    // SAFETY: la boîte modale copie le texte durant cet appel.
    unsafe {
        MessageBoxW(
            hwnd,
            wide(&crate::i18n::tr(&lines.join("\n"))).as_ptr(),
            wide(&crate::i18n::tr("Prisme · Appareils et réglages")).as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
