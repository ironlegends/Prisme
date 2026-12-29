//! Carte EVGA RTX 3080 FTW3 Ultra LHR : couleurs envoyées par le pilote NVIDIA, sans OpenRGB ni droits d’administrateur.
//! Structure publiée par NVIDIA (nvapi.h, MIT) et fonctions I2C par la crate nvapi-sys (MIT).
//! Registres décrits dans docs/OPENRGB.md. Rien n’est enregistré dans la carte.
use crate::engine::Color;
use std::{
    ffi::c_void,
    mem::{offset_of, transmute, transmute_copy},
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    s, w,
};

pub const NAME: &str = "EVGA RTX 3080";
const PCI: &str = r"PCI\VEN_10DE&DEV_2216&SUBSYS_48973842&";
const IDENTITY: [u32; 2] = [0x2216_10de, 0x4897_3842];

const WAKE: [u8; 5] = [4, 0xc6, 0xeb, 0xea, 0x15];
/// Couleur fixe sur les quatre zones. FF laisse le nombre de LED intact.
const FIXED: [u8; 10] = [9, 1, 1, 1, 1, 0xff, 0xff, 0xff, 0xff, 1];
/// Ces cartes reviennent parfois seules à leur effet enregistré.
pub const RECHECK: Duration = Duration::from_secs(10);

/// Dernier filtre avant le bus. La même puce sert à autre chose que l’éclairage :
/// tout autre registre est refusé, dont 0x90, qui enregistre dans la carte.
fn permitted(write: bool, register: u8, data: &[u8]) -> bool {
    match (write, register) {
        (false, 0xb1) => data.len() == 6,
        (false, 0xc0) => data.len() == 10,
        (true, 0xb2) => data == WAKE,
        (true, 0xc0) => data == FIXED,
        (true, 0xc1..=0xc4) => data.len() == 5 && data[..2] == [4, 0xff],
        _ => false,
    }
}

fn failed(detail: impl std::fmt::Display) -> String {
    format!("Échange avec la carte graphique interrompu ({detail}).")
}

/// Vrai pour cette carte exacte, seule de son modèle. Ne charge pas le pilote NVIDIA.
pub fn present() -> bool {
    !cfg!(any(test, feature = "studio-lab")) && single(&installed())
}

/// Appareils PCI présents, séparés par des zéros.
pub(crate) fn installed() -> Vec<u16> {
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut size = 0;
    // SAFETY: liste Windows des appareils PCI présents, tampon de la taille annoncée.
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut size, w!("PCI"), flags) != CR_SUCCESS {
            return vec![];
        }
        let mut list = vec![0; size as usize];
        if CM_Get_Device_ID_ListW(w!("PCI"), list.as_mut_ptr(), size, flags) != CR_SUCCESS {
            return vec![];
        }
        list
    }
}

fn single(list: &[u16]) -> bool {
    let list = String::from_utf16_lossy(list).to_ascii_uppercase();
    list.split('\0').filter(|id| id.starts_with(PCI)).count() == 1
}

type Find = unsafe extern "C" fn(u32) -> *const c_void;
type Plain = unsafe extern "C" fn() -> i32;
type List = unsafe extern "C" fn(*mut [*mut c_void; 64], *mut u32) -> i32;
type Identify = unsafe extern "C" fn(*mut c_void, *mut u32, *mut u32, *mut u32, *mut u32) -> i32;
type Transfer = unsafe extern "C" fn(*mut c_void, *mut Request, *mut [u32; 4]) -> i32;

/// NV_I2C_INFO_V3 en 64 bits.
#[repr(C)]
struct Request {
    version: u32,
    displays: u32,
    ddc: u8,
    address: u8,
    register: *mut u8,
    register_size: u32,
    data: *mut u8,
    size: u32,
    speed: u32,
    khz: u32,
    port: u8,
    port_set: u32,
}
const _: () = assert!(
    size_of::<Request>() == 64
        && offset_of!(Request, address) == 9
        && offset_of!(Request, data) == 32
        && offset_of!(Request, port_set) == 56
);

struct Nvapi {
    dll: HMODULE,
    find: Find,
    initialized: bool,
    card: *mut c_void,
}
// SAFETY: une poignée opaque et une DLL, utilisées par un seul fil à la fois.
unsafe impl Send for Nvapi {}

impl Nvapi {
    fn open() -> Result<Self, String> {
        // SAFETY: DLL de System32, signatures publiées par NVIDIA, tampons locaux aux tailles prévues.
        unsafe {
            let dll = LoadLibraryExW(w!("nvapi64.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if dll.is_null() {
                return Err(failed("nvapi64.dll"));
            }
            let Some(find) = GetProcAddress(dll, s!("nvapi_QueryInterface")) else {
                FreeLibrary(dll);
                return Err(failed("nvapi64.dll"));
            };
            let mut api = Self {
                dll,
                find: transmute::<unsafe extern "system" fn() -> isize, Find>(find),
                initialized: false,
                card: null_mut(),
            };
            let status = api.function::<Plain>(0x0150_e828)?();
            if status != 0 {
                return Err(failed(format!("NVAPI, {status}")));
            }
            api.initialized = true;
            let identify = api.function::<Identify>(0x2ddf_b66e)?;
            let (mut cards, mut count) = ([null_mut(); 64], 0);
            if api.function::<List>(0xe5ac_921f)?(&mut cards, &mut count) != 0 {
                count = 0;
            }
            let mut found = cards.into_iter().take(count as usize).filter(|&card| {
                let [mut device, mut subsystem, mut revision, mut external] = [0; 4];
                identify(
                    card,
                    &mut device,
                    &mut subsystem,
                    &mut revision,
                    &mut external,
                ) == 0
                    && [device, subsystem] == IDENTITY
            });
            let (Some(card), None) = (found.next(), found.next()) else {
                return Err(failed("NVAPI, 10DE:2216"));
            };
            api.card = card;
            Ok(api)
        }
    }

    // SAFETY: T doit être la signature C de la fonction demandée.
    unsafe fn function<T: Copy>(&self, id: u32) -> Result<T, String> {
        let address = unsafe { (self.find)(id) };
        if address.is_null() {
            return Err(failed(format!("NVAPI, 0x{id:08X}")));
        }
        Ok(unsafe { transmute_copy(&address) })
    }

    fn transfer(&self, write: bool, mut register: u8, data: &mut [u8]) -> i32 {
        let mut request = Request {
            version: 3 << 16 | size_of::<Request>() as u32,
            displays: 0,
            ddc: 0,
            address: 0x2d << 1,
            register: &mut register,
            register_size: 1,
            data: data.as_mut_ptr(),
            size: data.len() as u32,
            speed: 0xffff,
            khz: 0,
            port: 1,
            port_set: 1,
        };
        let id = if write { 0x283a_c65a } else { 0x4d7b_0709 };
        // SAFETY: requête, registre et tampon restent en place durant cet appel synchrone.
        unsafe {
            self.function::<Transfer>(id)
                .map_or(-3, |call| call(self.card, &mut request, &mut [0; 4]))
        }
    }
}
impl Drop for Nvapi {
    fn drop(&mut self) {
        // SAFETY: dernière utilisation de la DLL, aucun appel en cours.
        unsafe {
            if self.initialized
                && let Ok(unload) = self.function::<Plain>(0xd22b_dd7e)
            {
                unload();
            }
            FreeLibrary(self.dll);
        }
    }
}

type Bus = dyn FnMut(bool, u8, &mut [u8]) -> i32 + Send;

pub struct Card {
    bus: Box<Bus>,
    checked: Option<Instant>,
}

impl Card {
    /// Reconnaît la carte sans rien y écrire.
    pub fn open() -> Result<Self, String> {
        if !present() {
            return Err(failed(NAME));
        }
        let api = Nvapi::open()?;
        Self::identified(Box::new(move |write, register, data| {
            api.transfer(write, register, data)
        }))
    }

    fn identified(bus: Box<Bus>) -> Result<Self, String> {
        let mut card = Self { bus, checked: None };
        let id: [u8; 6] = card.read(0xb1)?;
        if id[1..3] != [0xfc, 0x2d] {
            return Err(failed(format!("0xB1, {id:02X?}")));
        }
        Ok(card)
    }

    /// Envoie une couleur par zone. Rend faux si `stopped` l’interrompt entre deux écritures.
    pub fn send(&mut self, colors: &[Color], stopped: impl Fn() -> bool) -> Result<bool, String> {
        if colors.len() != 4 {
            return Err(failed(colors.len()));
        }
        let check = self.checked.is_none_or(|at| at.elapsed() >= RECHECK);
        let mut fixed = true;
        if check {
            if stopped() {
                return Ok(false);
            }
            self.exchange(true, 0xb2, &mut WAKE.clone())?;
            let state: [u8; 10] = self.read(0xc0)?;
            let modes = &state[1..5];
            if modes.iter().any(|&mode| mode > 8) {
                return Err(failed(format!("0xC0, {state:02X?}")));
            }
            fixed = self.checked.is_some() && modes == [1; 4];
        }
        for (register, &[r, g, b]) in (0xc1..).zip(colors) {
            if stopped() {
                return Ok(false);
            }
            self.exchange(true, register, &mut [4, 0xff, r, g, b])?;
        }
        if !fixed {
            if stopped() {
                return Ok(false);
            }
            self.exchange(true, 0xc0, &mut FIXED.clone())?;
        }
        if check {
            self.checked = Some(Instant::now());
        }
        Ok(true)
    }

    fn read<const N: usize>(&mut self, register: u8) -> Result<[u8; N], String> {
        let mut data = [0; N];
        self.exchange(false, register, &mut data)?;
        Ok(data)
    }

    /// Une seule reprise, puis l’arrêt : jamais de boucle sur le bus de la carte.
    fn exchange(&mut self, write: bool, register: u8, data: &mut [u8]) -> Result<(), String> {
        let mut status = 0;
        for _ in 0..2 {
            if !permitted(write, register, data) {
                return Err(failed(format!("0x{register:02X}")));
            }
            status = (self.bus)(write, register, data);
            // Chaque trame commence par le nombre d’octets qui suivent. Une lecture ratée n’a pas ce compte.
            if status == 0 && usize::from(data[0]) + 1 == data.len() {
                return Ok(());
            }
        }
        Err(failed(format!("0x{register:02X}, {status}")))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Carte simulée : ses modes, ses pannes à venir et tout ce qu’elle reçoit.
    #[derive(Default)]
    pub(crate) struct Fake {
        modes: [u8; 4],
        pub faults: usize,
        pub writes: Vec<(u8, Vec<u8>)>,
        calls: usize,
    }
    fn bus(fake: &Arc<Mutex<Fake>>, id: [u8; 6]) -> Box<Bus> {
        let fake = fake.clone();
        Box::new(move |write, register, data| {
            let mut card = fake.lock().unwrap();
            card.calls += 1;
            if card.faults > 0 {
                card.faults -= 1;
                // Une lecture ratée peut laisser n’importe quoi dans le tampon.
                if !write {
                    data.fill(0xee);
                }
                return -1;
            }
            match (write, register) {
                (true, _) => {
                    if register == 0xc0 {
                        card.modes.copy_from_slice(&data[1..5]);
                    }
                    card.writes.push((register, data.to_vec()));
                }
                (_, 0xb1) => data.copy_from_slice(&id),
                (_, 0xc0) => {
                    data[0] = 9;
                    data[1..5].copy_from_slice(&card.modes);
                }
                _ => panic!("Unexpected read"),
            }
            0
        })
    }
    pub(crate) fn card() -> (Card, Arc<Mutex<Fake>>) {
        let fake = Arc::new(Mutex::new(Fake {
            modes: [5, 0, 3, 1],
            ..Default::default()
        }));
        let card = Card::identified(bus(&fake, [5, 0xfc, 0x2d, 3, 1, 0x1c])).unwrap();
        (card, fake)
    }
    fn registers(fake: &Mutex<Fake>) -> Vec<u8> {
        let writes = std::mem::take(&mut fake.lock().unwrap().writes);
        writes.into_iter().map(|(register, _)| register).collect()
    }
    const COLORS: [Color; 4] = [[255, 0, 0], [0, 255, 0], [10, 20, 30], [0; 3]];

    #[test]
    fn opening_writes_nothing_then_the_first_image_wakes_and_fixes_the_four_zones() {
        let (mut card, fake) = card();
        assert!(fake.lock().unwrap().writes.is_empty());
        assert_eq!(card.send(&COLORS, || false), Ok(true));
        assert_eq!(
            std::mem::take(&mut fake.lock().unwrap().writes),
            [
                (0xb2, vec![4, 0xc6, 0xeb, 0xea, 0x15]),
                (0xc1, vec![4, 255, 255, 0, 0]),
                (0xc2, vec![4, 255, 0, 255, 0]),
                (0xc3, vec![4, 255, 10, 20, 30]),
                (0xc4, vec![4, 255, 0, 0, 0]),
                (0xc0, vec![9, 1, 1, 1, 1, 255, 255, 255, 255, 1]),
            ]
        );
        card.send(&COLORS, || false).unwrap();
        assert_eq!(registers(&fake), [0xc1, 0xc2, 0xc3, 0xc4]);

        // Après le délai, le mode n’est réécrit que si la carte l’a quitté.
        let late = Instant::now().checked_sub(RECHECK);
        card.checked = late;
        card.send(&COLORS, || false).unwrap();
        assert_eq!(registers(&fake), [0xb2, 0xc1, 0xc2, 0xc3, 0xc4]);
        card.checked = late;
        fake.lock().unwrap().modes = [3; 4];
        card.send(&COLORS, || false).unwrap();
        assert_eq!(registers(&fake), [0xb2, 0xc1, 0xc2, 0xc3, 0xc4, 0xc0]);
        assert!(card.send(&COLORS[..3], || false).is_err());
        assert!(registers(&fake).is_empty());
    }

    #[test]
    fn an_unknown_controller_or_state_is_refused_before_any_color() {
        for id in [[5, 0xfc, 0x2e, 3, 1, 4], [6, 0xfc, 0x2d, 3, 1, 4], [0; 6]] {
            let fake = Arc::default();
            assert!(Card::identified(bus(&fake, id)).is_err());
            assert!(registers(&fake).is_empty());
        }
        let (mut card, fake) = card();
        fake.lock().unwrap().modes = [1, 1, 9, 1];
        assert!(card.send(&COLORS, || false).unwrap_err().contains("0xC0"));
        assert_eq!(registers(&fake), [0xb2]);
    }

    #[test]
    fn only_the_lighting_frames_reach_the_bus() {
        for register in 0..=255u8 {
            for size in 0..=32 {
                for fill in [0, 1, 4, 9, 0xff] {
                    let data = vec![fill; size];
                    assert!(!permitted(true, register, &data));
                    let read = matches!((register, size), (0xb1, 6) | (0xc0, 10));
                    assert_eq!(permitted(false, register, &data), read);
                }
            }
            for frame in [
                &WAKE[..],
                &FIXED,
                &[4, 0xff, 1, 2, 3],
                &[4, 0x9e, 0xeb, 0, 0x90],
            ] {
                let expected = match register {
                    0xb2 => frame == WAKE,
                    0xc0 => frame == FIXED,
                    0xc1..=0xc4 => frame == [4, 0xff, 1, 2, 3],
                    _ => false,
                };
                assert_eq!(permitted(true, register, frame), expected, "{register:02X}");
            }
        }
        // Aucun nombre de LED ni effet ne peut être modifié.
        for i in 0..FIXED.len() {
            let mut frame = FIXED;
            frame[i] ^= 2;
            assert!(!permitted(true, 0xc0, &frame));
        }
        let (mut card, fake) = card();
        let calls = fake.lock().unwrap().calls;
        assert!(
            card.exchange(true, 0x90, &mut [4, 0x9e, 0xeb, 0, 0x90])
                .is_err()
        );
        assert_eq!(fake.lock().unwrap().calls, calls);
    }

    #[test]
    fn one_failure_is_retried_once_and_a_stop_leaves_the_other_zones_alone() {
        let (mut card, fake) = card();
        card.send(&COLORS, || false).unwrap();
        registers(&fake);
        fake.lock().unwrap().faults = 1;
        card.send(&COLORS, || false).unwrap();
        assert_eq!(registers(&fake), [0xc1, 0xc2, 0xc3, 0xc4]);
        let calls = fake.lock().unwrap().calls;
        fake.lock().unwrap().faults = 9;
        let error = card.send(&COLORS, || false).unwrap_err();
        assert!(error.contains("0xC1, -1"), "{error}");
        assert_eq!(fake.lock().unwrap().calls, calls + 2);
        fake.lock().unwrap().faults = 0;
        let sent = std::cell::Cell::new(0);
        let stopped = || sent.replace(sent.get() + 1) == 2;
        assert_eq!(card.send(&COLORS, stopped), Ok(false));
        assert_eq!(registers(&fake), [0xc1, 0xc2]);
        assert_eq!(card.send(&COLORS, || true), Ok(false));
        assert!(registers(&fake).is_empty());
    }

    #[test]
    fn only_one_card_of_this_exact_model_is_accepted() {
        let list = |ids: &[&str]| ids.join("\0").encode_utf16().collect::<Vec<_>>();
        let mine = r"PCI\VEN_10DE&DEV_2216&SUBSYS_48973842&REV_A1\4&1&0&0008";
        let audio = r"PCI\VEN_10DE&DEV_1AEF&SUBSYS_48973842&REV_A1\4&1&0&0108";
        assert!(single(&list(&[audio, mine, "\0"])));
        assert!(single(&list(&[&mine.to_ascii_lowercase()])));
        assert!(!single(&list(&[mine, mine])));
        for other in [
            audio,
            r"PCI\VEN_10DE&DEV_2216&SUBSYS_48853842&REV_A1\4",
            r"PCI\VEN_10DE&DEV_2206&SUBSYS_38973842&REV_A1\4",
            "",
        ] {
            assert!(!single(&list(&[other])));
        }
        assert!(!present());
        assert!(Card::open().is_err());
    }

    fn real() -> Card {
        assert_eq!(std::env::var("PRISME_VRAIE_CARTE").as_deref(), Ok("oui"));
        assert!(single(&installed()));
        let card = crate::runtime::Mode {
            gpu: true,
            ..Default::default()
        };
        crate::runtime::allowed(card, &crate::hardware::owners().unwrap()).unwrap();
        let api = Nvapi::open().unwrap();
        Card::identified(Box::new(move |write, register, data| {
            let start = Instant::now();
            let status = api.transfer(write, register, data);
            let sense = if write { "write" } else { "read" };
            println!(
                "{sense} 0x{register:02X} {data:02X?} status {status} in {:?}",
                start.elapsed()
            );
            status
        }))
        .unwrap()
    }
    #[test]
    #[ignore = "read the physical GPU without writing, with explicit permission"]
    fn real_card_state() {
        real().read::<10>(0xc0).unwrap();
    }
    #[test]
    #[ignore = "change the physical GPU colors with explicit permission"]
    fn real_card_colors() {
        const EACH: [Color; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255; 3]];
        let mut card = real();
        for zone in 0..4 {
            let mut colors = [[0; 3]; 4];
            colors[zone] = EACH[zone];
            card.send(&colors, || false).unwrap();
            std::thread::sleep(Duration::from_secs(3));
        }
        card.send(&EACH, || false).unwrap();
        card.read::<10>(0xc0).unwrap();
    }
}
