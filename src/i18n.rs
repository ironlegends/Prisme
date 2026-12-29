//! Traduction de la présentation uniquement. Les profils et le moteur restent indépendants.
use crate::studio;
use std::{
    borrow::Cow, cell::Cell, collections::HashMap, fs, io::Read, os::windows::fs::MetadataExt,
    path::Path, sync::LazyLock,
};

pub const LANGUAGES: &[(&str, &str)] = &[
    ("fr", "Français"),
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt-BR", "Português (Brasil)"),
    ("pt-PT", "Português (Portugal)"),
    ("nl", "Nederlands"),
    ("da", "Dansk"),
    ("sv", "Svenska"),
    ("pl", "Polski"),
    ("sr", "Српски"),
    ("ru", "Русский"),
    ("tr", "Türkçe"),
    ("ar", "العربية"),
    ("id", "Bahasa Indonesia"),
    ("ms", "Bahasa Melayu"),
    ("vi", "Tiếng Việt"),
    ("th", "ไทย"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("zh-CN", "简体中文"),
    ("zh-TW", "繁體中文"),
];

const FILE: &str = "langue.txt";
const N: usize = LANGUAGES.len();
// Keep the dictionary column order stable for existing translations and saved language codes.
const ENGLISH: usize = 1;
pub fn language_order() -> [usize; N] {
    let mut order = std::array::from_fn(|i| i);
    order.swap(0, ENGLISH);
    order
}
thread_local! {
    // Le fil UI choisit sa langue. Les autres fils (moteur, API) ne changent jamais de format.
    static CURRENT:Cell<usize> = const { Cell::new(ENGLISH) };
    // Vrai seulement après un choix explicite, enregistré sur ce PC.
    static CHOSEN:Cell<bool> = const { Cell::new(false) };
}

/// Répondre au téléphone dans sa langue tant que ce PC n’en a pas choisi une.
/// Indique aussi au travail si la langue vient du PC.
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(crate) fn with_language<T>(index: Option<usize>, work: impl FnOnce(bool) -> T) -> T {
    let (before, chosen) = (CURRENT.get(), CHOSEN.get());
    if let Some(index) = index.filter(|&i| i < N && !chosen) {
        CURRENT.set(index);
    }
    let result = work(chosen);
    CURRENT.set(before);
    result
}

pub fn current() -> usize {
    CURRENT.get()
}

pub fn decimal() -> &'static str {
    match LANGUAGES[current()].0 {
        "en" | "ms" | "th" | "ja" | "ko" | "zh-CN" | "zh-TW" | "ar" => ".",
        _ => ",",
    }
}

fn read(dir: &Path) -> usize {
    let path = dir.join(FILE);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return ENGLISH;
    };
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > 16 {
        return ENGLISH;
    }
    let mut code = String::new();
    if fs::File::open(path)
        .and_then(|f| f.take(17).read_to_string(&mut code))
        .is_err()
        || code.len() > 16
    {
        return ENGLISH;
    }
    LANGUAGES
        .iter()
        .position(|(c, _)| *c == code.trim())
        .unwrap_or(ENGLISH)
}
/// Les noms de langue de SignalRGB incluent des codes Qt historiques.
pub(crate) fn locale(code: &str) -> Option<usize> {
    let code = match code.len() {
        2 | 4 | 5 => code.to_ascii_lowercase(),
        _ => return None,
    };
    let valid = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic());
    // Noms historiques des deux variantes régionales, sans séparateur.
    let (lang, region) = match code.as_str() {
        "zhtw" => ("zh", "tw"),
        "ptpt" => ("pt", "pt"),
        other => other.split_once(['-', '_']).unwrap_or((other, "")),
    };
    if !valid(lang) || (!region.is_empty() && !valid(region)) {
        return None;
    }
    let key = match (lang, region) {
        ("jp", _) => "ja",
        ("dk", _) => "da",
        ("rs", _) => "sr",
        ("pt", "pt") => "pt-PT",
        ("pt", _) => "pt-BR",
        ("zh", "tw" | "hk" | "mo") => "zh-TW",
        ("zh", _) => "zh-CN",
        (short, _) => short,
    };
    LANGUAGES.iter().position(|&(n, _)| n == key)
}
fn startup(dir: &Path, _imported: Option<&str>) -> usize {
    // The source language describes a snapshot. Only an explicit Prisme choice changes the UI.
    read(dir)
}
pub fn init(imported: Option<&str>) {
    let dir = studio::folder(false);
    CHOSEN.set(dir.as_ref().is_ok_and(|dir| dir.join(FILE).is_file()));
    CURRENT.set(dir.map_or(ENGLISH, |dir| startup(&dir, imported)));
}
#[test]
fn regional_aliases_are_resolved_only_for_the_import() {
    for (src, dst) in [
        ("fr_CA", "fr"),
        ("en_GB", "en"),
        ("pt_PT", "pt-PT"),
        ("pt_BR", "pt-BR"),
        ("zh_HK", "zh-TW"),
        ("zh_CN", "zh-CN"),
        ("jp", "ja"),
        ("dk_DK", "da"),
        ("rs", "sr"),
    ] {
        assert_eq!(LANGUAGES[locale(src).unwrap()].0, dst);
    }
    for bad in ["..", "no_SU", "fr?", "zh/zz", "🟥X", "en-us_bad", ""] {
        assert!(locale(bad).is_none());
    }
}
fn save(dir: &Path, index: usize) -> Result<(), String> {
    let (code, _) = LANGUAGES.get(index).ok_or("Commande indisponible.")?;
    studio::safe_write(dir, FILE, code.as_bytes())?;
    CURRENT.set(index);
    CHOSEN.set(true);
    Ok(())
}
pub fn select(index: usize) -> Result<(), String> {
    save(&studio::folder(true)?, index)
}

fn entries() -> impl Iterator<Item = &'static str> {
    [
        include_str!("../locales/navigation.txt"),
        include_str!("../locales/effects.txt"),
        include_str!("../locales/editor.txt"),
        include_str!("../locales/patterns.txt"),
        include_str!("../locales/scapes.txt"),
        include_str!("../locales/runtime.txt"),
        include_str!("../locales/devices.txt"),
        include_str!("../locales/cooling.txt"),
        include_str!("../locales/consent.txt"),
        include_str!("../locales/profiles.txt"),
        include_str!("../locales/monitor.txt"),
        include_str!("../locales/apps.txt"),
        include_str!("../locales/macros.txt"),
        include_str!("../locales/settings.txt"),
        include_str!("../locales/display.txt"),
        include_str!("../locales/audio.txt"),
        include_str!("../locales/sampling.txt"),
        include_str!("../locales/import.txt"),
        include_str!("../locales/network.txt"),
        include_str!("../locales/studio.txt"),
        include_str!("../locales/trust.txt"),
    ]
    .into_iter()
    .flat_map(str::lines)
    .filter(|l| !l.is_empty() && !l.starts_with("//"))
}

// Les textes sont embarqués. Aucune lecture de fichiers de traduction au démarrage.
static TABLE: LazyLock<HashMap<&'static str, [&'static str; N]>> = LazyLock::new(|| {
    entries()
        .filter_map(|line| {
            let mut cols = line.split('|');
            let values: [&str; N] = std::array::from_fn(|_| cols.next().unwrap_or_default());
            (cols.next().is_none() && !values.contains(&"")).then_some((values[0], values))
        })
        .collect()
});

/// Stable labels for command-line tools, independent of the selected UI language.
pub fn english(value: &'static str) -> &'static str {
    TABLE.get(value).map_or(value, |row| row[ENGLISH])
}

// Certaines catégories du bilan sont suivies d’un nombre ou précédées d’un décompte.
// Une légende et un chiffre évitent de calquer les pluriels du français sur d’autres langues.
fn category(key: &str) -> Option<&str> {
    Some(match key {
        "favori" | "favoris" => "Favoris",
        "appareil" | "appareils" => "Appareils",
        "groupe repris" | "groupes repris" => "Appliqués",
        "conservé" | "conservés" => "Conservés",
        "absent" | "absents" => "Absents",
        "alerte" | "alertes" => "À vérifier",
        "lecture seule" => "Lecture seule",
        "éclairage" => "Éclairage",
        "mode zéro tour" => "Mode zéro tour",
        "à vérifier" => "À vérifier",
        "trame" | "trames" => "trames",
        "état périodique confirmé" | "états périodiques confirmés" => {
            "états périodiques confirmés"
        }
        "effet et préférences" | "effets et préférences" => "effets et préférences",
        "canal de composants" | "canaux de composants" => "canaux de composants",
        "point lumineux" | "points lumineux" => "points lumineux",
        "vue d’appareil et de disposition" | "vues d’appareils et de disposition" => {
            "vues d’appareils et de disposition"
        }
        "courbe de ventilation" | "courbes de ventilation" => "courbes de ventilation",
        "réglage de ventilateur" | "réglages de ventilateurs" => "réglages de ventilateurs",
        _ => return None,
    })
}

// Un nom entre guillemets reste tel quel. Un détail entre parenthèses est traduit s’il est connu.
fn framed(value: &str, index: usize) -> Option<String> {
    [(" « ", " »"), (" (", ")")]
        .into_iter()
        .find_map(|(open, close)| {
            let (head, rest) = value.split_once(open)?;
            // La fermeture qui équilibre l’ouverture : deux messages joints gardent chacun leur cadre.
            let (at, _) = rest.match_indices(close).find(|(at, _)| {
                let count = |mark: &str| rest[..*at].matches(mark.trim()).count();
                count(open) == count(close)
            })?;
            let (name, tail) = (&rest[..at], &rest[at + close.len()..]);
            let row = TABLE.get(format!("{head}{open}{{s}}{close}{tail}").as_str())?;
            let name = if open == " (" { tr(name) } else { name.into() };
            Some(row[index].replace("{s}", &name))
        })
}

fn part(value: &str, index: usize) -> Cow<'_, str> {
    let key = match value {
        "Aucune courbe disponible." => "Aucune courbe disponible",
        "Opération en cours." => "Opération en cours",
        "Personnalisée" => "Personnelle",
        _ => category(value).unwrap_or(value),
    };
    if let Some(row) = TABLE.get(key) {
        return Cow::Borrowed(row[index]);
    }
    if value.ends_with(']')
        && let Some((label, counts)) = value.split_once(" [")
        && let Some(row) = TABLE.get(label)
    {
        return Cow::Owned(format!("{} [{counts}", row[index]));
    }
    if let Some(text) = framed(value, index) {
        return Cow::Owned(text);
    }
    let Some(i) = value.find(|c: char| c.is_ascii_digit()) else {
        return Cow::Borrowed(value);
    };
    let (head, tail) = value.split_at(i);
    let n = tail.trim_end_matches(|c: char| !c.is_ascii_digit());
    let end = &tail[n.len()..];
    if matches!(head, "" | "+" | "−" | "+ " | "− ")
        && n.len() < 12
        && n.bytes().all(|c| c.is_ascii_digit() || c == b',')
    {
        if n.matches(',').count() > 1 {
            return Cow::Borrowed(value);
        }
        match end {
            " i/s" => {
                return Cow::Owned(format!("{head}{} {}", n.replace(',', decimal()), tr("i/s")));
            }
            " points" if !head.is_empty() => {
                return Cow::Owned(format!("{head}{}", part(tail, index)));
            }
            " °C" | " %" | " s" | " %/s" | " min" | " h" if decimal() == "." && n.contains(',') => {
                return Cow::Owned(value.replace(',', "."));
            }
            _ => {}
        }
    }
    numbered(head, n, end, index).map_or(Cow::Borrowed(value), Cow::Owned)
}

// Modèles complets à un ou deux nombres, avec ordre des champs propre à chaque langue.
fn numbered(head: &str, n: &str, mut end: &str, index: usize) -> Option<String> {
    let lookup = |key: &str| TABLE.get(key).map(|row| row[index]);
    if n.bytes().all(|c| c.is_ascii_digit()) {
        if end.is_empty()
            && let Some(title) = head.strip_suffix("   ").and_then(lookup)
        {
            return Some(format!("{title}   {n}"));
        }
        if n.len() <= 3 {
            match (head, end) {
                ("lissage ", "") => return Some(format!("{} {n}", part("Lissage", index))),
                ("flou des LED ", " px") => {
                    return Some(format!("{} {n} px", part("Flou des LED", index)));
                }
                ("intensité ", " %") => {
                    return Some(part(&format!("Intensité {n} %"), index).into_owned());
                }
                _ => {}
            }
        }
        if head.is_empty() && n == "0" {
            end = match end {
                " règle" => " règles",
                " scène" => " scènes",
                " zone" => " zones",
                " cible" => " cibles",
                _ => end,
            };
        }
        if head.is_empty()
            && let Some(name) = end.strip_prefix(' ').and_then(category).and_then(lookup)
        {
            return Some(format!("{name}  {n}"));
        }
    }
    let number = |c: char| c.is_ascii_digit() || matches!(c, ',' | '.');
    if let Some(first) = n.find(|c| !number(c)) {
        let last = n.trim_end_matches(number).len();
        let separator = &n[first..last];
        if separator.contains(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let template = lookup(&format!("{head}{{a}}{separator}{{b}}{end}"))?;
        return Some(pair(template, &n[..first], &n[last..]));
    }
    if n.len() >= 12 || (head.is_empty() && end.is_empty()) {
        return None;
    }
    let template = lookup(&format!("{head}{{n}}{end}"))?;
    Some(template.replace("{n}", &n.replace(',', decimal())))
}

// Un nom libre peut lui-même contenir un repère. Ne jamais retraiter les valeurs insérées.
fn pair(template: &str, a: &str, b: &str) -> String {
    let Some((before, after)) = template.split_once("{a}") else {
        return template.into();
    };
    format!(
        "{}{}{}",
        before.replace("{b}", b),
        a,
        after.replace("{b}", b)
    )
}

/// Traduit uniquement les libellés du programme, jamais les champs de saisie ni les clés stockées.
pub fn tr(value: &str) -> Cow<'_, str> {
    let index = current();
    if index == 0 || value.is_empty() {
        return Cow::Borrowed(value);
    }
    if value.contains('\n') {
        return Cow::Owned(value.split('\n').map(tr).collect::<Vec<_>>().join("\n"));
    }
    if let Some(row) = TABLE.get(value) {
        return Cow::Borrowed(row[index]);
    }
    // Les noms peuvent contenir des mots du catalogue, des accolades ou des points médians.
    // On ne traduit que la consigne qui les entoure.
    if value.starts_with("• ")
        && let Some((name, status)) = value.rsplit_once("  —  ")
    {
        return Cow::Owned(format!("{name}  —  {}", part(status, index)));
    }
    if value.starts_with("Charger le profil ")
        && let Some((command, name)) = value.split_once(" · ")
    {
        return Cow::Owned(format!("{} · {name}", part(command, index)));
    }
    for (prefix, separator, suffix) in [
        (
            "Remplacer « ",
            " » par « ",
            " » avec la disposition actuelle ?",
        ),
        ("Charger « ", " » (", ") ?"),
    ] {
        if let Some((left, right)) = value
            .strip_prefix(prefix)
            .and_then(|s| s.strip_suffix(suffix))
            .and_then(|s| s.rsplit_once(separator))
            && let Some(row) = TABLE.get(format!("{prefix}{{a}}{separator}{{b}}{suffix}").as_str())
        {
            let template = row[index];
            return Cow::Owned(match prefix {
                "Charger « " => pair(template, left, &part(right, index)),
                _ => pair(template, left, right),
            });
        }
    }
    for (prefix, suffix) in [
        ("Ferme ", " avant d’activer ces sorties."),
        ("Profil · ", ""),
        ("Nom actuel  ·  ", ""),
        (
            "Placer ",
            " sur le canevas. Les couleurs montrent l’aperçu calculé.",
        ),
        ("Afficher ", " sur le canevas"),
        ("Masquer ", " sur le canevas"),
        ("Peindre les LED de ", "."),
        ("Inclure ", " à la prochaine synchronisation."),
        ("", " — zone absente, ambiguë ou incompatible."),
        ("", " — zone indisponible ou désactivée."),
    ] {
        if let Some(name) = value
            .strip_prefix(prefix)
            .and_then(|v| v.strip_suffix(suffix))
            && let Some(row) = TABLE.get(format!("{prefix}{{s}}{suffix}").as_str())
        {
            return Cow::Owned(row[index].replace("{s}", name));
        }
    }
    if let Some(effect) = value.strip_prefix("Appliquer l’effet ")
        && let Some(row) = TABLE.get("Appliquer l’effet {s}")
    {
        return Cow::Owned(row[index].replace("{s}", &part(effect, index)));
    }
    if !value.contains('·') {
        return part(value, index);
    }
    // Avant de couper aux points médians : le nom ou le détail peut en contenir.
    if let Some(text) = framed(value, index) {
        return Cow::Owned(text);
    }
    let mut output = String::with_capacity(value.len());
    for (i, piece) in value.split('·').enumerate() {
        if i > 0 {
            output.push('·')
        }
        let core = piece.trim();
        if core.is_empty() {
            output.push_str(piece);
            continue;
        }
        let start = piece.len() - piece.trim_start().len();
        output.push_str(&piece[..start]);
        output.push_str(&part(core, index));
        output.push_str(&piece[start + core.len()..]);
    }
    Cow::Owned(output)
}

pub fn text(value: impl Into<String>) -> String {
    let value = value.into();
    match tr(&value) {
        Cow::Owned(s) => s,
        Cow::Borrowed(s) if s != value => s.to_string(),
        _ => value,
    }
}

#[cfg(test)]
pub(crate) fn test_language(code: &str) {
    CURRENT.set(LANGUAGES.iter().position(|&(c, _)| c == code).unwrap());
}

#[cfg(test)]
mod tests;
