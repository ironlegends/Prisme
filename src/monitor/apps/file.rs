//! Le fichier d’un programme : son nom, son éditeur, son icône et sa signature.
use std::{
    ptr::null_mut,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    Storage::FileSystem::*,
    UI::{Shell::SHDefExtractIconW, WindowsAndMessaging::*},
};

mod signature;
pub(crate) use signature::Signature;

pub(crate) const ICON: usize = 48;

#[derive(Debug, Default)]
pub(crate) struct File {
    pub(crate) path: Option<String>,
    pub(crate) image: String,
    /// Le nom que le fichier se donne, sinon celui du fichier.
    pub(crate) name: Arc<str>,
    /// Déclaré par le fichier, vide s’il ne dit rien. Seule la signature le prouve.
    pub(crate) publisher: String,
    pub(super) folder: String,
    pub(crate) windows: bool,
    /// Exécute ce qu’on lui donne : jamais « une partie de Windows ».
    pub(super) host: bool,
    /// Ses fenêtres sont celles de Windows : bureau, menu Démarrer, cadre des applications.
    pub(super) shell: bool,
    /// Dossier du jeu, que Steam range dans le sien.
    pub(super) game: Option<String>,
    icon: OnceLock<Option<Arc<[u8]>>>,
    signature: OnceLock<Signature>,
    asked: AtomicBool,
}

const HOSTS: [&str; 7] = [
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "wscript.exe",
    "cscript.exe",
    "mshta.exe",
    "rundll32.exe",
];
const SHELL: [&str; 4] = [
    "explorer.exe",
    "shellhost.exe",
    "applicationframehost.exe",
    "lockapp.exe",
];

impl File {
    pub(super) fn new(path: Option<String>, image: &str, root: &str) -> Self {
        let (name, publisher) = path.as_deref().and_then(version).unwrap_or_default();
        Self::described(path, image, root, name, publisher)
    }
    pub(super) fn described(
        path: Option<String>,
        image: &str,
        root: &str,
        name: String,
        publisher: String,
    ) -> Self {
        let low = path.as_deref().unwrap_or_default().to_lowercase();
        let folder = low.rsplit_once('\\').map_or("", |(f, _)| f).to_string();
        let file = image.to_lowercase();
        const GAMES: &str = "\\steamapps\\common\\";
        let game = low.find(GAMES).and_then(|i| {
            let start = i + GAMES.len();
            Some(low[..start + low[start..].find('\\')?].to_string())
        });
        let root = format!("{}\\", root.to_lowercase());
        let ours = low.is_empty()
            || low.starts_with(&root)
            || low.contains(":\\programdata\\microsoft\\windows defender\\");
        Self {
            windows: ours
                && (publisher.is_empty() || publisher.starts_with("Microsoft"))
                && !HOSTS.contains(&&*file),
            host: HOSTS.contains(&&*file),
            shell: SHELL.contains(&&*file) || low.starts_with(&format!("{root}systemapps\\")),
            name: if name.is_empty() {
                image.into()
            } else {
                name.into()
            },
            image: image.to_string(),
            path,
            publisher,
            folder,
            game,
            ..Self::default()
        }
    }
    /// L’un est rangé dans le dossier de l’autre.
    pub(super) fn same_house(&self, other: &Self) -> bool {
        let within = |a: &str, b: &str| {
            !b.is_empty()
                && a.strip_prefix(b)
                    .is_some_and(|r| r.is_empty() || r.starts_with('\\'))
        };
        within(&self.folder, &other.folder) || within(&other.folder, &self.folder)
    }
    /// Voisins de dossier, du même éditeur ou de noms parents : « comptoir » et « comptoir-service ».
    pub(super) fn beside(&self, other: &Self) -> bool {
        let stem = |f: &Self| f.image.to_lowercase().trim_end_matches(".exe").to_string();
        !self.publisher.is_empty() && self.publisher == other.publisher
            || stem(self).starts_with(&stem(other))
    }

    /// `ICON` × `ICON` points : bleu, vert, rouge, opacité, déjà multipliés.
    pub(crate) fn icon(&self) -> Option<Arc<[u8]>> {
        self.icon.get()?.clone()
    }
    /// Les icônes se lisent peu à peu : absente et pas encore lue sont deux réponses.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn drawn(&self) -> bool {
        self.icon.get().is_some()
    }
    /// La vérification lit tout le fichier : elle part à part, et seulement quand on la demande.
    pub(crate) fn signature(self: &Arc<Self>) -> Option<&Signature> {
        if self.signature.get().is_none() && !self.asked.swap(true, Ordering::Relaxed) {
            let file = self.clone();
            std::thread::spawn(move || {
                let found = file.path.as_deref();
                let _ = file
                    .signature
                    .set(found.map_or(Signature::Unknown, signature::check));
            });
        }
        self.signature.get()
    }
}

/// Quelques icônes par relevé, pour que l’ouverture de la page ne pèse pas d’un coup.
pub(super) fn draw_icons<'a>(files: impl Iterator<Item = &'a Arc<File>>) {
    for f in files.filter(|f| f.icon.get().is_none()).take(8) {
        let _ = f
            .icon
            .set(f.path.as_deref().and_then(picture).map(Arc::from));
    }
}

pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

enum VersionField {
    Translation,
    Text,
}

fn version_field(block: &[u16], at: usize, n: usize, field: VersionField) -> Option<&[u16]> {
    let offset = at.checked_sub(block.as_ptr().addr())?;
    if !offset.is_multiple_of(2) {
        return None;
    }
    let tail = block.get(offset / 2..)?;
    match field {
        // Win32 compte les octets des couples (langue, page), mais les mots du texte.
        VersionField::Translation if n.is_multiple_of(4) => tail.get(..n / 2),
        VersionField::Translation => None,
        VersionField::Text => tail.get(..n)?.split(|c| *c == 0).next(),
    }
}

#[test]
fn version_fields_use_their_own_units_and_stay_in_the_block() {
    let block = [0x409, 1200, 65, 66, 0];
    let base = block.as_ptr().addr();
    let read = |at, n, field| version_field(&block, at, n, field);
    use VersionField::{Text, Translation};
    assert_eq!(read(base, 4, Translation), Some(&block[..2]));
    assert_eq!(read(base + 4, 3, Text), Some(&block[2..4]));
    assert_eq!(read(base, 2, Translation), None);
    assert_eq!(read(base - 2, 1, Text), None);
    assert_eq!(read(base + 1, 1, Text), None);
    assert_eq!(read(base + 4, 4, Text), None);
}

/// Nom et éditeur, tels que le fichier les déclare.
fn version(path: &str) -> Option<(String, String)> {
    use VersionField::{Text, Translation};
    let path = wide(path);
    // SAFETY: tampon initialisé, aligné sur un DWORD ; seuls ses mots entiers sont lus.
    unsafe {
        let mut unused = 0;
        let size = GetFileVersionInfoSizeExW(FILE_VER_GET_LOCALISED, path.as_ptr(), &mut unused);
        let mut block = vec![0u32; (size as usize).div_ceil(4)];
        let out = block.as_mut_ptr().cast();
        if size == 0
            || GetFileVersionInfoExW(FILE_VER_GET_LOCALISED, path.as_ptr(), 0, size, out) == 0
        {
            return None;
        }
        let query = |key: &str, field| {
            let (mut at, mut n) = (null_mut(), 0);
            if VerQueryValueW(out, wide(key).as_ptr(), &mut at, &mut n) == 0 {
                return None;
            }
            let words = std::slice::from_raw_parts(block.as_ptr().cast::<u16>(), size as usize / 2);
            version_field(words, at.addr(), n as usize, field)
        };
        let &[lang, page, ..] = query("\\VarFileInfo\\Translation", Translation)? else {
            return None;
        };
        let text = |key: &str| {
            query(
                &format!("\\StringFileInfo\\{lang:04x}{page:04x}\\{key}"),
                Text,
            )
            .map_or_else(String::new, line)
        };
        Some((text("FileDescription"), text("CompanyName")))
    }
}
/// Un texte écrit par un autre programme reste court et sur une ligne.
pub(super) fn line(s: &[u16]) -> String {
    let s: String = String::from_utf16_lossy(s)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(80)
        .collect();
    s.trim().to_string()
}

fn picture(path: &str) -> Option<Vec<u8>> {
    let side = ICON as i32;
    // SAFETY: chaque objet GDI créé ici est libéré ici ; les tampons ont la taille demandée.
    unsafe {
        let mut found = null_mut();
        let path = wide(path);
        if SHDefExtractIconW(path.as_ptr(), 0, 0, &mut found, null_mut(), ICON as u32) != 0
            || found.is_null()
        {
            return None;
        }
        let mut info = std::mem::zeroed();
        let known = GetIconInfo(found, &mut info) != 0;
        DestroyIcon(found);
        if !known {
            return None;
        }
        let mut head: BITMAPINFO = std::mem::zeroed();
        head.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        head.bmiHeader.biWidth = side;
        head.bmiHeader.biHeight = -side;
        head.bmiHeader.biPlanes = 1;
        head.bmiHeader.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        let mut read = |map: HBITMAP| {
            let mut px = vec![0u8; ICON * ICON * 4];
            let out = px.as_mut_ptr().cast();
            (!map.is_null()
                && GetDIBits(dc, map, 0, ICON as u32, out, &mut head, DIB_RGB_COLORS) == side)
                .then_some(px)
        };
        let (color, mask) = (read(info.hbmColor), read(info.hbmMask));
        DeleteDC(dc);
        for map in [info.hbmColor, info.hbmMask] {
            if !map.is_null() {
                DeleteObject(map);
            }
        }
        let mut px = color?;
        let dots = px.as_chunks_mut::<4>().0;
        // Une vieille icône n’a pas d’opacité : son masque dit ce qui est transparent.
        if dots.iter().all(|p| p[3] == 0) {
            for (p, m) in dots.iter_mut().zip(mask?.as_chunks::<4>().0) {
                p[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        for p in dots {
            let a = u32::from(p[3]);
            for c in &mut p[..3] {
                *c = (u32::from(*c) * a / 255) as u8;
            }
        }
        Some(px)
    }
}
