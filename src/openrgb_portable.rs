//! Serveur portable facultatif. Le lancement autorisé garde les droits du bureau.
//! Les instances déjà lancées restent externes à Prisme.
mod scope;
mod startup;
pub use scope::Scope;
pub use startup::Approval;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::{
    Security::{
        Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash},
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    },
    Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ},
    System::{
        JobObjects::*,
        Threading::{CREATE_NO_WINDOW, GetCurrentProcess, OpenProcessToken},
    },
};

const FILTER: &str = "6794cae804d92b0ceddf55a5b641b5d14a9dca807d1c0ea49bd088f254f29776";
const PACKAGE: &str = "3986cbd0bd0c5edeef4673fdc899f869ea8edb13a7b3ab687a0c7e24759e4a75";
pub(crate) const INVALID: &str =
    "Copie portable ou filtre différent d’OpenRGB 1.1 x64. Lancement refusé.";
const IN_USE: &str = "Port 6742 déjà utilisé. Vérifie le serveur existant.";
const PORT: u16 = 6742;
type Check<T> = Result<T, String>;

pub fn location() -> Option<PathBuf> {
    let root = std::env::current_exe()
        .ok()?
        .parent()?
        .join("OpenRGB-1.1-x64");
    (root.join("bin/OpenRGB.exe").is_file() && root.join("Prisme.json").is_file()).then_some(root)
}
fn io(e: std::io::Error) -> String {
    format!("OpenRGB portable indisponible ({e}).")
}
fn digest(data: &[u8]) -> Check<[u8; 32]> {
    let mut hash = [0u8; 32];
    // SAFETY: tampons valides durant l’appel et longueurs vérifiées.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            data.as_ptr(),
            data.len().try_into().map_err(|_| INVALID)?,
            hash.as_mut_ptr(),
            32,
        )
    };
    if status != 0 {
        return Err(INVALID.into());
    }
    Ok(hash)
}
pub(crate) fn verify(data: &[u8], expected: &str) -> Check<()> {
    let actual = digest(data)?.map(|x| format!("{x:02x}")).concat();
    if actual != expected {
        return Err(INVALID.into());
    }
    Ok(())
}
fn verify_preset(data: &[u8]) -> Check<()> {
    verify(data, FILTER)
}
fn regular(path: &Path) -> Check<fs::Metadata> {
    let meta = path.symlink_metadata().map_err(io)?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(INVALID.into());
    }
    Ok(meta)
}
fn index(root: &Path, parent: &str, out: &mut Vec<String>) -> Check<()> {
    let here = root.join(parent);
    if !regular(&here)?.is_dir() {
        return Err(INVALID.into());
    }
    for entry in fs::read_dir(here).map_err(io)? {
        let entry = entry.map_err(io)?;
        let name = entry.file_name().into_string().map_err(|_| INVALID)?;
        let path = format!("{parent}{name}");
        let meta = regular(&entry.path())?;
        if meta.is_dir() && matches!(path.as_str(), "styles" | "platforms" | "imageformats") {
            index(root, &format!("{path}/"), out)?;
        } else if meta.is_file() && out.len() < 22 && meta.len() <= 16 * 1024 * 1024 {
            out.push(path);
        } else {
            return Err(INVALID.into());
        }
    }
    Ok(())
}
fn verify_program(root: &Path) -> Check<Vec<File>> {
    let mut files = Vec::new();
    index(root, "", &mut files)?;
    if files.len() != 22 {
        return Err(INVALID.into());
    }
    files.sort();
    let mut guards = Vec::new();
    let mut manifest = Vec::new();
    // Chemin relatif UTF-8, zéro, SHA-256 binaire de chaque fichier, par ordre lexical.
    // Interdire modification et remplacement tant que le serveur utilise les modules.
    for name in files {
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(root.join(&name))
            .map_err(io)?;
        let mut bytes = Vec::new();
        (&mut file)
            .take(16 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(io)?;
        manifest.extend(name.as_bytes());
        manifest.push(0);
        manifest.extend(digest(&bytes)?);
        guards.push(file);
    }
    verify(&manifest, PACKAGE)?;
    Ok(guards)
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Check<Self> {
        let root = std::env::temp_dir().canonicalize().map_err(io)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| INVALID)?
            .as_nanos();
        let path = root.join(format!("Prisme-OpenRGB-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).map_err(io)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if self.0.canonicalize().as_ref().ok() == Some(&self.0) && regular(&self.0).is_ok() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn ordinary_user() -> Check<()> {
    let err = "Lance Prisme sans droits administrateur pour démarrer le serveur portable.";
    // SAFETY: jeton de notre processus, handle possédé et structure de taille fixe.
    unsafe {
        let mut raw = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) == 0 {
            return Err(err.into());
        }
        let token = OwnedHandle::from_raw_handle(raw);
        let mut value = TOKEN_ELEVATION::default();
        let mut len = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            (&raw mut value).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        ) == 0
            || value.TokenIsElevated != 0
        {
            return Err(err.into());
        }
    }
    Ok(())
}

fn job() -> Check<OwnedHandle> {
    // SAFETY: groupe sans nom et non héritable, fermé une seule fois par OwnedHandle.
    unsafe {
        let raw = CreateJobObjectW(null(), null());
        if raw.is_null() {
            return Err(io(std::io::Error::last_os_error()));
        }
        let handle = OwnedHandle::from_raw_handle(raw);
        let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&raw const limit).cast(),
            size_of_val(&limit) as u32,
        ) == 0
        {
            return Err(io(std::io::Error::last_os_error()));
        }
        Ok(handle)
    }
}

fn listener_owner(rows: &[MIB_TCPROW_OWNER_PID], port: u16) -> Check<Option<u32>> {
    let mut found = None;
    for row in rows
        .iter()
        .filter(|x| u16::from_be(x.dwLocalPort as u16) == port)
    {
        if row.dwLocalAddr.to_ne_bytes() != [127, 0, 0, 1]
            || found.replace(row.dwOwningPid).is_some()
        {
            return Err(IN_USE.into());
        }
    }
    Ok(found)
}

// Ne confier la sonde qu’au processus que nous venons de créer.
fn listener(port: u16) -> Check<Option<u32>> {
    const ERR: &str = "Impossible de vérifier le propriétaire du port OpenRGB.";
    let mut words = vec![0u32; 1024];
    for _ in 0..3 {
        let mut len = (words.len() * 4) as u32;
        // SAFETY: mémoire alignée sur u32, bornée par len. Un seul appel en lecture IPv4.
        let rc = unsafe {
            GetExtendedTcpTable(
                Some(words.as_mut_ptr().cast()),
                &mut len,
                false,
                2,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if rc == 122 && len <= 1024 * 1024 {
            words.resize(len.div_ceil(4) as usize, 0);
            continue;
        }
        let n = words[0] as usize;
        if rc != 0 || n > (words.len() - 1) / 6 {
            return Err(ERR.into());
        }
        // SAFETY: MIB_TCPTABLE_OWNER_PID contient un DWORD et n lignes de six DWORD.
        const {
            assert!(
                size_of::<MIB_TCPROW_OWNER_PID>() == 24 && align_of::<MIB_TCPROW_OWNER_PID>() == 4
            )
        };
        let rows = unsafe {
            std::slice::from_raw_parts(words[1..].as_ptr().cast::<MIB_TCPROW_OWNER_PID>(), n)
        };
        return listener_owner(rows, port);
    }
    Err(ERR.into())
}

// Dans la version vérifiée, le SDK ouvre le port avant la première détection.
// Son protocole notifie les clients déjà connectés sans rejouer la fin d’un scan.
// Ne lire que le marqueur de notre journal éphémère, jamais le profil utilisateur.
fn detected(config: &Path) -> bool {
    let Ok(files) = fs::read_dir(config.join("logs")) else {
        return false;
    };
    let marker = b"|                Detection completed                 |";
    files.flatten().take(4).any(|entry| {
        let path = entry.path();
        if !regular(&path).is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024) {
            return false;
        }
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(1024 * 1024).read_to_end(&mut bytes))
            .is_ok()
            && bytes
                .split(|c| *c == b'\n')
                .any(|line| line.trim_ascii_end().ends_with(marker))
    })
}

pub struct Portable {
    child: Child,
    scope: Scope,
    _job: OwnedHandle,
    _guards: Vec<File>,
    _scratch: Scratch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    pid: u32,
    scope: Scope,
}
impl Session {
    pub fn verify(self) -> Check<()> {
        (listener(PORT)? == Some(self.pid))
            .then_some(())
            .ok_or_else(|| IN_USE.into())
    }
    pub fn allows_native(self, usb: u8) -> bool {
        self.scope.allows_native(usb)
    }
}

fn verified(root: &Path, scope: Scope) -> Check<(Vec<File>, Vec<u8>)> {
    let binary = root.join("bin");
    let mut guards =
        crate::local_file::check(&binary.join("OpenRGB.exe"), ".exe").map_err(|_| INVALID)?;
    guards.extend(verify_program(&binary).map_err(|_| INVALID)?);
    Ok((guards, preset(root, scope)?))
}

fn preset(root: &Path, scope: Scope) -> Check<Vec<u8>> {
    let input =
        crate::local_file::read(&root.join("Prisme.json"), ".json", 74853).map_err(|_| INVALID)?;
    scope.preset(input)
}

fn check_desktop(epoch: u64) -> Check<()> {
    if crate::desktop::away().is_some() || crate::desktop::output_epoch() != epoch {
        return Err("Bureau indisponible, sorties annulées.".into());
    }
    Ok(())
}

impl Portable {
    pub fn session(&self) -> Session {
        Session {
            pid: self.child.id(),
            scope: self.scope,
        }
    }
    pub fn launch(
        root: &Path,
        scope: Scope,
        approval: Option<Approval>,
        epoch: u64,
    ) -> Check<Self> {
        ordinary_user()?;
        check_desktop(epoch)?;
        let (mut guards, preset) = verified(root, scope)?;
        if let Some(saved) = approval
            && Approval::bind(root, scope, &preset)? != saved
        {
            return Err(INVALID.into());
        }
        check_owners(scope)?;
        let binary = root.join("bin");
        let scratch = Scratch::new()?;
        let config = scratch.0.join("OpenRGB");
        fs::create_dir(&config).map_err(io)?;
        let settings = config.join("OpenRGB.json");
        fs::write(&settings, &preset).map_err(io)?;
        guards.push(
            OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(&settings)
                .map_err(io)?,
        );
        let group = job()?;
        let mut cmd = Command::new(binary.join("OpenRGB.exe"));
        cmd.current_dir(&binary)
            // ResourceManager initialise son dossier par défaut avant de lire --config.
            .env("APPDATA", &scratch.0)
            .args(["--noautoconnect", "--config"])
            .arg(&config)
            .args([
                "--server",
                "--server-host",
                "127.0.0.1",
                "--server-port",
                "6742",
                "--loglevel",
                "3",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .env_remove("QT_PLUGIN_PATH")
            .env_remove("QT_QPA_PLATFORM_PLUGIN_PATH")
            .env_remove("QT_QPA_PLATFORM")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Les tests d’interface n’interrogent aucun bus.
        let no_detection = cfg!(any(test, feature = "studio-lab"));
        if no_detection {
            cmd.arg("--nodetect");
        }
        check_owners(scope)?;
        if approval.is_some() && approval != Approval::load()? {
            return Err(INVALID.into());
        }
        check_desktop(epoch)?;
        let mut child = cmd.spawn().map_err(io)?;
        // SAFETY: les deux handles actifs nous appartiennent.
        if unsafe { AssignProcessToJobObject(group.as_raw_handle(), child.as_raw_handle()) } == 0 {
            let e = io(std::io::Error::last_os_error());
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let mut managed = Self {
            child,
            scope,
            _job: group,
            _guards: guards,
            _scratch: scratch,
        };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            check_desktop(epoch)?;
            if managed.stopped() {
                return Err("OpenRGB s’est arrêté au démarrage.".into());
            }
            if let Some(owner) = listener(PORT)? {
                if owner != managed.child.id() {
                    return Err(IN_USE.into());
                }
                if no_detection || detected(&config) {
                    if fs::read(&settings).map_err(io)? != preset {
                        return Err(INVALID.into());
                    }
                    return Ok(managed);
                }
            }
            std::thread::sleep(Duration::from_millis(80));
        }
        Err("La détection OpenRGB n’a pas abouti dans le délai prévu.".into())
    }

    pub fn stopped(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
}

fn check_owners(scope: Scope) -> Check<()> {
    if listener(PORT)?.is_some() {
        return Err(IN_USE.into());
    }
    let owners = crate::hardware::owners()?;
    if owners.iter().any(|name| name == "openrgb.exe") {
        return Err("OpenRGB est déjà ouvert. Active le serveur SDK puis vérifie-le.".into());
    }
    scope.claims().check(&owners)?;
    crate::runtime::allowed(
        crate::runtime::Mode {
            sdk: true,
            ..Default::default()
        },
        &owners,
    )
}

impl Drop for Portable {
    fn drop(&mut self) {
        // Le serveur CLI ne propose pas de commande SDK d’arrêt.
        // Utiliser uniquement le handle enfant, jamais un nom ni un PID réutilisable.
        if !self.stopped() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_waits_for_an_available_desktop() {
        let epoch = crate::desktop::output_epoch();
        crate::desktop::simulate(Some(crate::desktop::Away::Locked), || {
            assert!(check_desktop(epoch).is_err())
        });
        crate::desktop::simulate(None, || {
            assert!(check_desktop(epoch.wrapping_sub(1)).is_err())
        });
    }
    #[test]
    fn listening_before_detection_completes_does_not_unlock_the_inventory() {
        let dir = Scratch::new().unwrap();
        assert!(!detected(&dir.0));
        let logs = dir.0.join("logs");
        fs::create_dir(&logs).unwrap();
        let log = logs.join("OpenRGB.log");
        fs::write(&log,b"[14 ][Info   ][NetworkServer] Network connection thread started on port 6742\r\n[16 ][Info   ]|               Start device detection               |\r\n").unwrap();
        assert!(!detected(&dir.0));
        fs::write(
            &log,
            b"[745 ][Info   ]|                Detection completed                 |\r\n",
        )
        .unwrap();
        assert!(detected(&dir.0));
    }

    #[test]
    fn filtered_package_rejects_unknown_program_and_wide_scan() {
        assert!(verify_preset(br#"{"Detectors":{"detectors":{}}}"#).is_err());
        assert!(verify_preset(&[b' '; 74853]).is_err());
        let dir = Scratch::new().unwrap();
        std::fs::write(dir.0.join("OpenRGB.exe"), b"inconnu").unwrap();
        assert!(verify_program(&dir.0).is_err());
    }
    #[test]
    fn listener_must_belong_to_the_new_child_on_loopback_only() {
        use std::net::TcpListener;
        let srv = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = srv.local_addr().unwrap().port();
        assert_eq!(listener(port).unwrap(), Some(std::process::id()));
        drop(srv);
        assert!(listener(port).unwrap().is_none());
    }

    #[test]
    fn managed_razer_can_share_only_the_disjoint_native_outputs() {
        let mut list = crate::openrgb::tests::razer_inventory();
        let mut scope = Scope::default();
        list.session = Some(Session { pid: 99, scope });
        assert!(list.usb_conflict(1));
        scope.toggle(1);
        list.session = Some(Session { pid: 99, scope });
        assert!(list.usb_conflict(24));
        list.session = None;
        list.direct.remove(3);
        list.other_count -= 1;
        assert!(list.usb_conflict(24));
        list.session = Some(Session { pid: 99, scope });
        assert!(!list.usb_conflict(24));
        for mask in [1, 2, 4, 31] {
            assert!(list.usb_conflict(mask));
        }
        assert!(scope.claims().check(&["rzsynapse.exe".into()]).is_err());
        assert!(
            scope
                .claims()
                .check(&["signalrgbservice.exe".into()])
                .is_err()
        );
        scope.toggle(2);
        list.session = Some(Session { pid: 99, scope });
        assert!(list.usb_conflict(24));
    }

    #[test]
    fn reject_ambiguous_and_external_listeners_without_exposing_a_port() {
        // Use table entries for non-loopback cases. An actual wildcard bind
        // triggers Windows firewall prompts, even for short-lived test apps.
        let entry = |ip: [u8; 4], port: u16, pid: u32| MIB_TCPROW_OWNER_PID {
            dwLocalAddr: u32::from_ne_bytes(ip),
            dwLocalPort: u32::from(port.to_be()),
            dwOwningPid: pid,
            ..Default::default()
        };
        let local = entry([127, 0, 0, 1], PORT, 19);
        let other = entry([0; 4], PORT + 1, 42);
        assert_eq!(listener_owner(&[other], PORT).unwrap(), None);
        assert_eq!(listener_owner(&[other, local], PORT).unwrap(), Some(19));
        assert!(listener_owner(&[local, local], PORT).is_err());
        for ip in [[0; 4], [127, 0, 0, 2], [192, 0, 2, 1]] {
            let row = entry(ip, PORT, 42);
            assert!(listener_owner(&[row], PORT).is_err());
            assert!(listener_owner(&[local, row], PORT).is_err());
            assert!(listener_owner(&[row, local], PORT).is_err());
        }
    }
    #[test]
    fn disposable_settings_are_unique_and_end_with_the_session() {
        let a = Scratch::new().unwrap();
        let b = Scratch::new().unwrap();
        assert_ne!(a.0, b.0);
        let path = a.0.clone();
        std::fs::create_dir(path.join("logs")).unwrap();
        std::fs::write(path.join("logs/dummy"), b"test").unwrap();
        drop(a);
        assert!(!path.exists() && b.0.is_dir());
    }
}
