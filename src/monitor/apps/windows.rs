//! Ce que Windows laisse lire à un compte ordinaire, sans ouvrir les autres programmes.
use super::{
    Gpu, KERNEL, Raw,
    file::{File, line, wide},
};
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    mem::offset_of,
    ptr::{null, null_mut},
    sync::Arc,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, UNICODE_STRING},
    Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
    Storage::FileSystem::QueryDosDeviceW,
    System::{Performance::*, Services::*, SystemInformation::GetWindowsDirectoryW},
    UI::WindowsAndMessaging::*,
};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: i32, out: *mut c_void, size: u32, needed: *mut u32) -> i32;
}
const PROCESSES: i32 = 5;
const IMAGE_OF: i32 = 88;
const TOO_SMALL: i32 = 0xC000_0004u32 as i32;

/// Début de SYSTEM_PROCESS_INFORMATION en 64 bits, avec les champs réservés que Windows y remplit.
#[repr(C)]
struct Entry {
    next: u32,
    threads: u32,
    private: i64,
    faults: [u32; 2],
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    image: UNICODE_STRING,
    priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
    key: usize,
    memory: [usize; 12],
    operations: [i64; 3],
    /// Octets lus, puis écrits.
    transfers: [i64; 2],
}
const _: () = assert!(offset_of!(Entry, pid) == 80 && offset_of!(Entry, transfers) == 232);

pub(super) struct System {
    buffer: Vec<u64>,
    /// « \Device\HarddiskVolume3\ » et « C:\ ».
    drives: Vec<(String, String)>,
    root: String,
    files: HashMap<String, Arc<File>>,
    counters: Option<Counters>,
    services: HashMap<u32, Vec<String>>,
}
impl Default for System {
    fn default() -> Self {
        let mut root = [0u16; 260];
        let n = unsafe { GetWindowsDirectoryW(root.as_mut_ptr(), 260) }.min(260) as usize;
        Self {
            buffer: vec![0; 1 << 16],
            drives: drives(),
            root: String::from_utf16_lossy(&root[..n]),
            files: HashMap::new(),
            counters: Counters::open(),
            services: HashMap::new(),
        }
    }
}

impl System {
    pub(super) fn processes(&mut self) -> Option<Vec<Raw>> {
        let mut needed = 0;
        for _ in 0..4 {
            let size = (self.buffer.len() * 8) as u32;
            let out = self.buffer.as_mut_ptr().cast();
            // SAFETY: tampon aligné sur 8 octets, à la taille annoncée.
            match unsafe { NtQuerySystemInformation(PROCESSES, out, size, &mut needed) } {
                0 => return Some(self.decode(needed as usize)),
                TOO_SMALL => self.buffer.resize(needed as usize / 8 + (1 << 13), 0),
                _ => return None,
            }
        }
        None
    }
    fn decode(&self, used: usize) -> Vec<Raw> {
        let start = self.buffer.as_ptr().cast::<u8>();
        let used = used.min(self.buffer.len() * 8);
        let (mut list, mut at) = (Vec::with_capacity(512), 0);
        while at + size_of::<Entry>() <= used {
            // SAFETY: l’entrée tient dans ce que Windows a écrit, et le nom pointe dans ce tampon.
            let (e, image) = unsafe {
                let e = &*start.add(at).cast::<Entry>();
                let name: &[u16] = if e.image.Buffer.is_null() {
                    &[]
                } else {
                    std::slice::from_raw_parts(e.image.Buffer, e.image.Length as usize / 2)
                };
                (e, String::from_utf16_lossy(name))
            };
            // Le numéro 0 compte le temps libre.
            if e.pid != 0 {
                list.push(Raw {
                    pid: e.pid as u32,
                    parent: e.parent as u32,
                    created: e.created as u64,
                    image,
                    threads: e.threads,
                    cpu: (e.user + e.kernel) as u64,
                    private: e.private as u64,
                    io: (e.transfers[0] + e.transfers[1]) as u64,
                });
            }
            if e.next == 0 {
                break;
            }
            at += e.next as usize;
        }
        list
    }

    pub(super) fn processor_time(&self) -> Option<u64> {
        let (mut idle, mut kernel, mut user) = (0, 0, 0);
        // Le temps noyau inclut le temps inactif : la somme est la capacité entière.
        (unsafe { crate::monitor::GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0)
            .then_some(kernel + user)
    }

    pub(super) fn file(&mut self, p: &Raw) -> Arc<File> {
        let device = image_path(p.pid);
        let key = device.clone().unwrap_or_else(|| p.image.clone());
        if let Some(f) = self.files.get(&key) {
            return f.clone();
        }
        let path = device.map(|d| {
            self.dos(&d).unwrap_or_else(|| {
                // Une clé USB ou un disque branché depuis : relire les lettres.
                self.drives = drives();
                self.dos(&d).unwrap_or(d)
            })
        });
        let image = path
            .as_deref()
            .and_then(|p| p.rsplit('\\').next())
            .unwrap_or(&p.image)
            .to_string();
        // Prisme ne se présente pas dans son propre fichier.
        let file = Arc::new(if p.pid == std::process::id() {
            File::described(path, &image, &self.root, "Prisme".into(), String::new())
        } else {
            File::new(path, &image, &self.root)
        });
        self.files.insert(key, file.clone());
        file
    }
    fn dos(&self, device: &str) -> Option<String> {
        self.drives
            .iter()
            .find_map(|(from, to)| Some(format!("{to}{}", device.strip_prefix(from.as_str())?)))
    }
    /// Un fichier que plus rien n’utilise sera relu : il a pu être remplacé entre-temps.
    pub(super) fn forget(&mut self) {
        self.files.retain(|_, f| Arc::strong_count(f) > 1);
    }

    /// Relus seulement quand un service inconnu démarre.
    pub(super) fn services(&mut self, pid: u32) -> Vec<String> {
        if !self.services.contains_key(&pid) {
            self.services = services();
        }
        self.services.remove(&pid).unwrap_or_default()
    }

    pub(super) fn windows(&self) -> HashSet<u32> {
        let mut found = HashSet::new();
        // SAFETY: l’énumération se termine avant le retour ; `found` lui survit.
        unsafe { EnumWindows(Some(window), (&raw mut found) as LPARAM) };
        found
    }

    pub(super) fn gpu(&mut self) -> Option<Gpu> {
        self.counters.as_mut()?.read()
    }
}

/// Le chemin complet, même pour les programmes qu’un compte ordinaire ne peut pas ouvrir.
fn image_path(pid: u32) -> Option<String> {
    #[repr(C)]
    struct Query {
        pid: usize,
        name: UNICODE_STRING,
    }
    if pid == KERNEL {
        return None;
    }
    let mut text = vec![0u16; 1 << 12];
    let mut q = Query {
        pid: pid as usize,
        name: UNICODE_STRING {
            Length: 0,
            MaximumLength: (text.len() * 2) as u16,
            Buffer: text.as_mut_ptr(),
        },
    };
    let size = size_of::<Query>() as u32;
    // SAFETY: Windows écrit au plus MaximumLength octets dans `text`.
    let status =
        unsafe { NtQuerySystemInformation(IMAGE_OF, (&raw mut q).cast(), size, null_mut()) };
    let n = (q.name.Length as usize / 2).min(text.len());
    let path = String::from_utf16_lossy(&text[..n]);
    // Quelques morceaux du noyau n’ont qu’un nom, sans fichier.
    (status == 0 && path.starts_with('\\')).then_some(path)
}

fn drives() -> Vec<(String, String)> {
    ('A'..='Z')
        .filter_map(|letter| {
            let mut to = [0u16; 512];
            let name = wide(&format!("{letter}:"));
            let n = unsafe { QueryDosDeviceW(name.as_ptr(), to.as_mut_ptr(), 512) };
            let to = to.split(|c| *c == 0).next().filter(|_| n > 0)?;
            Some((
                format!("{}\\", String::from_utf16_lossy(to)),
                format!("{letter}:\\"),
            ))
        })
        .collect()
}

fn services() -> HashMap<u32, Vec<String>> {
    let mut found: HashMap<u32, Vec<String>> = HashMap::new();
    let mut block = vec![0u64; 1 << 15];
    let (mut needed, mut count, mut resume) = (0, 0, 0);
    // SAFETY: gestionnaire ouvert en lecture puis fermé ; les textes pointent dans `block`.
    unsafe {
        let manager = OpenSCManagerW(null(), null(), SC_MANAGER_ENUMERATE_SERVICE);
        if manager.is_null() {
            return found;
        }
        let done = EnumServicesStatusExW(
            manager,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_ACTIVE,
            block.as_mut_ptr().cast(),
            (block.len() * 8) as u32,
            &mut needed,
            &mut count,
            &mut resume,
            null(),
        );
        CloseServiceHandle(manager);
        if done != 0 {
            let list = block.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>();
            for s in std::slice::from_raw_parts(list, count as usize) {
                let name = line(windows_core::PCWSTR(s.lpDisplayName).as_wide());
                // « Presse-papiers_3ae881 » : Windows ajoute le numéro de la session.
                let name = match name.rsplit_once('_') {
                    Some((n, id)) if id.len() > 3 && u64::from_str_radix(id, 16).is_ok() => {
                        n.into()
                    }
                    _ => name,
                };
                let pid = s.ServiceStatusProcess.dwProcessId;
                found.entry(pid).or_default().push(name);
            }
        }
    }
    found
}

/// Une fenêtre compte si l’on peut la voir et la nommer. Windows en cache d’autres (« cloaked »).
unsafe extern "system" fn window(h: HWND, found: LPARAM) -> i32 {
    let mut title = [0u16; 2];
    unsafe {
        if IsWindowVisible(h) == 0
            // Le titre rangé par Windows : demander à la fenêtre attendrait qu’elle réponde.
            || InternalGetWindowText(h, title.as_mut_ptr(), 2) == 0
            || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
        {
            return 1;
        }
        let mut hidden = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut hidden).cast(), 4);
        if hidden != 0 {
            return 1;
        }
        // Une application du Store loge dans un cadre tenu par Windows.
        let class = windows_sys::w!("Windows.UI.Core.CoreWindow");
        let inside = FindWindowExW(h, null_mut(), class, null());
        let mut pid = 0;
        GetWindowThreadProcessId(if inside.is_null() { h } else { inside }, &mut pid);
        (*(found as *mut HashSet<u32>)).insert(pid);
        1
    }
}

/// Compteurs de Windows : le temps de chaque moteur du GPU et la mémoire vidéo, par processus.
struct Counters {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    block: Vec<u64>,
}
impl Counters {
    fn open() -> Option<Self> {
        let mut c = Self {
            query: null_mut(),
            engines: null_mut(),
            memory: null_mut(),
            block: vec![],
        };
        // SAFETY: chemins constants ; `Drop` ferme la requête, et ses compteurs avec elle.
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut c.query) != 0 {
                return None;
            }
            let engines = windows_sys::w!(r"\GPU Engine(*)\Utilization Percentage");
            let memory = windows_sys::w!(r"\GPU Process Memory(*)\Dedicated Usage");
            (PdhAddEnglishCounterW(c.query, engines, 0, &mut c.engines) == 0
                && PdhAddEnglishCounterW(c.query, memory, 0, &mut c.memory) == 0
                && PdhCollectQueryData(c.query) == 0)
                .then_some(c)
        }
    }
    fn read(&mut self) -> Option<Gpu> {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let mut gpu = Gpu::default();
        self.each(self.engines, PDH_FMT_DOUBLE, |pid, engine, v| {
            let v = unsafe { v.doubleValue };
            if v > 0. {
                gpu.engines.push((pid, engine, v));
            }
        })?;
        self.each(self.memory, PDH_FMT_LARGE, |pid, _, v| {
            *gpu.memory.entry(pid).or_default() += unsafe { v.largeValue }.max(0) as u64;
        })?;
        Some(gpu)
    }
    fn each(
        &mut self,
        counter: PDH_HCOUNTER,
        format: PDH_FMT,
        mut take: impl FnMut(u32, u64, PDH_FMT_COUNTERVALUE_0),
    ) -> Option<()> {
        for _ in 0..3 {
            let (mut size, mut count) = ((self.block.len() * 8) as u32, 0);
            let out = if self.block.is_empty() {
                null_mut()
            } else {
                self.block.as_mut_ptr().cast()
            };
            // SAFETY: tampon aligné, à la taille annoncée ; les noms pointent dans ce tampon.
            unsafe {
                match PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, out) {
                    0 if !out.is_null() => {
                        for item in std::slice::from_raw_parts(out, count as usize) {
                            // 0 et 1 : valeur valide, inchangée ou nouvelle.
                            let name = windows_core::PCWSTR(item.szName).to_string();
                            if item.FmtValue.CStatus < 2
                                && let Some((pid, engine)) = name.ok().as_deref().and_then(instance)
                            {
                                take(pid, engine, item.FmtValue.Anonymous);
                            }
                        }
                        return Some(());
                    }
                    0 => return Some(()),
                    PDH_MORE_DATA => self.block.resize(size as usize / 8 + 512, 0),
                    _ => return None,
                }
            }
        }
        None
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// « pid_1234_luid_0x0_0x1_phys_0_eng_3_engtype_3D » : le processus, puis le moteur.
fn instance(name: &str) -> Option<(u32, u64)> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let (pid, engine) = name.strip_prefix("pid_")?.split_once('_')?;
    let mut hash = DefaultHasher::new();
    engine.hash(&mut hash);
    Some((pid.parse().ok()?, hash.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_answers_an_ordinary_account() {
        let mut system = System::default();
        let list = system.processes().unwrap();
        let own = list.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(own.private > 1 << 16 && own.threads > 0 && own.created > 0);
        let path = |p: &str| p.to_lowercase();
        assert_eq!(
            system.file(own).path.as_deref().map(path),
            Some(path(&std::env::current_exe().unwrap().to_string_lossy()))
        );
        let a = instance("pid_1234_luid_0x0_0x1_phys_0_eng_3_engtype_3D").unwrap();
        let b = instance("pid_99_luid_0x0_0x1_phys_0_eng_3_engtype_3D").unwrap();
        assert_eq!((a.0, b.0, a.1), (1234, 99, b.1));
        assert!(instance("_Total").is_none());
    }
}
