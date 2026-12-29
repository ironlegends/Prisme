use super::*;

#[test]
fn settings_line_uses_the_chosen_language() {
    let line = "Ambiance écran  ·  20 i/s  ·  lissage 50  ·  flou des LED 4 px  ·  intensité 100 %";
    assert_eq!(
        tr(line),
        "Screen ambience  ·  20 fps  ·  Smoothing 50  ·  LED blur 4 px  ·  Brightness 100%"
    );
    for &(code, _) in LANGUAGES {
        test_language(code);
        if code == "fr" {
            assert_eq!(tr(line), line);
        } else {
            let s = tr(line);
            for label in ["Lissage", "Flou des LED"] {
                assert!(s.contains(tr(label).as_ref()), "{code}: {s}");
            }
            assert!(s.contains(tr("Intensité 100 %").as_ref()), "{code}: {s}");
        }
        assert!(tr("Profil · lissage 50").contains("lissage 50"));
    }
}

#[test]
fn runtime_conflicts_translate_only_the_instruction() {
    let name = "Rain — zone indisponible ou désactivée.";
    assert!(tr(&format!("Profil · {name}")).ends_with(name));
    assert_eq!(
        tr("Ferme LightTools.exe avant d’activer ces sorties."),
        "Close LightTools.exe before enabling these outputs."
    );
    assert_eq!(
        tr("GPU-04 — zone absente, ambiguë ou incompatible."),
        "GPU-04 — zone missing, ambiguous, or incompatible."
    );
    assert_eq!(
        tr("ram91 — zone indisponible ou désactivée."),
        "ram91 — zone unavailable or disabled."
    );
}
#[test]
fn mobile_pilot_status_line_keeps_its_numbers() {
    assert_eq!(
        tr("Port local temporaire : 50123 · Autorisations actives : 0 / 1"),
        "Temporary local port: 50123 · Active authorizations: 0 / 1"
    );
}
#[test]
fn trusted_phone_panel_has_no_french_left_in_english() {
    test_language("en");
    for (source, expected) in [
        ("Inviter · aperçu RGB", "Invite · RGB preview"),
        ("Inviter · éclairage", "Invite · Lighting"),
        ("Lecture et éclairage", "Read + lighting"),
        (
            "Gestion locale · accès réseau désarmé",
            "Local management · network access disarmed",
        ),
        (
            "Téléphone approuvé · …B5CCCE · Lecture seule",
            "Trusted phone · …B5CCCE · Read only",
        ),
        (
            "Périmètre RGB local armé · sélectionne le téléphone et la zone.",
            "Local RGB scope armed · select the phone and the zone.",
        ),
        ("RGB ciblé · Accord local", "Targeted RGB · Local approval"),
    ] {
        assert_eq!(tr(source), expected);
    }
}
#[test]
fn language_changes_local_labels_and_preserves_unknown_names() {
    assert_eq!(tr("Paramètres"), "Settings");
    for (code, expected) in [
        ("en", "Settings"),
        ("ja", "設定"),
        ("ar", "الإعدادات"),
        ("zh-CN", "设置"),
        ("zh-TW", "設定"),
    ] {
        CURRENT.set(LANGUAGES.iter().position(|l| l.0 == code).unwrap());
        assert_eq!(tr("Paramètres"), expected);
        assert_eq!(tr("Café 2026 · 🦉"), "Café 2026 · 🦉");
    }
}

#[test]
fn english_leads_the_picker_without_changing_codes_or_losing_languages() {
    let mut order = language_order();
    assert_eq!(LANGUAGES[order[0]], ("en", "English"));
    assert_eq!(LANGUAGES[order[1]].0, "fr");
    order.sort_unstable();
    assert_eq!(order, std::array::from_fn(|i| i));
}

#[test]
fn preference_is_a_code_and_never_overwrites_unknown_files_on_startup() {
    let dir = std::env::temp_dir().join(format!("prisme-language-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join(FILE);
    assert_eq!(read(&dir), 1);
    for code in [
        None,
        Some("fr_CA"),
        Some("zhTW"),
        Some("ptpt"),
        Some("unknown"),
    ] {
        assert_eq!(LANGUAGES[startup(&dir, code)].0, "en");
    }
    assert!(!file.exists());
    let pt = LANGUAGES.iter().position(|l| l.0 == "pt-PT").unwrap();
    save(&dir, pt).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"pt-PT");
    assert_eq!(read(&dir), pt);
    assert_eq!(current(), pt);
    assert_eq!(startup(&dir, Some("en_US")), pt);
    assert!(save(&dir, usize::MAX).is_err());
    assert_eq!(read(&dir), pt);
    assert_eq!(current(), pt);
    assert!(save(&file, 0).is_err());
    assert_eq!(current(), pt);
    for invalid in [
        "PT",
        "fr-CA",
        "..\\en",
        "en\0fr",
        "en\nen",
        "en                            ",
    ] {
        std::fs::write(&file, invalid).unwrap();
        assert_eq!(read(&dir), 1);
        assert_eq!(startup(&dir, Some("fr_FR")), 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), invalid);
    }
    save(&dir, 0).unwrap();
    assert_eq!(startup(&dir, Some("en_US")), 0);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn every_translation_has_the_right_number_of_fields_and_placeholders() {
    use std::collections::HashSet;
    let mut codes = HashSet::new();
    for (code, name) in LANGUAGES {
        assert!(!name.is_empty() && codes.insert(code));
    }
    let mut seen = HashSet::new();
    for line in entries() {
        let cols: Vec<_> = line.split('|').collect();
        assert_eq!(cols.len(), LANGUAGES.len(), "{line}");
        let key = cols[0];
        assert!(seen.insert(key), "Duplicate key {key}");
        for (value, (code, _)) in cols.iter().zip(LANGUAGES) {
            assert!(
                !value.trim().is_empty() && !value.contains(['\0', '�']),
                "{code}: {key}"
            );
            for name in ["{n}", "{s}", "{a}", "{b}"] {
                assert_eq!(
                    key.matches(name).count(),
                    value.matches(name).count(),
                    "{code}: {key}: {name}"
                );
            }
        }
    }
    assert_eq!(seen.len(), TABLE.len());
}

#[test]
fn numbers_shortcuts_and_the_windows_tray_stay_usable() {
    CURRENT.set(1);
    assert_eq!(tr("Source · Écran 12"), "Source · Screen 12");
    assert_eq!(tr("Annuler  ·  Ctrl+Z"), "Undo  ·  Ctrl+Z");
    assert_eq!(tr("0976"), "0976");
    assert_eq!(tr("Page 10 sur 128"), "Page 10 of 128");
    assert_eq!(tr("Contrôles   42"), "Controls   42");
    assert_eq!(
        tr("8 zones · 4 groupes repris · 6 conservés · 11 absents · 2 alertes"),
        "8 zones · Applied  4 · Kept  6 · Missing  11 · To review  2"
    );
    assert_eq!(tr("6 courbes de ventilation"), "Fan curves  6");
    for (one, many) in [
        ("favori", "favoris"),
        ("appareil", "appareils"),
        ("effet et préférences", "effets et préférences"),
        ("canal de composants", "canaux de composants"),
        ("point lumineux", "points lumineux"),
        (
            "vue d’appareil et de disposition",
            "vues d’appareils et de disposition",
        ),
        ("courbe de ventilation", "courbes de ventilation"),
        ("réglage de ventilateur", "réglages de ventilateurs"),
    ] {
        assert_eq!(tr(&format!("1 {one}")), format!("{}  1", tr(many)));
    }
    assert_eq!(tr("0 règle"), "0 rules");
    assert_eq!(tr("60,0 i/s"), "60.0 fps");
    assert_eq!(tr("38,5 °C"), "38.5 °C");
    assert_eq!(tr("− 0,1 s"), "− 0.1 s");
    assert_eq!(tr("45,5 %"), "45.5 %");
    assert_eq!(tr("1,24,1 s"), "1,24,1 s");
    assert_eq!(tr("127.0.0.1  ·  port 6742"), "127.0.0.1  ·  port 6742");
    test_language("de");
    assert_eq!(tr("+5 points"), "+5 Punkte");
    test_language("en");
    assert_eq!(
        tr("1 zone · 1 groupe repris · 1 conservé · 1 absent · 1 alerte"),
        "1 zone · Applied  1 · Kept  1 · Missing  1 · To review  1"
    );
    assert_eq!(
        tr("OpenRGB · RTX / RAM A / RAM B · trames [1, 2, 3]"),
        "OpenRGB · RTX / RAM A / RAM B · Frames [1, 2, 3]"
    );
    assert_eq!(
        tr("Échange avec la carte graphique interrompu (0xC1, -1)."),
        "Graphics card exchange interrupted (0xC1, -1)."
    );
    assert_eq!(
        tr("EVGA RTX 3080 · trames [12]"),
        "EVGA RTX 3080 · Frames [12]"
    );
    assert_eq!(
        tr("• Éclairage · Paramètres  —  actif"),
        "• Éclairage · Paramètres  —  active"
    );
    assert_eq!(
        tr("Govee · 1 trame · 2 états périodiques confirmés"),
        "Govee · Frames  1 · Periodic status confirmations  2"
    );
    assert_eq!(
        tr("Appliquer l’effet Aurore boréale"),
        "Apply Northern lights"
    );
    assert_eq!(
        tr("Placer {s} · Paramètres sur le canevas. Les couleurs montrent l’aperçu calculé."),
        "Place {s} · Paramètres on canvas. Colors show the calculated preview."
    );
    assert_eq!(tr("AudioWave"), "AudioWave");
    for index in 0..LANGUAGES.len() {
        CURRENT.set(index);
        let tip = tr("Prisme · Clic pour ouvrir, clic droit pour les commandes");
        assert!(tip.encode_utf16().count() < 128);
    }
}

#[test]
fn confirmation_messages_keep_profile_names_verbatim() {
    for &(code, _) in &LANGUAGES[1..] {
        test_language(code);
        for msg in [
            "Remplacer « {a} · Éclairage » par « {b} · Paramètres » avec la disposition actuelle ?",
            "Retirer « {a} · Éclairage » dans les profils de Prisme ?",
            "Supprimer le plan « {a} · Éclairage » ?",
            "Charger « {a} · Éclairage » (Aurore boréale) ?",
        ] {
            let prompt = tr(msg);
            assert!(
                prompt.contains("{a} · Éclairage") && prompt != msg,
                "{code}: {prompt}"
            );
            if msg.contains("{b}") {
                assert!(prompt.contains("{b} · Paramètres"));
            }
        }
        for msg in [
            "Les brouillons locaux de courbe et de simulation seront perdus.",
            "Non laisse la lampe tranquille et synchronise uniquement le PC.",
        ] {
            assert_ne!(tr(msg), msg, "{code}: {msg}");
        }
    }
}

#[test]
fn consent_preserves_the_question_and_all_caveats() {
    let audio = "Analyser la sortie audio Windows pour l’éclairage ?\n\nL’analyse reste en mémoire et exclut l’entrée micro. Elle reste active quand la fenêtre est réduite. Pause ou un autre effet l’arrête.";
    for index in 1..LANGUAGES.len() {
        CURRENT.set(index);
        for source in [
            audio,
            "Supprimer la copie SignalRGB de Prisme et relire le profil actif ?\n\nLes réglages d’origine resteront intacts.",
            "Relire les réglages de SignalRGB et remplacer la copie locale de Prisme ?\n\nLa scène et la disposition importées seront utilisées en aperçu. Les sorties resteront arrêtées.",
        ] {
            let prompt = tr(source);
            let (q, w) = prompt.split_once("\n\n").unwrap();
            assert!(!q.is_empty() && !w.is_empty());
            assert!(!source.contains(q) && !source.contains(w));
        }
    }
    test_language("en");
    assert!(tr(audio).contains("excludes microphone"));
}

#[test]
fn quoted_names_stay_and_known_details_are_translated() {
    test_language("en");
    assert_eq!(
        tr("Profil « Nuit · {s} (2) » enregistré."),
        "Profile “Nuit · {s} (2)” saved."
    );
    assert_eq!(
        tr("Restauration Govee à vérifier (Commande Govee annulée. · os error 5)."),
        "Check that Govee was restored (Govee command canceled. · os error 5)."
    );
    assert_eq!(
        tr("Appareils ignorés (A, B). · Échange OpenRGB interrompu (timeout)."),
        "Skipped devices (A, B). · OpenRGB exchange interrupted (timeout)."
    );
    assert_eq!(tr("Zorglub (détail)."), "Zorglub (détail).");
}
