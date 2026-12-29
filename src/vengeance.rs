//! Deux barrettes Corsair Vengeance RGB Pro DDR4, sans OpenRGB. Windows réserve leur bus aux administrateurs :
//! un second Prisme sans fenêtre, autorisé une fois par ouverture, y envoie les couleurs et se ferme avec le premier.
mod bus;
use crate::{engine::Color, evga, local_api, runtime};
use bus::Bus;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    process::ExitCode,
    ptr::null_mut,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{LibraryLoader::*, Pipes::*, SystemInformation::*, Threading::*},
    UI::Shell::*,
};

pub const NAME: &str = "Corsair Vengeance Pro";
pub struct Stick {
    address: u8,
    pub key: &'static str,
    pub name: &'static str,
}
pub static STICKS: [Stick; 2] = [
    Stick {
        address: 0x59,
        key: "ram89",
        name: "Corsair Vengeance Pro A",
    },
    Stick {
        address: 0x5b,
        key: "ram91",
        name: "Corsair Vengeance Pro B",
    },
];
const ALL: u8 = (1 << STICKS.len()) - 1;
const LEDS: usize = 10;
type Colors = [u8; 3 * LEDS];

/// Barrettes désignées par `recognise`, un bit chacune, avec leur numéro.
pub fn sticks(found: u8) -> impl Iterator<Item = (usize, &'static Stick)> {
    STICKS
        .iter()
        .enumerate()
        .filter(move |(i, _)| found & 1 << i != 0)
}

const MODULE: &str = "SmbusI801.bin";
/// Version 0.2.11, signée par l’auteur de PawnIO. Les versions d’avant peuvent bloquer le bus.
const HASH: &str = "a0f7d066e7efda28c0e754c1f52dbd8dc280d388ba8575b514a80cb67490530c";
const PCI: &str = r"PCI\VEN_8086&DEV_7AA3&SUBSYS_7AA31849&";
const WORKER: &str = "--memory-lighting";

pub fn failed(detail: impl std::fmt::Display) -> String {
    format!("Échange avec la RAM interrompu ({detail}).")
}

/// Module de PawnIO, posé à côté de Prisme.exe.
fn module() -> Result<Vec<u8>, String> {
    let mut module = vec![];
    std::env::current_exe()
        .and_then(|exe| File::open(exe.with_file_name(MODULE)))
        .and_then(|file| file.take(1 << 20).read_to_end(&mut module))
        .ok()
        .and_then(|_| crate::openrgb_portable::verify(&module, HASH).ok())
        .ok_or_else(|| failed(MODULE))?;
    Ok(module)
}

/// Vrai pour cette carte mère, avec ces barrettes. N’ouvre ni PawnIO ni le bus.
pub fn present() -> bool {
    let found = !cfg!(any(test, feature = "studio-lab"))
        && String::from_utf16_lossy(&evga::installed())
            .to_ascii_uppercase()
            .contains(PCI)
        && fitted(&firmware());
    found && image().is_some()
}

/// Tenu dès que ce matériel est reconnu : personne ne remplace ce fichier avant que Windows l’autorise.
fn image() -> Option<&'static File> {
    static IMAGE: OnceLock<File> = OnceLock::new();
    IMAGE.get().or_else(|| {
        let exe = std::env::current_exe().ok()?;
        let mut options = OpenOptions::new();
        options.read(true).share_mode(FILE_SHARE_READ);
        let file = options.open(exe).ok()?;
        Some(IMAGE.get_or_init(|| file))
    })
}

/// Tables SMBIOS lues par Windows au démarrage.
fn firmware() -> Vec<u8> {
    let kind = u32::from_be_bytes(*b"RSMB");
    // SAFETY: première demande sans tampon pour connaître la taille, seconde dans un tampon de cette taille.
    unsafe {
        let mut table = vec![0; GetSystemFirmwareTable(kind, 0, null_mut(), 0) as usize];
        let size = GetSystemFirmwareTable(kind, 0, table.as_mut_ptr(), table.len() as u32);
        table.truncate(size as usize);
        table
    }
}

/// La carte mère Z690-C/ac et une barrette DDR4 dont la référence commence par CMW, celle des Vengeance RGB Pro.
fn fitted(table: &[u8]) -> bool {
    let (mut board, mut memory) = (false, false);
    let mut rest = table.get(8..).unwrap_or_default();
    while let Some(&size) = rest.get(1) {
        let Some((body, tail)) = rest.split_at_checked(size.into()) else {
            break;
        };
        // Les textes suivent la structure, chacun terminé par un zéro, et la liste par un zéro de plus.
        let Some(end) = tail.windows(2).position(|pair| pair == [0, 0]) else {
            break;
        };
        let text = |field: usize| {
            let rank = usize::from(*body.get(field)?).checked_sub(1)?;
            tail[..end].split(|&byte| byte == 0).nth(rank)
        };
        match body.first() {
            Some(2) => board |= text(5) == Some(b"Z690-C/ac"),
            Some(17) if body.get(0x12) == Some(&0x1a) => {
                memory |= text(0x1a).is_some_and(|part| part.starts_with(b"CMW"));
            }
            _ => {}
        }
        rest = &tail[end + 2..];
    }
    board && memory
}

/// Second Prisme déjà autorisé, relié par un canal privé.
struct Link {
    pipe: OwnedHandle,
    process: OwnedHandle,
}
static LINK: Mutex<Option<Link>> = Mutex::new(None);
static READY: AtomicBool = AtomicBool::new(false);

fn link() -> MutexGuard<'static, Option<Link>> {
    LINK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Vrai dès que Windows a donné son accord et qu’une barrette a répondu, tant que le second Prisme vit.
pub fn ready() -> bool {
    READY.load(Ordering::Acquire)
        && LINK
            .try_lock()
            .map_or(true, |link| link.as_ref().is_some_and(|open| !open.ended()))
}

/// Barrettes reconnues. Zéro : elles se présentent avant la prochaine couleur.
static FOUND: AtomicU8 = AtomicU8::new(0);
/// Bit ajouté à ces barrettes quand le BIOS laisse leurs puces d’identité ouvertes à l’écriture.
const EXPOSED: u8 = 1 << 7;
pub const WARNING: &str = "Protection SPD désactivée";
/// La veille arrive : plus rien ne part vers le bus.
static ASLEEP: AtomicBool = AtomicBool::new(false);

/// Prisme prévient sans s’arrêter : `bus::permitted` n’atteint que les lumières.
pub fn exposed() -> bool {
    FOUND.load(Ordering::Acquire) & EXPOSED != 0
}

pub fn pause(asleep: bool) {
    ASLEEP.store(asleep, Ordering::Release);
    FOUND.store(0, Ordering::Release);
}

pub fn close() {
    READY.store(false, Ordering::Release);
    *link() = None;
}

/// Demande l’accord de Windows, puis reconnaît les barrettes. Attend la réponse de la personne.
pub fn launch() -> Result<(), String> {
    let check = || runtime::memory_conflict(&crate::hardware::owners()?).map_or(Ok(()), Err);
    if !present() {
        return Err(failed(NAME));
    }
    check()?;
    module()?;
    // Après un bus occupé, la liaison reste : Windows n’est pas interrogé deux fois.
    if link().as_ref().is_none_or(Link::ended) {
        let exe = std::env::current_exe().map_err(failed)?;
        let stamp = UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
        let token = format!("{}-{stamp}", std::process::id());
        let pipe = channel(&token)?;
        let process = elevate(&exe, &token)?;
        let opened = Link { pipe, process };
        opened.pair()?;
        check()?;
        FOUND.store(0, Ordering::Release);
        *link() = Some(opened);
    }
    recognise()?;
    READY.store(true, Ordering::Release);
    Ok(())
}

fn channel(token: &str) -> Result<OwnedHandle, String> {
    let name: Vec<u16> = path(token).encode_utf16().chain([0]).collect();
    local_api::rgb_channel(&name)
}
fn path(token: &str) -> String {
    format!(r"\\.\pipe\Prisme-RAM-{token}")
}

fn elevate(exe: &std::path::Path, token: &str) -> Result<OwnedHandle, String> {
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let args: Vec<u16> = format!("{WORKER} {token}\0").encode_utf16().collect();
    let mut launch = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS
            | SEE_MASK_NOASYNC
            | SEE_MASK_FLAG_NO_UI
            | SEE_MASK_NO_CONSOLE,
        lpVerb: windows_sys::w!("runas"),
        lpFile: file.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: 0,
        ..Default::default()
    };
    // SAFETY: textes UTF-16 terminés, appel synchrone, hProcess transmis une seule fois.
    unsafe {
        if ShellExecuteExW(&mut launch) == 0 || launch.hProcess.is_null() {
            return Err(match GetLastError() {
                ERROR_CANCELLED => {
                    "Autorisation Windows refusée. Les autres sorties restent disponibles.".into()
                }
                code => failed(code),
            });
        }
        Ok(OwnedHandle::from_raw_handle(launch.hProcess))
    }
}

impl Link {
    fn ended(&self) -> bool {
        // SAFETY: poignée de processus gardée par cette liaison.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) != WAIT_TIMEOUT }
    }

    /// Attend le processus que Windows vient d’ouvrir, et lui seul.
    fn pair(&self) -> Result<(), String> {
        let pipe = self.pipe.as_raw_handle();
        // SAFETY: poignées gardées par cette liaison, canal non bloquant.
        let expected = unsafe { GetProcessId(self.process.as_raw_handle()) };
        self.poll(Duration::from_secs(10), || unsafe {
            if ConnectNamedPipe(pipe, null_mut()) == 0 && GetLastError() != ERROR_PIPE_CONNECTED {
                return Ok(None);
            }
            let mut client = 0;
            GetNamedPipeClientProcessId(pipe, &mut client);
            if client == 0 {
                Ok(None)
            } else if client == expected {
                Ok(Some(()))
            } else {
                Err(failed("PID"))
            }
        })
    }

    fn poll<T>(
        &self,
        limit: Duration,
        mut step: impl FnMut() -> Result<Option<T>, String>,
    ) -> Result<T, String> {
        let start = Instant::now();
        loop {
            if let Some(value) = step()? {
                return Ok(value);
            }
            let ended = self.ended();
            if ended || start.elapsed() >= limit {
                return Err(failed(if ended { "Prisme.exe" } else { "timeout" }));
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Une demande, une réponse. L’erreur extérieure rompt la liaison, l’autre vient du bus.
    fn ask(&self, request: &[u8], limit: Duration) -> Result<Result<u8, String>, String> {
        let pipe = self.pipe.as_raw_handle();
        let mut size = 0;
        let mut reply = [0; 256];
        // SAFETY: canal à messages non bloquant, tampons locaux aux tailles annoncées.
        let sent = unsafe {
            WriteFile(
                pipe,
                request.as_ptr(),
                request.len() as u32,
                &mut size,
                null_mut(),
            )
        };
        if sent == 0 || size as usize != request.len() {
            return Err(failed("pipe"));
        }
        // SAFETY: comme ci-dessus.
        let size = self.poll(limit, || unsafe {
            let mut size = 0;
            let length = reply.len() as u32;
            if ReadFile(pipe, reply.as_mut_ptr(), length, &mut size, null_mut()) != 0 {
                Ok(Some(size as usize))
            } else if GetLastError() == ERROR_NO_DATA {
                Ok(None)
            } else {
                Err(failed("pipe"))
            }
        })?;
        match &reply[..size] {
            &[0, value] => Ok(Ok(value)),
            [1, reason @ ..] => Ok(Err(String::from_utf8_lossy(reason).into_owned())),
            _ => Err(failed("pipe")),
        }
    }
}

fn ask(request: &[u8], seconds: u64) -> Result<u8, String> {
    let mut link = link();
    let Some(open) = link.as_ref() else {
        return Err("Autorisation Windows requise".into());
    };
    let answer = open
        .ask(request, Duration::from_secs(seconds))
        .unwrap_or_else(|lost| {
            READY.store(false, Ordering::Release);
            *link = None;
            Err(lost)
        });
    if answer.is_err() {
        FOUND.store(0, Ordering::Release);
    }
    answer
}

/// Un bit par barrette reconnue. Si aucune ne manque, la réponse sert jusqu’à une erreur ou une veille.
pub fn recognise() -> Result<u8, String> {
    let mut found = FOUND.load(Ordering::Acquire);
    if found & ALL != ALL {
        if ASLEEP.load(Ordering::Acquire) {
            return Err(failed("sleep"));
        }
        found = ask(&[0], 5)?;
        FOUND.store(found, Ordering::Release);
    }
    Ok(found & ALL)
}

/// Dix couleurs vers une barrette reconnue. Faux si la veille les retient.
pub fn show(stick: usize, colors: &[Color]) -> Result<bool, String> {
    let colors: &Colors = colors
        .as_flattened()
        .try_into()
        .map_err(|_| failed(colors.len()))?;
    if ASLEEP.load(Ordering::Acquire) {
        return Ok(false);
    }
    if FOUND.load(Ordering::Acquire) == 0 {
        recognise()?;
    }
    let mut request = [stick as u8 + 1; 3 * LEDS + 1];
    request[1..].copy_from_slice(colors);
    ask(&request, 2).map(|_| true)
}

/// Côté élevé, appelé en premier par `main` : ni fenêtre, ni réglage lu.
pub fn dispatch(args: &[String]) -> Option<ExitCode> {
    let [flag, token] = args else { return None };
    (flag == WORKER).then(|| {
        // SAFETY: les DLL chargées ensuite viennent aussi de System32, voir build.rs pour celles du démarrage.
        unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
        match connect(token) {
            Ok(pipe) => {
                serve(pipe, Bus::open);
                ExitCode::SUCCESS
            }
            Err(_) => ExitCode::FAILURE,
        }
    })
}

fn connect(token: &str) -> std::io::Result<File> {
    // Un autre caractère pourrait désigner un fichier au lieu du canal.
    if !token.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    OpenOptions::new()
        .access_mode(FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES)
        .security_qos_flags(SECURITY_ANONYMOUS)
        .open(path(token))
}

/// Répond jusqu’à ce que le premier Prisme ferme le canal. Il ne peut demander que des couleurs.
fn serve(mut pipe: File, open: impl Fn() -> Result<Bus, String>) {
    let mut bus = None;
    let mut request = [0; 3 * LEDS + 2];
    while let Ok(size @ 1..) = pipe.read(&mut request) {
        if request[..size] == [0] {
            // Rouvrir PawnIO relit la protection des puces d’identité, que le BIOS peut lever pendant la veille.
            bus = None;
        }
        let mut answer = || {
            let bus = match &mut bus {
                Some(bus) => bus,
                none => none.insert(open()?),
            };
            match &request[..size] {
                [0] => bus
                    .recognise()
                    .map(|found| found | if bus.exposed { EXPOSED } else { 0 }),
                [stick @ 1..=2, colors @ ..] => {
                    let colors = colors.try_into().map_err(|_| failed("pipe"))?;
                    bus.show(usize::from(stick - 1), colors).map(|()| 0)
                }
                _ => Err(failed("pipe")),
            }
        };
        let reply = match answer() {
            Ok(value) => vec![0, value],
            Err(reason) => {
                // La demande suivante reprend tout depuis l’identité du contrôleur.
                bus = None;
                [&[1], reason.as_bytes()].concat()
            }
        };
        if pipe.write_all(&reply).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bus::tests::{Fake, bus};

    /// Les deux côtés du vrai canal, dans ce seul processus.
    fn linked(token: &str, run: impl FnOnce(&Link, &Mutex<Fake>)) {
        let fake = Fake::shared();
        let pipe = channel(token).unwrap();
        // SAFETY: poignée réelle de ce processus, possédée ici seulement.
        let process = unsafe {
            OwnedHandle::from_raw_handle(OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                std::process::id(),
            ))
        };
        let link = Link { pipe, process };
        let (file, state) = (connect(token).unwrap(), fake.clone());
        let worker = thread::spawn(move || serve(file, || bus(&state)));
        link.pair().unwrap();
        run(&link, &fake);
        drop(link);
        worker.join().unwrap();
    }

    #[test]
    fn colors_cross_the_private_channel_and_nothing_else_is_understood() {
        linked("1-1", |link, fake| {
            let ask = |request: &[u8]| link.ask(request, Duration::from_secs(5)).unwrap();
            assert_eq!(ask(&[0]), Ok(ALL));
            // Protection levée pendant la veille : la reconnaissance du réveil le signale, et les couleurs passent.
            fake.lock().unwrap().open = true;
            assert_eq!(ask(&[0]), Ok(ALL | EXPOSED));
            let request = |stick, size| [&[stick][..], &vec![7; size]].concat();
            assert_eq!(ask(&request(1, 30)), Ok(0));
            assert_eq!(ask(&request(2, 30)), Ok(0));
            let images = std::mem::take(&mut fake.lock().unwrap().images);
            assert_eq!(images.len(), 2);
            assert_eq!([images[0].0, images[1].0], [0x59, 0x5b]);
            assert!(images.iter().all(|(_, image)| image[1..31] == [7; 30]));
            let calls = fake.lock().unwrap().calls;
            // Adresse d’une puce d’identité, longueur fausse, demande inconnue.
            for wrong in [
                request(0x51, 30),
                request(1, 29),
                request(1, 31),
                request(3, 30),
                vec![0, 0],
            ] {
                assert!(ask(&wrong).is_err());
            }
            assert_eq!(fake.lock().unwrap().calls, calls);
            // Une panne du bus garde la liaison, et la barrette se présente de nouveau.
            fake.lock().unwrap().faults = vec![0, 0, 433];
            assert!(ask(&request(1, 30)).unwrap_err().contains("433"));
            assert_eq!(ask(&request(1, 30)), Ok(0));
        });
    }

    #[test]
    fn a_silent_or_foreign_partner_never_blocks_prisme() {
        let link = |token: &str, pid| {
            // SAFETY: comme dans `linked`.
            let process = unsafe {
                OwnedHandle::from_raw_handle(OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                    0,
                    pid,
                ))
            };
            Link {
                pipe: channel(token).unwrap(),
                process,
            }
        };
        let silent = link("1-2", std::process::id());
        let _client = connect("1-2").unwrap();
        silent.pair().unwrap();
        let start = Instant::now();
        assert!(
            silent
                .ask(&[0], Duration::from_millis(50))
                .unwrap_err()
                .contains("timeout")
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        // Un autre processus que celui ouvert par Windows.
        let mut child = std::process::Command::new("cmd")
            .args(["/d", "/c", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let foreign = link("1-3", child.id());
        let _client = connect("1-3").unwrap();
        assert!(foreign.pair().unwrap_err().contains("PID"));
        assert!(!foreign.ended());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(foreign.ended());
        for token in ["", "x", r"1\..\..\C:\Windows\win.ini", "1/2"] {
            assert!(connect(token).is_err());
        }
    }

    #[test]
    fn nothing_is_launched_without_the_exact_hardware() {
        assert!(!present() && !ready());
        assert!(launch().unwrap_err().contains(NAME));
        assert!(Bus::open().is_err());
        assert!(recognise().is_err() && show(0, &[[1; 3]; 10]).is_err());
        assert!(show(0, &[[1; 3]; 9]).unwrap_err().contains('9'));
        FOUND.store(ALL | EXPOSED, Ordering::Release);
        assert_eq!((recognise(), exposed()), (Ok(ALL), true));
        // Pendant la veille, rien n’est demandé. Au réveil, la reconnaissance passe d’abord.
        pause(true);
        assert_eq!(show(0, &[[1; 3]; 10]), Ok(false));
        assert!(recognise().unwrap_err().contains("sleep"));
        pause(false);
        assert!(!exposed() && show(0, &[[1; 3]; 10]).is_err());
        assert!(module().unwrap_err().contains(MODULE));
        assert!(dispatch(&[]).is_none());
        assert!(dispatch(&["--openrgb".into(), "1".into()]).is_none());
    }

    #[test]
    fn memory_is_recognised_from_the_bios_tables() {
        let stick = |kind: u8, memory: u8, part: &str| {
            let mut body = [0; 0x54];
            body[..2].copy_from_slice(&[kind, 0x54]);
            body[0x12] = memory;
            body[0x1a] = 2;
            [&body[..], b"DIMM\0", part.as_bytes(), b"\0\0"].concat()
        };
        let motherboard =
            |name: &[u8]| [&[2, 8, 0, 0, 1, 2, 0, 0], &b"ASRock\0"[..], name, b"\0\0"].concat();
        let on = |board: &[u8], entries: &[Vec<u8>]| {
            [&[0; 8][..], &motherboard(board), &entries.concat()].concat()
        };
        let table = |entries: &[Vec<u8>]| on(b"Z690-C/ac", entries);
        let mine = stick(17, 0x1a, "CMW32GX4M2D3600C18");
        assert!(!fitted(&on(b"Z690 Taichi", std::slice::from_ref(&mine))));
        let other = stick(17, 0x1a, "CMK32GX4M2D3600C18");
        assert!(fitted(&table(&[other.clone(), mine.clone()])));
        for wrong in [
            other,
            stick(17, 0x22, "CMW32GX5"),
            stick(16, 0x1a, "CMW32GX4"),
        ] {
            assert!(!fitted(&table(&[wrong])));
        }
        let whole = table(&[mine]);
        for size in 0..whole.len() - 1 {
            assert!(!fitted(&whole[..size]));
        }
        assert!(!fitted(&[0; 64]));
    }
}
