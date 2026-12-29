//! Portabilité des couches. Seuls les fichiers du dossier Prisme sont proposés.
use super::{Action, Book, valid_label};
mod lighting;
use crate::studio::{self, Library};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
const FILE: &str = "macros.json";
const SUFFIX: &str = ".prisme-macros.json";
const LIMIT: usize = 4_194_304;
const INVALID: &str = "Fichier de macros invalide";
const FAILED: &str = "Création du fichier local impossible.";

pub(crate) fn valid(books: &[Book]) -> bool {
    !books.is_empty()
        && books.len() <= 1024
        && books.iter().map(|b| b.rules.len()).sum::<usize>() <= 4096
        && books.iter().all(|book| {
            (book.name.is_empty() || valid_label(&book.name))
                && book.rules.iter().all(|r| r.valid())
        })
}

fn encode(books: &[Book]) -> Result<Vec<u8>, String> {
    if !valid(books) {
        return Err(INVALID.into());
    }
    let bytes = serde_json::to_vec_pretty(books).map_err(|_| INVALID)?;
    if bytes.len() > LIMIT {
        return Err("Le fichier de macros dépasse 4 Mio.".into());
    }
    Ok(bytes)
}

fn read(path: &Path) -> Result<Vec<Book>, String> {
    let data = crate::local_file::read(path, ".json", LIMIT as u64).map_err(|_| INVALID)?;
    let books: Vec<Book> = serde_json::from_slice(&data).map_err(|_| INVALID)?;
    if !valid(&books) {
        return Err(INVALID.into());
    }
    Ok(books)
}

pub fn load(folder: &Path) -> Result<Vec<Book>, String> {
    let path = folder.join(FILE);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![Book::default()]),
        _ => read(&path),
    }
}

pub fn save(folder: &Path, books: &[Book]) -> Result<(), String> {
    studio::safe_write(folder, FILE, &encode(books)?)
}

fn portable(name: &str) -> bool {
    name.ends_with(SUFFIX)
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

pub fn names(folder: &Path) -> Result<Vec<String>, String> {
    let mut names = vec![];
    for item in fs::read_dir(folder).map_err(|_| INVALID)? {
        let item = item.map_err(|_| INVALID)?;
        if let Some(name) = item.file_name().to_str()
            && portable(name)
            && item.file_type().is_ok_and(|t| t.is_file())
        {
            if names.len() >= 1024 {
                return Err(INVALID.into());
            }
            names.push(name.to_string());
        }
    }
    names.sort();
    names.reverse();
    Ok(names)
}

pub fn import(folder: &Path, name: &str, lib: &Library) -> Result<Vec<Book>, String> {
    if !portable(name) {
        return Err(INVALID.into());
    }
    let data =
        crate::local_file::read(&folder.join(name), ".json", LIMIT as u64).map_err(|_| INVALID)?;
    let mut books = if data.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{') {
        lighting::convert(&data)?
    } else {
        serde_json::from_slice(&data).map_err(|_| INVALID)?
    };
    if !valid(&books) {
        return Err(INVALID.into());
    }
    for rule in books.iter_mut().flat_map(|book| &mut book.rules) {
        if rule
            .steps()
            .any(|step| matches!(step.action, Action::Media(_)))
        {
            return Err(INVALID.into());
        }
        if !rule.profiles_available(lib) {
            return Err("Vérifie les profils de cette couche.".into());
        }
        rule.enabled = false;
    }
    Ok(books)
}

pub fn export(folder: &Path, book: &Book) -> Result<String, String> {
    if book
        .rules
        .iter()
        .any(|r| r.steps().any(|s| matches!(s.action, Action::Media(_))))
    {
        return Err("Média · Exporter · Contrôle indisponible.".into());
    }
    let data = encode(std::slice::from_ref(book))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| FAILED)?
        .as_millis();
    for n in 1..=100 {
        let name = format!("Prisme-{stamp}-{n}{SUFFIX}");
        let path = folder.join(&name);
        let _dirs = crate::local_file::check(&path, SUFFIX).map_err(|_| FAILED)?;
        let mut file = match File::create_new(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(FAILED.into()),
        };
        if file.write_all(&data).and_then(|_| file.sync_all()).is_err() {
            drop(file);
            let _ = fs::remove_file(path);
            return Err(FAILED.into());
        }
        return Ok(name);
    }
    Err(FAILED.into())
}

const UNSUPPORTED: &str = "Copie SignalRGB invalide ou incompatible.";

pub(super) fn signal_layer(name: &str, children: u32, values: u32) -> Result<Book, String> {
    if children != 0 || values != 1 || !valid_label(name) {
        return Err(UNSUPPORTED.into());
    }
    Ok(Book {
        name: name.to_owned(),
        rules: vec![],
    })
}

// Lecture sur clic uniquement. Ne pas interpréter les blocs, options ou permissions.
pub fn signal_layers() -> Result<Vec<Book>, String> {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, REG_SZ},
    };
    let layers = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(format!(r"{}\Macroblocks\Layers", crate::profile::ROOT))
        .map_err(|_| UNSUPPORTED)?;
    let root = layers.query_info().map_err(|_| UNSUPPORTED)?;
    if !(1..=1024).contains(&root.sub_keys) || root.values != 0 {
        return Err(UNSUPPORTED.into());
    }
    let mut result = vec![];
    for id in layers.enum_keys().take(1025) {
        let key = layers
            .open_subkey(id.map_err(|_| UNSUPPORTED)?)
            .map_err(|_| UNSUPPORTED)?;
        let info = key.query_info().map_err(|_| UNSUPPORTED)?;
        if info.sub_keys != 0 || info.values != 1 || info.max_value_len > 66 {
            return Err(UNSUPPORTED.into());
        }
        let raw = key.get_raw_value("Name").map_err(|_| UNSUPPORTED)?;
        if raw.vtype != REG_SZ || !raw.bytes.len().is_multiple_of(2) || raw.bytes.len() > 66 {
            return Err(UNSUPPORTED.into());
        }
        let chars: Vec<_> = raw
            .bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        let name = String::from_utf16(chars.strip_suffix(&[0]).unwrap_or(&chars))
            .map_err(|_| UNSUPPORTED)?;
        result.push(signal_layer(&name, info.sub_keys, info.values)?);
    }
    if result.len() != root.sub_keys as usize {
        return Err(UNSUPPORTED.into());
    }
    Ok(result)
}
