//! Mesures locales en lecture seule. Aucune temporisation dans la boucle de mesure.

pub(crate) mod apps;
pub(crate) mod gpu;
mod process;
use std::{
    ffi::{c_char, c_void},
    ptr,
};

#[derive(Debug, Clone, Default)]
pub struct Metrics {
    pub(crate) sampled_at: Option<u64>,
    pub(crate) board: Option<crate::cooling::readings::Board>,
    pub cpu_pct: Option<u32>,
    pub ram_pct: Option<u32>,
    pub prisme_cpu_tenths: Option<u32>,
    pub prisme_ram_mib: Option<u32>,
    pub used_mib: Option<u64>,
    pub total_mib: Option<u64>,
    pub gpu_pct: Option<u32>,
    pub gpu_temp_c: Option<u32>,
    pub gpu_fans: Vec<u32>,
    /// Vitesses en tr/min déclarées par NVML pour les deux canaux de la RTX 3080.
    pub gpu_rpm: Option<[u32; 2]>,
    pub gpu_power_w: Option<u32>,
    pub vram_pct: Option<u32>,
    pub vram_used_mib: Option<u64>,
    pub vram_total_mib: Option<u64>,
    pub gpu_clock_mhz: Option<u32>,
    pub memory_clock_mhz: Option<u32>,
    pub memory_load_pct: Option<u32>,
    /// Qui utilise le PC à cet instant.
    pub(crate) apps: Option<std::sync::Arc<apps::Reading>>,
}

type Handle = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct MemoryStatus {
    length: u32,
    load: u32,
    total: u64,
    available: u64,
    // Fichier d’échange, mémoire virtuelle et mémoire virtuelle étendue.
    other: [u64; 5],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    // Un FILETIME contient deux DWORD, poids faible en premier sur Windows x64.
    fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    fn GetSystemDirectoryW(path: *mut u16, capacity: u32) -> u32;
    fn LoadLibraryExW(path: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *const c_void;
    fn FreeLibrary(module: Handle) -> i32;
}

pub struct Monitor {
    process: process::Usage,
    previous: Option<Times>,
    gpu: Option<Nvml>,
    apps: Option<apps::Tracker>,
}

impl Default for Monitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor {
    pub fn new() -> Self {
        Self {
            previous: None,
            process: Default::default(),
            gpu: Nvml::load(),
            apps: None,
        }
    }

    /// Réservé au worker du tableau à 1 Hz. Le rendu RGB ne lit ni fichier ni mémoire partagée.
    pub fn sample_instruments(&mut self) -> Metrics {
        let mut metrics = self.sample();
        self.process.sample(&mut metrics);
        metrics.board = crate::cooling::readings::sample();
        metrics.apps = self.apps.get_or_insert_with(Default::default).sample();
        metrics
    }

    pub fn sample(&mut self) -> Metrics {
        let mut metrics = sample_system(&mut self.previous);
        if let Some(gpu) = &self.gpu {
            gpu.sample(&mut metrics);
        }
        metrics
    }
}

pub(crate) fn sample_system(previous: &mut Option<Times>) -> Metrics {
    let mut status = MemoryStatus {
        length: size_of::<MemoryStatus>() as u32,
        ..Default::default()
    };
    let mut metrics = if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        memory(status.total, status.available)
    } else {
        Metrics::default()
    };
    let (mut idle, mut kernel, mut user) = (0, 0, 0);
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0 {
        let now = (idle, kernel, user);
        metrics.cpu_pct = previous.replace(now).and_then(|old| cpu_pct(old, now));
    } else {
        *previous = None;
    }
    metrics
}

fn percent(part: u64, total: u64) -> Option<u32> {
    if total == 0 || part > total {
        return None;
    }
    Some(((u128::from(part) * 100 + u128::from(total / 2)) / u128::from(total)) as u32)
}

type Times = (u64, u64, u64);
fn cpu_pct(old: Times, new: Times) -> Option<u32> {
    // Le temps noyau inclut le temps inactif.
    let idle = new.0.checked_sub(old.0)?;
    let kernel = new.1.checked_sub(old.1)?;
    let user = new.2.checked_sub(old.2)?;
    let total = kernel.checked_add(user)?;
    percent(total.checked_sub(idle)?, total)
}

fn memory(total: u64, available: u64) -> Metrics {
    if total == 0 || available > total {
        return Metrics::default();
    }
    let used = total - available;
    Metrics {
        ram_pct: percent(used, total),
        used_mib: Some(used >> 20),
        total_mib: Some(total >> 20),
        ..Default::default()
    }
}

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

// nvmlMemory_t (v1), en octets. La mémoire utilisée inclut la réserve du pilote.
#[repr(C)]
#[derive(Default)]
struct VideoMemory {
    total: u64,
    free: u64,
    used: u64,
}

impl Metrics {
    fn record_vram(&mut self, memory: VideoMemory) {
        self.vram_pct = percent(memory.used, memory.total);
        self.vram_used_mib = self.vram_pct.map(|_| memory.used >> 20);
        self.vram_total_mib = self.vram_pct.map(|_| memory.total >> 20);
    }

    fn record_utilization(&mut self, utilization: Utilization) {
        self.gpu_pct = (utilization.gpu <= 100).then_some(utilization.gpu);
        // Fraction du temps passé à lire ou écrire en mémoire vidéo.
        self.memory_load_pct = (utilization.memory <= 100).then_some(utilization.memory);
    }
}

type Lifecycle = unsafe extern "C" fn() -> i32;
type DeviceAt = unsafe extern "C" fn(u32, *mut Handle) -> i32;
type ReadUtilization = unsafe extern "C" fn(Handle, *mut Utilization) -> i32;
type ReadMemory = unsafe extern "C" fn(Handle, *mut VideoMemory) -> i32;
type ReadValue = unsafe extern "C" fn(Handle, *mut u32) -> i32;
type ReadIndexed = unsafe extern "C" fn(Handle, u32, *mut u32) -> i32;

type ReadCount = unsafe extern "C" fn(*mut u32) -> i32;
type ReadName = unsafe extern "C" fn(Handle, *mut c_char, u32) -> i32;
type ReadRpm = unsafe extern "C" fn(Handle, *mut FanSpeedInfo) -> i32;

// nvmlFanSpeedInfo_v1_t. La consigne ne constitue pas une mesure optique.
#[repr(C)]
struct FanSpeedInfo {
    version: u32,
    fan: u32,
    speed: u32,
}
fn fan_rpm(n: u32, get: impl Fn(&mut FanSpeedInfo) -> i32) -> Option<[u32; 2]> {
    if n != 2 {
        return None;
    }
    let speed = |fan| {
        let mut reading = FanSpeedInfo {
            version: (1 << 24) | size_of::<FanSpeedInfo>() as u32,
            fan,
            speed: u32::MAX,
        };
        (get(&mut reading) == 0 && reading.fan == fan && reading.speed <= 30_000)
            .then_some(reading.speed)
    };
    Some([speed(0)?, speed(1)?])
}

struct Nvml {
    module: Handle,
    shutdown: Option<Lifecycle>,
}

impl Nvml {
    fn load() -> Option<Self> {
        const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
        let mut path = vec![0u16; 260];
        let n = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
        if n == 0 || n >= path.len() {
            return None;
        }
        path.truncate(n);
        path.extend("\\nvml.dll\0".encode_utf16());
        let module =
            unsafe { LoadLibraryExW(path.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if module.is_null() {
            return None;
        }
        let mut nvml = Self {
            module,
            shutdown: None,
        };
        // Résoudre les deux fonctions avant toute initialisation.
        unsafe {
            let init = nvml.symbol::<Lifecycle>(c"nvmlInit_v2")?;
            let shutdown = nvml.symbol::<Lifecycle>(c"nvmlShutdown")?;
            if init() != 0 {
                return None;
            }
            nvml.shutdown = Some(shutdown);
        }
        Some(nvml)
    }

    // Sécurité : T doit être le pointeur de fonction C correspondant à cet export
    // et ne doit pas être utilisé après le déchargement du module.
    unsafe fn symbol<T: Copy>(&self, name: &std::ffi::CStr) -> Option<T> {
        let address = unsafe { GetProcAddress(self.module, name.as_ptr()) };
        if address.is_null() {
            return None;
        }
        Some(unsafe { std::mem::transmute_copy(&address) })
    }

    fn single_rtx(&self, device: Handle, n: u32) -> Option<()> {
        self.single_model(device, n, "NVIDIA GeForce RTX 3080")
    }
    fn single_model(&self, device: Handle, n: u32, expected: &str) -> Option<()> {
        let mut name = [0u8; 128];
        // SAFETY: exports de lecture de NVML, signatures du SDK NVIDIA,
        // appareil et bibliothèque valides durant l’appel.
        unsafe {
            let count = self.symbol::<ReadCount>(c"nvmlDeviceGetCount_v2")?;
            let model = self.symbol::<ReadName>(c"nvmlDeviceGetName")?;
            if n != 2
                || query(|out| count(out)) != Some(1)
                || model(device, name.as_mut_ptr().cast(), name.len() as u32) != 0
                || std::ffi::CStr::from_bytes_until_nul(&name).ok()?.to_bytes()
                    != expected.as_bytes()
            {
                return None;
            }
            Some(())
        }
    }

    fn rtx_rpm(&self, device: Handle, n: u32) -> Option<[u32; 2]> {
        self.single_rtx(device, n)?;
        self.pair_rpm(device, n)
    }
    fn pair_rpm(&self, device: Handle, n: u32) -> Option<[u32; 2]> {
        // SAFETY: l'appareil reste lié à cette instance de NVML.
        unsafe {
            let get = self.symbol::<ReadRpm>(c"nvmlDeviceGetFanSpeedRPM")?;
            fan_rpm(n, |value| get(device, value))
        }
    }

    fn sample(&self, m: &mut Metrics) {
        // Chaque export peut être absent selon la version du pilote.
        unsafe {
            let Some(at) = self.symbol::<DeviceAt>(c"nvmlDeviceGetHandleByIndex_v2") else {
                return;
            };
            let Some(device) = query(|out| at(0, out)).filter(|d| !d.is_null()) else {
                return;
            };
            if let Some(get) = self.symbol::<ReadUtilization>(c"nvmlDeviceGetUtilizationRates")
                && let Some(utilization) = query(|out| get(device, out))
            {
                m.record_utilization(utilization);
            }
            if let Some(get) = self.symbol::<ReadMemory>(c"nvmlDeviceGetMemoryInfo")
                && let Some(memory) = query(|out| get(device, out))
            {
                m.record_vram(memory);
            }
            if let Some(get) = self.symbol::<ReadIndexed>(c"nvmlDeviceGetClockInfo") {
                const NVML_CLOCK_GRAPHICS: u32 = 0;
                const NVML_CLOCK_MEM: u32 = 2;
                m.gpu_clock_mhz = query(|out| get(device, NVML_CLOCK_GRAPHICS, out));
                m.memory_clock_mhz = query(|out| get(device, NVML_CLOCK_MEM, out));
            }
            if let Some(get) = self.symbol::<ReadIndexed>(c"nvmlDeviceGetTemperature") {
                const NVML_TEMPERATURE_GPU: u32 = 0;
                m.gpu_temp_c = query(|out| get(device, NVML_TEMPERATURE_GPU, out));
            }
            if let Some(get) = self.symbol::<ReadValue>(c"nvmlDeviceGetPowerUsage") {
                m.gpu_power_w =
                    query(|out| get(device, out)).map(|mw| mw / 1000 + u32::from(mw % 1000 >= 500));
            }
            if let (Some(count), Some(get)) = (
                self.symbol::<ReadValue>(c"nvmlDeviceGetNumFans"),
                self.symbol::<ReadIndexed>(c"nvmlDeviceGetFanSpeed_v2"),
            ) && let Some(n) = query(|out| count(device, out))
            {
                m.gpu_fans = fans(n, |i| query(|out| get(device, i, out)));
                m.gpu_rpm = self.rtx_rpm(device, n);
            }
        }
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe {
            if let Some(shutdown) = self.shutdown {
                shutdown();
            }
            FreeLibrary(self.module);
        }
    }
}

fn query<T: Default>(read: impl FnOnce(&mut T) -> i32) -> Option<T> {
    let mut value = T::default();
    (read(&mut value) == 0).then_some(value)
}

fn fans(count: u32, get: impl Fn(u32) -> Option<u32>) -> Vec<u32> {
    // Limiter les appels au pilote. Une lecture partielle décalerait les indices.
    if count > 16 {
        return vec![];
    }
    // Le pourcentage NVML peut dépasser 100 selon le modèle.
    (0..count)
        .map(get)
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_includes_idle() {
        assert_eq!(cpu_pct((5, 10, 2), (65, 85, 27)), Some(40));
        assert_eq!(cpu_pct((0, 0, 0), (1, 1, 2)), Some(67));
        assert_eq!(cpu_pct((0, 0, 0), (0, u64::MAX, 0)), Some(100));
        assert_eq!(cpu_pct((0, 0, 0), (2, 2, 0)), Some(0));
    }

    #[test]
    fn invalid_counter_intervals_are_unavailable() {
        for end in [
            (1, 2, 3),
            (0, 3, 4),
            (2, 1, 5),
            (1, 3, 2),
            (10, 3, 4),
            (1, u64::MAX, 10),
        ] {
            assert_eq!(cpu_pct((1, 2, 3), end), None);
        }
    }

    #[test]
    fn physical_memory_in_mib() {
        let m = memory(16 << 30, 4 << 30);
        assert_eq!(
            (m.used_mib, m.total_mib, m.ram_pct),
            (Some(12288), Some(16384), Some(75))
        );
        assert_eq!(memory(0, 0).ram_pct, None);
        assert_eq!(memory(4096, 4097).used_mib, None);
    }

    #[test]
    fn vram_occupancy_is_independent_of_memory_activity() {
        let mut m = Metrics::default();
        m.record_vram(VideoMemory {
            total: 8 << 30,
            free: 6 << 30,
            used: 2 << 30,
        });
        m.record_utilization(Utilization {
            gpu: 101,
            memory: 70,
        });
        assert_eq!(
            (m.vram_used_mib, m.vram_total_mib, m.vram_pct),
            (Some(2048), Some(8192), Some(25))
        );
        assert_eq!((m.gpu_pct, m.memory_load_pct), (None, Some(70)));
        m.record_utilization(Utilization {
            gpu: 0,
            memory: u32::MAX,
        });
        assert_eq!((m.gpu_pct, m.memory_load_pct), (Some(0), None));
    }

    #[test]
    fn invalid_vram_is_unavailable() {
        for (total, used) in [(0, 0), (10, 11)] {
            let mut m = Metrics::default();
            m.record_vram(VideoMemory {
                total,
                free: 0,
                used,
            });
            assert_eq!(
                (m.vram_used_mib, m.vram_total_mib, m.vram_pct),
                (None, None, None)
            );
        }
    }

    #[test]
    fn failed_query_never_reports_a_fake_zero() {
        assert_eq!(query(|_: &mut u32| 3), None);
        assert_eq!(
            query(|v| {
                *v = 42;
                15
            }),
            None
        );
        assert_eq!(
            query(|v| {
                *v = 0;
                0
            }),
            Some(0)
        );
    }

    #[test]
    fn preserve_fan_order_and_percentages() {
        assert_eq!(fans(2, |i| Some(i * 105)), vec![0, 105]);
        assert!(fans(2, |i| (i == 1).then_some(42)).is_empty());
        assert!(fans(u32::MAX, |_| panic!()).is_empty());
    }

    #[test]
    fn windows_metrics_without_driver() {
        let mut monitor = Monitor {
            previous: None,
            process: Default::default(),
            gpu: None,
            apps: Default::default(),
        };
        let m = monitor.sample();
        assert_eq!(m.cpu_pct, None);
        assert!(m.total_mib.is_some_and(|total| total > 0));
        assert!(m.ram_pct.is_some_and(|pct| pct <= 100));
        assert_eq!((m.gpu_pct, m.gpu_temp_c, m.gpu_power_w), (None, None, None));
        assert!(m.gpu_fans.is_empty());
        assert_eq!(
            (
                m.vram_pct,
                m.memory_load_pct,
                m.gpu_clock_mhz,
                m.memory_clock_mhz
            ),
            (None, None, None, None)
        );
    }

    #[test]
    fn rpm_keeps_zero_and_never_shifts_a_failed_sensor() {
        let result = fan_rpm(2, |request| {
            assert_eq!(request.version, 0x0100000c);
            request.speed = request.fan * 1250;
            0
        });
        assert_eq!(result, Some([0, 1250]));
        assert_eq!(fan_rpm(1, |_| panic!("missing sensor")), None);
        assert_eq!(fan_rpm(2, |v| v.fan as i32), None);
        assert_eq!(
            fan_rpm(2, |r| {
                r.fan = 0;
                0
            }),
            None
        );
        assert_eq!(
            fan_rpm(2, |r| {
                r.speed = u32::MAX;
                0
            }),
            None
        );
    }

    #[test]
    fn sample_host() {
        let mut monitor = Monitor::new();
        let first = monitor.sample();
        println!("{first:?}");
        assert_eq!(first.cpu_pct, None);
        assert!(first.used_mib.is_some());
        assert!(first.gpu_pct.is_none_or(|pct| pct <= 100));
    }
}
