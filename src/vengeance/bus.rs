//! Bus de la mémoire, dans le processus élevé : PawnIO, son module SmbusI801 et les deux contrôleurs d’éclairage.
//! Échanges décrits dans docs/OPENRGB.md, interface de PawnIO d’après son en-tête public. Aucun code d’OpenRGB.
use super::{Colors, LEDS, NAME, STICKS, failed};
use std::{
    fs::{File, OpenOptions},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, SECURITY_ATTRIBUTES},
        System::{IO::DeviceIoControl, Threading::*},
    },
    w,
};

const DEVICE: &str = r"\\?\GLOBALROOT\Device\PawnIO";
const LOAD: u32 = 0xa1b2_2084;
const EXECUTE: u32 = 0xa1b2_2104;
const VERSION: u32 = 0xa1b2_2184;
/// « i801 », puis le contrôleur 8086:7AA3 de la carte mère 1849:7AA3.
const CONTROLLER: [u64; 2] = [0x3130_3869, 0x7aa3_1849_7aa3_8086];

/// Une image au plus toutes les 33 ms : le BIOS et les capteurs partagent ce bus.
const GAP: Duration = Duration::from_millis(33);

fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0, |crc, byte| {
        (0..8).fold(crc ^ byte, |c: u8, _| {
            (c << 1) ^ if c >= 128 { 7 } else { 0 }
        })
    })
}

/// Dernier filtre avant le bus. À un bit de ces adresses, les puces d’identité des barrettes empêchent
/// le PC de démarrer si on les modifie : toute autre adresse, commande ou longueur est refusée.
fn permitted(address: u8, write: bool, command: u8, data: &[u8]) -> bool {
    STICKS.iter().any(|stick| stick.address == address)
        && match (write, command) {
            (false, 0x40 | 0x42..=0x44) => data.len() == 1,
            (true, 0x21 | 0x61) => data == [0],
            (true, 0x31) => data.len() == 3 * LEDS + 2 && data[0] == LEDS as u8 && crc8(data) == 0,
            _ => false,
        }
}

/// Nom de la fonction sur 32 octets, puis ses cellules de 64 bits.
fn request(name: &str, cells: &[u64]) -> Vec<u8> {
    let mut bytes = vec![0; 32];
    bytes[..name.len()].copy_from_slice(name.as_bytes());
    bytes.extend(cells.iter().flat_map(|cell| cell.to_le_bytes()));
    bytes
}

fn control(device: &File, code: u32, input: &[u8], output: &mut [u8]) -> Result<usize, u32> {
    let mut size = 0;
    // SAFETY: tampons locaux aux tailles annoncées, appel synchrone, erreur lue aussitôt.
    unsafe {
        if DeviceIoControl(
            device.as_raw_handle(),
            code,
            input.as_ptr().cast(),
            input.len() as u32,
            output.as_mut_ptr().cast(),
            output.len() as u32,
            &mut size,
            null_mut(),
        ) == 0
        {
            return Err(GetLastError());
        }
    }
    Ok(size as usize)
}

/// Verrou commun aux logiciels de mesure, tenu le temps d’un échange.
struct Lock(OwnedHandle);
impl Lock {
    fn open(name: *const u16) -> Result<Self, String> {
        let mut descriptor = null_mut();
        // SAFETY: textes terminés par zéro, descripteur libéré après son seul usage, poignée transmise une fois.
        let raw = unsafe {
            // Accès complet pour tous : créé par un administrateur, il exclurait sinon les autres logiciels.
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w!("D:(A;;GA;;;WD)"),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            ) == 0
            {
                return Err(failed("mutex"));
            }
            let security = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            let mut raw = CreateMutexW(&security, 0, name);
            LocalFree(descriptor);
            if raw.is_null() {
                raw = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE, 0, name);
            }
            raw
        };
        if raw.is_null() {
            return Err(failed("mutex"));
        }
        // SAFETY: poignée valide, possédée ici seulement.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(raw) }))
    }

    fn hold<T>(&self, run: impl FnOnce() -> Result<T, u32>) -> Result<T, u32> {
        let raw = self.0.as_raw_handle();
        // SAFETY: verrou pris et rendu par ce fil.
        unsafe {
            let result = match WaitForSingleObject(raw, 250) {
                WAIT_OBJECT_0 => run(),
                // Un programme s’est arrêté au milieu d’un échange : laisser le bus se libérer.
                WAIT_ABANDONED => Err(ERROR_RETRY),
                _ => return Err(ERROR_BUSY),
            };
            ReleaseMutex(raw);
            result
        }
    }
}

type Driver = dyn FnMut(&[u8], &mut [u8]) -> Result<usize, u32>;

pub(super) struct Bus {
    driver: Box<Driver>,
    lock: Lock,
    /// Dernier échange réussi avec chaque barrette reconnue.
    seen: [Option<Instant>; STICKS.len()],
    /// Le BIOS laisse les puces d’identité ouvertes à l’écriture : `permitted` reste seul à les garder.
    pub exposed: bool,
}

fn refused(code: u32) -> String {
    failed(format!("PawnIO, {code}"))
}

impl Bus {
    /// Prépare PawnIO, sans rien envoyer sur le bus.
    pub fn open() -> Result<Self, String> {
        if !super::present() {
            return Err(failed(NAME));
        }
        let module = super::module()?;
        let device = OpenOptions::new()
            .read(true)
            .write(true)
            .open(DEVICE)
            .map_err(|e| refused(e.raw_os_error().unwrap_or_default() as u32))?;
        let mut version = [0; 4];
        control(&device, VERSION, &[], &mut version).map_err(refused)?;
        // Interface vérifiée depuis la 2.2. Une autre version majeure peut la changer.
        if !(0x0002_0200..0x0003_0000).contains(&u32::from_le_bytes(version)) {
            return Err(failed(format!("PawnIO {}.{}", version[2], version[1])));
        }
        control(&device, LOAD, &module, &mut []).map_err(refused)?;
        Self::new(
            Box::new(move |input, output| control(&device, EXECUTE, input, output)),
            Lock::open(w!("Global\\Access_SMBUS.HTP.Method"))?,
        )
    }

    fn new(mut driver: Box<Driver>, lock: Lock) -> Result<Self, String> {
        let mut identity = [0; 24];
        driver(&request("ioctl_identity", &[]), &mut identity).map_err(refused)?;
        let cells = identity.as_chunks().0;
        if [cells[0], cells[2]].map(u64::from_le_bytes) != CONTROLLER {
            return Err(failed(format!("SMBus, {:02X?}", cells[2])));
        }
        let mut protected = [0; 8];
        driver(&request("ioctl_write_protection", &[]), &mut protected).map_err(refused)?;
        // Le module dort pendant la transmission au lieu d’occuper un cœur.
        driver(&request("ioctl_set_sleep_mode", &[1]), &mut []).map_err(refused)?;
        Ok(Self {
            driver,
            lock,
            seen: [None; STICKS.len()],
            exposed: protected == [0; 8],
        })
    }

    /// Un bit par barrette reconnue. Une seule suffit.
    pub fn recognise(&mut self) -> Result<u8, String> {
        let (mut mask, mut last) = (0, Ok(()));
        for stick in 0..STICKS.len() {
            match self.identify(stick) {
                Ok(()) => mask |= 1 << stick,
                error => last = error,
            }
        }
        if mask == 0 {
            last.map(|()| 0)
        } else {
            Ok(mask)
        }
    }

    /// Lit la fiche de la barrette. Les deux octets écrits choisissent cette fiche, sans changer la lumière.
    fn identify(&mut self, stick: usize) -> Result<(), String> {
        self.seen[stick] = None;
        let unknown = |id: &[u8]| {
            let address = STICKS[stick].address;
            Err(failed(format!("0x{address:02X}, {id:02X?}")))
        };
        for (command, known) in [(0x43, [0x1a, 0x1b, 0x1c]), (0x44, [1, 3, 4])] {
            let kind = self.read(stick, command)?;
            if !known.contains(&kind) {
                return unknown(&[command, kind]);
            }
        }
        // Un autre programme peut décaler la lecture : une seule reprise, puis l’arrêt.
        for _ in 0..2 {
            self.exchange(stick, true, 0x61, &mut [0])?;
            self.exchange(stick, true, 0x21, &mut [0])?;
            let mut card = [0; 32];
            for byte in &mut card {
                *byte = self.read(stick, 0x40)?;
            }
            if self.read(stick, 0x42)? != crc8(&card) {
                continue;
            }
            // Corsair, Vengeance RGB Pro DDR4, éclairage direct. Le reste peut contenir un numéro de série.
            if !matches!(card, [0x1c, 0x1b, 0 | 1, 1, ..]) || card[28] < 4 {
                return unknown(&[card[0], card[1], card[2], card[3], card[28]]);
            }
            self.seen[stick] = Some(Instant::now());
            return Ok(());
        }
        unknown(&[])
    }

    /// Affiche dix couleurs : une seule écriture, rien d’enregistré dans la barrette.
    pub fn show(&mut self, stick: usize, colors: &Colors) -> Result<(), String> {
        if self.seen[stick].is_none() {
            self.identify(stick)?;
        }
        if let Some(at) = self.seen[stick].take() {
            thread::sleep(GAP.saturating_sub(at.elapsed()));
        }
        let mut frame = [LEDS as u8; 3 * LEDS + 2];
        let (crc, image) = frame.split_last_mut().unwrap();
        image[1..].copy_from_slice(colors);
        *crc = crc8(image);
        self.exchange(stick, true, 0x31, &mut frame)?;
        self.seen[stick] = Some(Instant::now());
        Ok(())
    }

    fn read(&mut self, stick: usize, command: u8) -> Result<u8, String> {
        let mut data = [0];
        self.exchange(stick, false, command, &mut data)?;
        Ok(data[0])
    }

    /// Trois essais au plus quand un autre occupe le bus. Toute autre erreur arrête aussitôt.
    fn exchange(
        &mut self,
        stick: usize,
        write: bool,
        command: u8,
        data: &mut [u8],
    ) -> Result<(), String> {
        let address = STICKS[stick].address;
        let mut status = 0;
        for attempt in 0..3 {
            if !permitted(address, write, command, data) {
                break;
            }
            thread::sleep(Duration::from_millis(50 * attempt));
            // Adresse, sens, commande, puis le type : 2 pour un octet, 5 pour un bloc précédé de sa longueur.
            let block = data.len() > 1;
            let kind = if block { 5 } else { 2 };
            let mut cells = vec![address.into(), (!write).into(), command.into(), kind];
            if block {
                let mut packed = [0; 40];
                packed[0] = data.len() as u8;
                packed[1..=data.len()].copy_from_slice(data);
                cells.extend(packed.as_chunks().0.iter().map(|&c| u64::from_le_bytes(c)));
            } else if write {
                cells.push(data[0].into());
            }
            let input = request("ioctl_smbus_xfer", &cells);
            let mut reply = [0; 8];
            let size = if write { 0 } else { reply.len() };
            let driver = &mut self.driver;
            match self.lock.hold(|| driver(&input, &mut reply[..size])) {
                Ok(n) if n == size => {
                    if !write {
                        data[0] = reply[0];
                    }
                    return Ok(());
                }
                Err(code @ (ERROR_BUSY | ERROR_SEM_TIMEOUT | ERROR_RETRY)) => status = code,
                other => {
                    status = other.err().unwrap_or_default();
                    break;
                }
            }
        }
        Err(failed(format!(
            "0x{address:02X}, 0x{command:02X}, {status}"
        )))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Deux barrettes derrière PawnIO simulé, qui relit chaque demande octet par octet.
    #[derive(Default)]
    pub(crate) struct Fake {
        cards: [Vec<u8>; 2],
        crc: Option<u8>,
        cursor: usize,
        /// Codes d’erreur des prochains échanges.
        pub faults: Vec<u32>,
        pub images: Vec<(u64, Vec<u8>)>,
        /// Dernière demande reçue, telle quelle.
        last: Vec<u8>,
        pub calls: usize,
        controller: [u64; 2],
        /// Le BIOS laisse les puces d’identité ouvertes à l’écriture.
        pub open: bool,
    }

    /// Fiche fictive : micrologiciel 1.2.18, protocole 4.
    fn card(model: u8) -> Vec<u8> {
        let mut card = vec![0x1c, 0x1b, model, 1, 0, 0, 0, 0, 2, 1, 0x12];
        card.resize(32, 0);
        card[28] = 4;
        card
    }

    impl Fake {
        pub fn shared() -> Arc<Mutex<Self>> {
            Arc::new(Mutex::new(Self {
                cards: [card(0), card(1)],
                controller: CONTROLLER,
                ..Default::default()
            }))
        }

        fn run(&mut self, input: &[u8], output: &mut [u8]) -> Result<usize, u32> {
            let (name, cells) = input.split_at(32);
            let name = str::from_utf8(name).unwrap().trim_end_matches('\0');
            let cells: Vec<_> = cells
                .as_chunks()
                .0
                .iter()
                .map(|&c| u64::from_le_bytes(c))
                .collect();
            match (name, cells.as_slice()) {
                ("ioctl_identity", []) => {
                    let [chip, pci] = self.controller.map(u64::to_le_bytes);
                    output.copy_from_slice(&[chip, [9; 8], pci].concat());
                    return Ok(24);
                }
                ("ioctl_write_protection", []) => {
                    output.copy_from_slice(&u64::from(!self.open).to_le_bytes());
                    return Ok(8);
                }
                ("ioctl_set_sleep_mode", [1]) => return Ok(0),
                ("ioctl_smbus_xfer", _) => {}
                other => panic!("{other:?}"),
            }
            self.calls += 1;
            self.last = input.to_vec();
            if !self.faults.is_empty() {
                let code = self.faults.remove(0);
                if code != 0 {
                    return Err(code);
                }
            }
            let stick = match cells[0] {
                0x59 => 0,
                0x5b => 1,
                other => panic!("Forbidden address: {other:#x}"),
            };
            let card = &self.cards[stick];
            // Une barrette absente ne répond pas.
            if card.is_empty() {
                return Err(433);
            }
            match cells[1..] {
                [1, command, 2] => {
                    let value = match command {
                        0x43 => 0x1c,
                        0x44 => 4,
                        0x40 => {
                            self.cursor += 1;
                            card[self.cursor - 1]
                        }
                        0x42 => self.crc.unwrap_or_else(|| crc8(card)),
                        other => panic!("Forbidden read: {other:#x}"),
                    };
                    output.copy_from_slice(&u64::from(value).to_le_bytes());
                    Ok(8)
                }
                [0, 0x61 | 0x21, 2, 0] => {
                    self.cursor = 0;
                    Ok(0)
                }
                [0, 0x31, 5, ..] if cells.len() == 9 => {
                    assert!(output.is_empty());
                    let bytes = &input[64..];
                    assert_eq!((bytes[0], &bytes[33..]), (32, &[0; 7][..]));
                    self.images.push((cells[0], bytes[1..33].to_vec()));
                    Ok(0)
                }
                _ => panic!("Forbidden write: {cells:x?}"),
            }
        }
    }

    pub(crate) fn bus(fake: &Arc<Mutex<Fake>>) -> Result<Bus, String> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name: Vec<u16> = format!("Local\\Prisme-RAM-{}-{n}\0", std::process::id())
            .encode_utf16()
            .collect();
        let fake = fake.clone();
        let driver = move |input: &[u8], output: &mut [u8]| fake.lock().unwrap().run(input, output);
        Bus::new(Box::new(driver), Lock::open(name.as_ptr())?)
    }

    /// Trames de la fiche de protocole, calculées sans ce code.
    #[test]
    fn frames_match_the_vectors_written_before_the_driver() {
        assert_eq!(crc8(b"123456789"), 0xf4);
        let solid = |rgb: [u8; 3]| -> Colors { rgb.repeat(LEDS).try_into().unwrap() };
        let gradient = std::array::from_fn(|i| {
            let led = (i / 3) as u8;
            [255 - 25 * led, 10 * led, 25 * led][i % 3]
        });
        let mut first = [0; 30];
        first[0] = 255;
        let mut last = [0; 30];
        last[29] = 255;
        let fake = Fake::shared();
        let mut bus = bus(&fake).unwrap();
        for (colors, crc) in [
            (solid([0; 3]), 0xbb),
            (solid([255, 0, 0]), 0x6c),
            (solid([0, 255, 0]), 0x48),
            (solid([0, 0, 255]), 0x44),
            (solid([255; 3]), 0x60),
            (gradient, 0x55),
            (first, 0xdb),
            (last, 0x48),
            (std::array::from_fn(|i| i as u8 + 1), 0x7c),
        ] {
            for (stick, address) in [(0, 0x59), (1, 0x5b)] {
                bus.show(stick, &colors).unwrap();
                let image = [&[10], &colors[..], &[crc]].concat();
                assert_eq!(fake.lock().unwrap().images.pop(), Some((address, image)));
            }
        }
        // Demande complète, telle que PawnIO la reçoit.
        bus.show(0, &solid([255, 0, 0])).unwrap();
        let mut expected = b"ioctl_smbus_xfer".to_vec();
        expected.resize(104, 0);
        expected[32] = 0x59;
        expected[48] = 0x31;
        expected[56] = 5;
        expected[64..66].copy_from_slice(&[0x20, 10]);
        expected[66..96].copy_from_slice(&solid([255, 0, 0]));
        expected[96] = 0x6c;
        assert_eq!(fake.lock().unwrap().last, expected);
    }

    #[test]
    fn only_the_lighting_exchanges_reach_the_bus() {
        let mut image = [10; 32];
        image[31] = crc8(&image[..31]);
        for address in 0..=255 {
            let ours = [0x59, 0x5b].contains(&address);
            for command in 0..=255 {
                for write in [false, true] {
                    for data in [
                        &[][..],
                        &[0],
                        &[1],
                        &[0; 2],
                        &image[..31],
                        &[0; 32],
                        &[0; 33],
                    ] {
                        let expected = match (write, command, data) {
                            (false, 0x40 | 0x42 | 0x43 | 0x44, [_]) => ours,
                            (true, 0x21 | 0x61, [0]) => ours,
                            _ => false,
                        };
                        assert_eq!(permitted(address, write, command, data), expected);
                    }
                    let expected = ours && write && command == 0x31;
                    assert_eq!(permitted(address, write, command, &image), expected);
                }
            }
        }
        // Un seul bit changé dans l’image, et rien ne part.
        for bit in 0..256 {
            let mut wrong = image;
            wrong[bit / 8] ^= 1 << (bit % 8);
            assert!(!permitted(0x59, true, 0x31, &wrong));
        }
        let fake = Fake::shared();
        let mut bus = bus(&fake).unwrap();
        for command in [0x82, 0x23, 0x32, 0x90, 0xa0] {
            assert!(bus.exchange(0, true, command, &mut [0]).is_err());
        }
        assert_eq!(fake.lock().unwrap().calls, 0);
    }

    #[test]
    fn opening_is_silent_and_an_unknown_controller_or_stick_gets_no_image() {
        for (cell, value) in [(0, 0x3130_3868), (1, 0x7aa3_1849_7aa3_8087)] {
            let fake = Fake::shared();
            fake.lock().unwrap().controller[cell] = value;
            assert!(bus(&fake).is_err());
            assert_eq!(fake.lock().unwrap().calls, 0);
        }
        let fake = Fake::shared();
        fake.lock().unwrap().open = true;
        assert!(bus(&fake).unwrap().exposed);
        assert_eq!(fake.lock().unwrap().calls, 0);
        let spoil = |index: usize, value: u8| {
            let mut wrong = card(0);
            wrong[index] = value;
            wrong
        };
        // Absente, vide, illisible, autre marque, autre modèle, protocole trop ancien.
        for wrong in [
            vec![],
            vec![0; 32],
            vec![255; 32],
            spoil(1, 0x1a),
            spoil(2, 2),
            spoil(3, 2),
            spoil(28, 3),
        ] {
            let fake = Fake::shared();
            fake.lock().unwrap().cards[0] = wrong;
            let mut bus = bus(&fake).unwrap();
            assert_eq!(fake.lock().unwrap().calls, 0);
            assert_eq!(bus.recognise(), Ok(0b10));
            assert!(bus.show(0, &[1; 30]).is_err());
            assert!(fake.lock().unwrap().images.is_empty());
            bus.show(1, &[1; 30]).unwrap();
            fake.lock().unwrap().cards[1].clear();
            assert!(bus.recognise().is_err());
        }
        // Une fiche dont le contrôle ne tombe pas juste est relue une fois, puis refusée.
        let fake = Fake::shared();
        fake.lock().unwrap().crc = Some(1);
        assert!(bus(&fake).unwrap().identify(0).is_err());
        assert_eq!(fake.lock().unwrap().calls, 2 + 2 * 35);
    }

    #[test]
    fn a_busy_bus_is_retried_and_any_other_error_stops_at_once() {
        let fake = Fake::shared();
        let mut bus = bus(&fake).unwrap();
        assert_eq!(bus.recognise(), Ok(0b11));
        let mut run = |faults: &[u32]| {
            let mut state = fake.lock().unwrap();
            state.faults = faults.to_vec();
            state.calls = 0;
            drop(state);
            let result = bus.show(0, &[7; 30]);
            let mut state = fake.lock().unwrap();
            state.faults.clear();
            (result, state.calls, std::mem::take(&mut state.images).len())
        };
        assert_eq!(run(&[]), (Ok(()), 1, 1));
        assert_eq!(run(&[170, 121]), (Ok(()), 3, 1));
        let (error, calls, images) = run(&[1237, 170, 121]);
        assert!(error.unwrap_err().contains("0x59, 0x31, 121"));
        assert_eq!((calls, images), (3, 0));
        // Après un échec, la barrette se présente avant toute nouvelle couleur.
        assert_eq!(run(&[]), (Ok(()), 38, 1));
        let (error, calls, images) = run(&[433]);
        assert!(error.unwrap_err().contains("433"));
        assert_eq!((calls, images), (1, 0));
    }

    #[test]
    fn images_keep_their_distance_and_wait_for_the_shared_lock() {
        let fake = Fake::shared();
        let mut bus = bus(&fake).unwrap();
        bus.recognise().unwrap();
        let start = Instant::now();
        for _ in 0..4 {
            bus.show(0, &[1; 30]).unwrap();
        }
        assert!(start.elapsed() >= 3 * GAP);
        // Verrou tenu par un autre : trois attentes, aucun échange. Abandonné, il est rendu puis repris.
        let calls = fake.lock().unwrap().calls;
        let raw = bus.lock.0.as_raw_handle() as usize;
        let (held, wait) = std::sync::mpsc::channel();
        let (release, free) = std::sync::mpsc::channel::<()>();
        let owner = thread::spawn(move || {
            // SAFETY: poignée gardée par le bus pendant tout l’essai, verrou laissé à la fin du fil.
            unsafe { WaitForSingleObject(raw as HANDLE, 1000) };
            held.send(()).unwrap();
            let _ = free.recv();
        });
        wait.recv().unwrap();
        assert!(bus.show(0, &[1; 30]).unwrap_err().contains("170"));
        assert_eq!(fake.lock().unwrap().calls, calls);
        drop(release);
        owner.join().unwrap();
        bus.show(0, &[1; 30]).unwrap();
    }
}
