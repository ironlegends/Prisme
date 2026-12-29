//! Copie privée des profils de ventilation. Les fichiers choisis ne sont jamais exécutés.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Read,
    os::windows::fs::OpenOptionsExt,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
    Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
};

const VAULT: &str = "fan-control-v1.dpapi";
const TRIALS: &str = "ventilation-simulations-v1.dpapi";
const TRIALS_MAX: usize = 2 * 1024 * 1024;
pub(super) const PROFILE_MAX: usize = 2 * 1024 * 1024;
const TOTAL_MAX: usize = 16 * 1024 * 1024;
const LIMIT: &str = "Trop de profils ou fichiers trop volumineux.";
const PRIVATE: &str = "Copie privée illisible. Vérifie le compte Windows et la copie dans Prisme.";

// Conserver le texte UTF-8 original (BOM, nombres et propriétés inconnues compris).
// Un fichier choisi manuellement reste distinct de son éventuel homonyme installé.
#[derive(Default, Serialize, Deserialize, PartialEq)]
pub(crate) struct Archive {
    cache: String,
    installed: BTreeMap<String, String>,
    files: BTreeMap<String, String>,
}

pub(super) fn json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| INVALID.into())
}

pub(super) fn bytes(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    checked(path, false).map_err(|_| INVALID)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| INVALID)?;
    let meta = file.metadata().map_err(|_| INVALID)?;
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(INVALID.into());
    }
    if meta.len() > limit as u64 {
        return Err(LIMIT.into());
    }
    let mut data = Vec::with_capacity(meta.len() as usize);
    file.take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| INVALID)?;
    if data.len() > limit {
        return Err(LIMIT.into());
    }
    Ok(data)
}

pub(super) fn read_text(path: &Path) -> Result<String, String> {
    String::from_utf8(bytes(path, PROFILE_MAX)?).map_err(|_| INVALID.into())
}

pub(crate) fn dpapi(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len().try_into().map_err(|_| LIMIT)?,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: entrée valide pendant l'appel synchrone. Portée du compte courant,
    // sans dialogue. La zone allouée par DPAPI est copiée puis libérée une fois.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(PRIVATE.into());
        }
        let buf = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let copied = buf.to_vec();
        if !encrypt {
            buf.fill(0);
        }
        LocalFree(output.pbData.cast());
        Ok(copied)
    }
}

fn profile_file(name: &str) -> bool {
    name.len() <= 512
        && name.to_ascii_lowercase().ends_with(".json")
        && !name.contains(['/', '\\', ':'])
        && !name.contains(char::is_control)
}

pub(crate) fn read_trials(dir: &Path) -> Result<Option<Vec<u8>>, String> {
    let path = dir.join(TRIALS);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(PRIVATE.into()),
        _ => {}
    }
    folders(dir)?;
    let raw = dpapi(&bytes(&path, TRIALS_MAX + 4096)?, false)?;
    if raw.len() > TRIALS_MAX {
        return Err(PRIVATE.into());
    }
    Ok(Some(raw))
}

pub(crate) fn write_trials(dir: &Path, raw: &[u8]) -> Result<(), String> {
    if raw.len() > TRIALS_MAX {
        return Err(PRIVATE.into());
    }
    folders(dir)?;
    let sealed = dpapi(raw, true)?;
    if sealed.len() > TRIALS_MAX + 4096 {
        return Err(PRIVATE.into());
    }
    crate::studio::safe_write(dir, TRIALS, &sealed)
}

impl Archive {
    fn read(dir: &Path) -> Result<Self, String> {
        folders(dir)?;
        let path = dir.join(VAULT);
        if !path.try_exists().map_err(|_| PRIVATE)? {
            return Ok(Self::default());
        }
        let data = bytes(&path, TOTAL_MAX * 3).map_err(|_| PRIVATE)?;
        let raw = dpapi(&data, false)?;
        serde_json::from_slice(&raw).map_err(|_| PRIVATE.into())
    }

    fn save(&self, dir: &Path) -> Result<(), String> {
        let raw = serde_json::to_vec(self).map_err(|_| PRIVATE)?;
        if raw.len() > TOTAL_MAX * 2 {
            return Err(LIMIT.into());
        }
        let protected = dpapi(&raw, true)?;
        folders(dir)?;
        crate::studio::safe_write(dir, VAULT, &protected)
    }

    fn installed(dir: &Path) -> Result<(Self, usize), String> {
        folders(dir).map_err(|_| "Aucun profil installé.")?;
        let mut result = Self {
            cache: read_text(&dir.join("CACHE"))?,
            ..Default::default()
        };
        let active = active(&json(&result.cache)?)?.to_owned();
        if !profile_file(&active) {
            return Err(INVALID.into());
        }
        // Réserver la priorité à l’actif, quel que soit l’ordre du répertoire.
        // Son échec impose toujours le repli vers la dernière copie valide.
        let text = read_text(&dir.join(&active))?;
        profile_parts(&json(&text)?)?;
        let mut size = result.cache.len() + text.len();
        let mut found = false;
        let mut skipped = 0;
        for entry in fs::read_dir(dir).map_err(|_| INVALID)? {
            let entry = entry.map_err(|_| INVALID)?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if name == active {
                found = true;
                continue;
            }
            if !profile_file(&name) {
                continue;
            }
            if result.installed.len() + skipped >= 127 {
                skipped += 1;
                continue;
            }
            let Ok(raw) = read_text(&entry.path()) else {
                skipped += 1;
                continue;
            };
            if size + raw.len() > TOTAL_MAX {
                skipped += 1;
                continue;
            }
            size += raw.len();
            // Le texte d’un secondaire incompatible reste intact. Seule sa
            // sélection sera bloquée après examen du contenu.
            result.installed.insert(name, raw);
        }
        if !found {
            return Err("Profil introuvable.".into());
        }
        if read_text(&dir.join("CACHE"))? != result.cache || read_text(&dir.join(&active))? != text
        {
            return Err(STALE.into());
        }
        result.installed.insert(active, text);
        Ok((result, skipped))
    }

    fn add_file(&mut self, path: &Path) -> Result<usize, String> {
        let _dirs = crate::local_file::check(path, ".json")
            .map_err(|_| "Choisis un fichier JSON sur un lecteur local.")?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| profile_file(n))
            .ok_or(INVALID)?;
        let raw = read_text(path)?;
        profile_parts(&json(&raw)?)?;
        self.files.insert(name.to_owned(), raw);
        if self.files.len() > 128 || self.files.values().map(String::len).sum::<usize>() > TOTAL_MAX
        {
            return Err(LIMIT.into());
        }
        Ok(self.installed.len() + self.files.keys().position(|n| n == name).ok_or(INVALID)?)
    }
}

pub struct Installed {
    pub(super) name: String,
    text: String,
}

impl Installed {
    pub(super) fn matches(&self, name: &str, settings: &Value) -> bool {
        self.name == name && json(&self.text).as_ref() == Ok(settings)
    }
}

impl Cooling {
    fn installed(&self, name: &str) -> Result<Installed, String> {
        if !self.live || !valid_name(name) {
            return Err(STALE.into());
        }
        Ok(Installed {
            name: name.to_owned(),
            text: self.archive.installed.get(name).ok_or(STALE)?.clone(),
        })
    }
    pub(super) fn active_profile(&self) -> bool {
        !self.demo
            && self.live
            && self.selected < self.archive.installed.len()
            && self.profiles.get(self.selected) == Some(&self.current)
    }
    pub fn origin(&self) -> Result<Installed, String> {
        if !self.active_profile() {
            return Err(STALE.into());
        }
        self.installed(&self.current)
    }
    pub fn check_profile(&self, index: usize) -> Result<(), String> {
        if self.unavailable.contains(&index) {
            return Err("Profil incompatible. Chargement désactivé.".into());
        }
        Ok(())
    }
    pub fn select(&mut self, index: usize) -> Result<(), String> {
        self.check_profile(index)?;
        let a = &self.archive;
        let raw = a
            .installed
            .values()
            .chain(a.files.values())
            .nth(index)
            .ok_or(INVALID)?;
        let mut next = parse(&json(raw)?)?;
        if !self.live
            || index >= a.installed.len()
            || self.profiles.get(index) != Some(&self.current)
        {
            next.exportable.clear();
        }
        self.selected = index;
        self.settings = next.settings;
        self.exportable = next.exportable;
        self.curves = next.curves;
        self.channels = next.channels;
        Ok(())
    }
}

fn import_profiles(
    dir: &Path,
    store: Option<&Path>,
    file: Option<&Path>,
) -> Result<Cooling, String> {
    let mut before = store.map(Archive::read).transpose()?.unwrap_or_default();
    let (mut archive, live, mut notice) = match Archive::installed(dir) {
        Ok((mut a, skipped)) => {
            a.files = before.files.clone();
            let issue = if skipped == 0 {
                String::new()
            } else {
                format!("Fichiers secondaires non lus. Aperçu seul   {skipped}")
            };
            (a, skipped == 0, issue)
        }
        Err(e) if file.is_none() && before.installed.is_empty() && before.files.is_empty() => {
            return Err(e);
        }
        Err(e) => (
            Archive {
                cache: before.cache.clone(),
                installed: before.installed.clone(),
                files: before.files.clone(),
            },
            false,
            format!("Copie locale en lecture seule. · {e}"),
        ),
    };
    let (current, preferences) = if archive.cache.is_empty() {
        (String::new(), Value::Null)
    } else {
        let cache = json(&archive.cache)?;
        (active(&cache)?.to_owned(), cache)
    };
    let selected = if let Some(path) = file {
        archive.add_file(path)?
    } else {
        archive
            .installed
            .keys()
            .position(|n| n == &current)
            .unwrap_or(0)
    };
    let mut unavailable = std::collections::BTreeSet::new();
    let profiles = archive
        .installed
        .iter()
        .enumerate()
        .map(|(i, (name, raw))| {
            if name != &current && !json(raw).is_ok_and(|v| profile_parts(&v).is_ok()) {
                unavailable.insert(i);
            }
            name.clone()
        })
        .chain(archive.files.keys().map(|n| format!("Fichier · {n}")))
        .collect();
    if !unavailable.is_empty() {
        if !notice.is_empty() {
            notice.push_str(" · ");
        }
        notice.push_str(&format!(
            "Profils incompatibles conservés, chargement désactivé   {}",
            unavailable.len()
        ));
    }
    let mut result = Cooling {
        profiles,
        unavailable,
        preferences,
        current,
        live,
        notice,
        archive,
        ..Default::default()
    };
    result.select(selected)?;
    if result.archive != before
        && let Some(dst) = store
    {
        if live {
            result.archive.save(dst)?;
        } else if result.archive.files != before.files {
            // Un aperçu incomplet ne remplace jamais le dernier inventaire.
            // Un fichier choisi explicitement peut néanmoins être conservé.
            before.files.clone_from(&result.archive.files);
            before.save(dst)?;
        }
    }
    Ok(result)
}

fn counts(data: &Cooling, saved: bool) -> Value {
    // Liens enregistrés dans ce profil, pas des mesures ni une autorisation de pilotage.
    let fc = &data.settings[ROOT];
    let (mut pairs, mut links) = (0usize, 0usize);
    for (i, channel) in data.channels.iter().enumerate() {
        let c = &fc["Controls"][i];
        if saved_tach(fc, i).is_none()
            || calibration::Calibration::read(&c["Calibration"], None).is_none()
        {
            continue;
        }
        pairs += 1;
        links += usize::from(channel.enabled && !channel.manual && data.curve_for(i).is_some());
    }
    serde_json::json!({
        "imported": saved && data.live,
        "live": data.live,
        "profiles": data.archive.installed.len(),
        "incompatible": data.unavailable.len(),
        "controls": data.channels.len(),
        "visible": data.channels.iter().filter(|ch| !ch.hidden).count(),
        "sensors": fc["FanSensors"].as_array().map_or(0,Vec::len),
        "paired_calibrations": pairs,
        "enabled_curve_links": links,
        "curves": data.curves.len(),
        "exportable": data.exportable.len()
    })
}

/// Aucune identité de sonde, valeur de réglage ou donnée personnelle en sortie.
pub fn report(save: bool) -> Result<Value, String> {
    let data = read_profiles(None, save)?;
    Ok(counts(
        &data,
        save && !cfg!(any(test, feature = "studio-lab")),
    ))
}

pub fn import(file: Option<&Path>) -> Result<Cooling, String> {
    read_profiles(file, true)
}

fn read_profiles(file: Option<&Path>, save: bool) -> Result<Cooling, String> {
    // En laboratoire, jamais de sauvegarde. Les tests graphiques peuvent préparer
    // des profils synthétiques dans leur LOCALAPPDATA temporaire.
    #[cfg(feature = "studio-lab")]
    {
        let dir = crate::studio::folder(false)?.join("FanProfiles");
        if std::env::var_os("PRISME_WIN32_TEST").is_some() && dir.is_dir() {
            return import_profiles(&dir, None, file);
        }
    }
    let store = if !save || cfg!(any(test, feature = "studio-lab")) {
        None
    } else {
        Some(export_folder()?)
    };
    import_profiles(Path::new(CONFIG), store.as_deref(), file)
}

#[cfg(test)]
mod tests {
    use super::super::tests::config;
    use super::*;
    use serde_json::json;

    fn install_day(src: &Temp) {
        fs::write(
            src.0.join("CACHE"),
            json!({"CustomConfigFolder":CONFIG,"CurrentConfigFileName":"Jour.json"}).to_string(),
        )
        .unwrap();
        fs::write(src.0.join("Jour.json"), config().to_string()).unwrap();
    }

    fn import_at(dir: &Path, store: &Path, file: Option<&Path>) -> Result<Cooling, String> {
        import_profiles(dir, Some(store), file)
    }

    #[test]
    fn unreadable_secondary_does_not_hide_the_active_profile_or_erase_the_previous_copy() {
        let src = Temp::new();
        let dst = Temp::new();
        install_day(&src);
        fs::write(src.0.join("Nuit.json"), config().to_string()).unwrap();
        import_at(&src.0, &dst.0, None).unwrap();
        let saved = fs::read(dst.0.join(VAULT)).unwrap();
        let mut changed = config();
        changed["MainWindow"] = json!({"FutureOption":true});
        fs::write(src.0.join("Jour.json"), changed.to_string()).unwrap();
        fs::write(src.0.join("Nuit.json"), [0xff, 0xff]).unwrap();
        let data = import_at(&src.0, &dst.0, None).unwrap();
        assert_eq!(data.settings, changed);
        assert!(data.notice.contains("non lus"));
        assert!(!data.live && !data.can_export("Case Fans"));
        assert_eq!(fs::read(dst.0.join(VAULT)).unwrap(), saved);
        let other = Temp::new();
        let file = other.0.join("Externe.json");
        fs::write(&file, changed.to_string()).unwrap();
        import_at(&src.0, &dst.0, Some(&file)).unwrap();
        let copy = Archive::read(&dst.0).unwrap();
        assert_eq!(copy.installed["Jour.json"], config().to_string());
        assert_eq!(copy.installed["Nuit.json"], config().to_string());
        assert_eq!(copy.files["Externe.json"], changed.to_string());
    }

    #[test]
    fn incompatible_secondary_profiles_are_retained_and_cannot_replace_the_active_view() {
        let src = Temp::new();
        let dst = Temp::new();
        let mut old = config();
        old["__VERSION__"] = json!("288");
        let unsupported = format!("\u{feff}{}\r\n", old);
        install_day(&src);
        fs::write(src.0.join("Ancien.json"), &unsupported).unwrap();
        fs::write(src.0.join("Brisé.json"), "{{").unwrap();
        fs::write(src.0.join("Nuit.json"), config().to_string()).unwrap();
        let mut data = import_at(&src.0, &dst.0, None).unwrap();
        assert!(data.live && data.can_export("Case Fans"));
        assert_eq!(data.current, "Jour.json");
        assert_eq!(data.selected, 2);
        assert!(data.notice.contains("2") && data.notice.contains("incompatible"));
        for index in [0, 1] {
            assert!(data.select(index).is_err());
            assert_eq!(data.selected, 2);
            assert!(
                data.check_profile(index)
                    .unwrap_err()
                    .contains("incompatible")
            );
        }
        data.select(3).unwrap();
        assert!(data.origin().is_err() && data.exportable.is_empty());
        let saved = Archive::read(&dst.0).unwrap();
        assert_eq!(saved.installed["Ancien.json"], unsupported);
        assert_eq!(saved.installed["Brisé.json"], "{{");
        assert_eq!(
            fs::read_to_string(src.0.join("Ancien.json")).unwrap(),
            unsupported
        );
        fs::write(src.0.join("Jour.json"), "{}").unwrap();
        let previous = import_at(&src.0, &dst.0, None).unwrap();
        assert!(!previous.live);
        assert_eq!(previous.settings, config());
        assert!(previous.origin().is_err());
        assert!(Archive::read(&dst.0).unwrap() == saved);
    }

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            // L'heure ne suffit pas : deux tests lancés ensemble peuvent lire la même.
            static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
            let id = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let n = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir =
                std::env::temp_dir().join(format!("prisme-fans-{}-{n}-{id}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    #[ignore = "verify installed profiles locally without writing"]
    fn installed_profiles_round_trip() {
        let tmp = Temp::new();
        let dir = Path::new(CONFIG);
        let (before, skipped) = Archive::installed(dir).unwrap();
        assert_eq!(skipped, 0);
        let data = import_at(dir, &tmp.0, None).unwrap();
        let decoded = Archive::read(&tmp.0).unwrap();
        assert!(before == decoded && before == Archive::installed(dir).unwrap().0);
        assert!(data.live && data.profiles.get(data.selected) == Some(&data.current));
        eprintln!(
            "V289 import verified. Profiles {}, controls {} ({} visible), sensors {}, curves {} ({} exportable).",
            data.profiles.len(),
            data.channels.len(),
            data.channels.iter().filter(|ch| !ch.hidden).count(),
            data.settings[ROOT]["FanSensors"].as_array().unwrap().len(),
            data.curves.len(),
            data.exportable.len()
        );
    }

    #[test]
    fn counts_only_unambiguous_calibrations_and_curve_links() {
        let mut profile = config();
        let controls = &mut profile[ROOT]["Controls"];
        controls[0]["Calibration"] = json!([[0, 0, false], [100, 1850, false]]);
        controls[0]["PairedFanSensor"]["Mode"] = json!(1);
        controls.as_array_mut().unwrap().reverse();
        let check = |v: &Value| {
            let report = counts(&parse(v).unwrap(), false);
            ["paired_calibrations", "enabled_curve_links"].map(|k| report[k].as_u64().unwrap())
        };
        assert_eq!(check(&profile), [1, 1]);
        profile[ROOT]["Controls"][2]["PairedFanSensor"]["Mode"] = json!(0);
        assert_eq!(check(&profile), [0, 0]);
        profile[ROOT]["Controls"][2]["PairedFanSensor"]["Mode"] = json!(2);
        profile[ROOT]["FanCurves"][1]["Name"] = json!("Case Fans");
        assert_eq!(check(&profile), [1, 0]);
        profile[ROOT]["Controls"][0]["Identifier"] = json!("/lpc/chip/control/0");
        assert_eq!(check(&profile), [0, 0]);
    }

    #[test]
    fn public_report_is_anonymous_and_does_not_claim_a_preview_was_saved() {
        let src = Temp::new();
        let dst = Temp::new();
        fs::write(
            src.0.join("CACHE"),
            json!({
                "CurrentConfigFileName":"Privé.json", "CustomConfigFolder":CONFIG,
                "Private":"Donnée privée"
            })
            .to_string(),
        )
        .unwrap();
        fs::write(src.0.join("Privé.json"), config().to_string()).unwrap();
        let data = import_profiles(&src.0, None, None).unwrap();
        let report = counts(&data, false);
        assert_eq!(report["profiles"], 1);
        assert_eq!(report["imported"], false);
        assert!(
            report
                .as_object()
                .unwrap()
                .values()
                .all(|v| v.is_boolean() || v.is_u64())
        );
        let live = import_at(&src.0, &dst.0, None).unwrap();
        assert_eq!(counts(&live, true)["imported"], true);
        fs::remove_file(src.0.join("CACHE")).unwrap();
        let cached = import_at(&src.0, &dst.0, None).unwrap();
        assert_eq!(counts(&cached, true)["imported"], false);
        assert_eq!(counts(&cached, true)["live"], false);
    }

    #[test]
    fn reimport_preserves_exact_profile_and_cache_without_exposing_or_rewriting_sources() {
        let src = Temp::new();
        let dst = Temp::new();
        let cache = json!({"CustomConfigFolder":CONFIG,"CurrentConfigFileName":"Jour.json",
            "Main":{"CultureSymbol":"fr","Future":42}})
        .to_string();
        let initial = format!(
            "\u{feff}{}\r\n",
            serde_json::to_string_pretty(&config()).unwrap()
        );
        let mut alternate = config();
        alternate["MainWindow"] = json!({"Theme":"Nuit", "FutureOption":true});
        fs::write(src.0.join("CACHE"), &cache).unwrap();
        fs::write(src.0.join("Jour.json"), &initial).unwrap();
        fs::write(src.0.join("Nuit.json"), alternate.to_string()).unwrap();
        let mut data = import_at(&src.0, &dst.0, None).unwrap();
        assert!(data.live);
        assert_eq!(data.current, "Jour.json");
        assert_eq!(data.profiles, ["Jour.json", "Nuit.json"]);
        assert!(data.can_export("Case Fans"));
        data.select(1).unwrap();
        assert_eq!(data.settings, alternate);
        assert!(!data.can_export("Case Fans"));
        assert!(data.origin().is_err());
        assert!(
            data.installed("Jour.json")
                .unwrap()
                .matches("Jour.json", &config())
        );
        let to = data.installed("Nuit.json").unwrap();
        assert!(to.matches("Nuit.json", &alternate));
        assert!(!to.matches("Jour.json", &alternate));
        assert!(!to.matches("Nuit.json", &config()));
        assert_eq!(data.current, "Jour.json");
        let stored = Archive::read(&dst.0).unwrap();
        assert_eq!(stored.installed["Jour.json"], initial);
        assert_eq!(stored.cache, cache);
        assert_eq!(
            fs::read_to_string(src.0.join("Jour.json")).unwrap(),
            initial
        );
        assert_eq!(fs::read_to_string(src.0.join("CACHE")).unwrap(), cache);
        let protected = fs::read(dst.0.join(VAULT)).unwrap();
        assert!(!protected.windows(9).any(|w| w == b"Jour.json"));
        assert_eq!(fs::read_dir(dst.0.clone()).unwrap().count(), 1);
        fs::write(src.0.join("Jour.json"), alternate.to_string()).unwrap();
        let updated = import_at(&src.0, &dst.0, None).unwrap();
        assert_eq!(updated.settings, alternate);
        fs::write(src.0.join("CACHE"), "{}").unwrap();
        let offline = import_at(&src.0, &dst.0, None).unwrap();
        assert!(!offline.live);
        assert!(!offline.can_export("Case Fans"));
        assert_eq!(offline.settings, alternate);
    }

    #[test]
    fn chosen_file_cannot_override_an_installed_target_or_enable_export() {
        let src = Temp::new();
        let dst = Temp::new();
        let other = Temp::new();
        let path = other.0.join("Jour.json");
        install_day(&src);
        import_at(&src.0, &dst.0, None).unwrap();
        let mut file = config();
        file["Sensors"]["Other"] = json!(987);
        fs::write(&path, file.to_string()).unwrap();
        let opened = import_at(&src.0, &dst.0, Some(&path)).unwrap();
        assert_eq!(opened.settings, file);
        assert_eq!(opened.profiles.len(), 2);
        assert!(!opened.can_export("Case Fans"));
        assert!(opened.origin().is_err());
        fs::write(&path, "{}").unwrap();
        assert!(import_at(&src.0, &dst.0, Some(&path)).is_err());
        let mut refreshed = import_at(&src.0, &dst.0, None).unwrap();
        assert_eq!(refreshed.settings, config());
        refreshed.select(1).unwrap();
        assert_eq!(refreshed.settings, file);
        fs::write(dst.0.join(VAULT), b"bad").unwrap();
        assert!(import_at(&src.0, &dst.0, None).is_err());
        assert_eq!(fs::read(dst.0.join(VAULT)).unwrap(), b"bad");
    }
}
