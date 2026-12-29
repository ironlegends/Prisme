//! Inspection NVML. Pas d’identifiant, de profil ni de commande dans le rapport.
use super::*;
#[cfg(prisme_cooling)]
pub(crate) mod direct;
use serde_json::{Value, json};

#[cfg(all(feature = "gpu-sensor", not(feature = "studio-lab")))]
pub(crate) mod sensor;

#[derive(Default, PartialEq, Eq, Debug, serde::Serialize)]
struct Reading {
    temperature_c: Option<u32>,
    policy: [Option<u32>; 2],
    target_pct: [Option<u32>; 2],
    indicated_pct: [Option<u32>; 2],
}

type Range = unsafe extern "C" fn(Handle, *mut u32, *mut u32) -> i32;

struct Gpu {
    api: Nvml,
    device: Handle,
}

impl Gpu {
    fn open() -> Option<Self> {
        Self::open_model("NVIDIA GeForce RTX 3080")
    }
    fn open_model(name: &str) -> Option<Self> {
        let api = Nvml::load()?;
        // SAFETY: signatures de lecture nvml.h, appareil rattaché à cette bibliothèque.
        let device = unsafe {
            let at = api.symbol::<DeviceAt>(c"nvmlDeviceGetHandleByIndex_v2")?;
            let device = query(|out| at(0, out)).filter(|d| !d.is_null())?;
            let count = api.symbol::<ReadValue>(c"nvmlDeviceGetNumFans")?;
            api.single_model(device, query(|out| count(device, out))?, name)?;
            device
        };
        Some(Self { api, device })
    }

    fn sample(&self) -> Reading {
        let read = |get: Option<ReadIndexed>, i| {
            let mut out = u32::MAX;
            // SAFETY: handle vivant et pointeur de sortie valide.
            (unsafe { get?(self.device, i, &mut out) } == 0 && out != u32::MAX).then_some(out)
        };
        // SAFETY: seulement les requêtes de lecture indexées ci-dessous.
        let get = |name| unsafe { self.api.symbol::<ReadIndexed>(name) };
        let both = |name| {
            let query = get(name);
            [0, 1].map(|i| read(query, i))
        };
        Reading {
            temperature_c: read(get(c"nvmlDeviceGetTemperature"), 0),
            policy: both(c"nvmlDeviceGetFanControlPolicy_v2"),
            target_pct: both(c"nvmlDeviceGetTargetFanSpeed"),
            indicated_pct: both(c"nvmlDeviceGetFanSpeed_v2"),
        }
    }

    fn report(&self) -> Value {
        // SAFETY: sorties locales distinctes. Une valeur absente reste nulle en JSON.
        let limits = unsafe {
            self.api
                .symbol::<Range>(c"nvmlDeviceGetMinMaxFanSpeed")
                .and_then(|get| {
                    let (mut lo, mut hi) = (u32::MAX, u32::MAX);
                    (get(self.device, &mut lo, &mut hi) == 0 && lo < hi && hi <= 100)
                        .then_some([lo, hi])
                })
        };
        json!({"rtx3080_channels":2,"limits_pct":limits,"readings":self.sample()})
    }
}

// Processus à détecter : ce programme reprend lui-même toutes les sorties à son retour.
pub(crate) const TAKEOVER: [&str; 2] = ["fancontrol.exe", "fancontrol.service.exe"];

pub(crate) fn controller(name: &str) -> bool {
    TAKEOVER.contains(&name)
        || matches!(
            name,
            "msiafterburner.exe"
                | "precisionx_x64.exe"
                | "precisionx1.exe"
                | "evgaprecisionx.exe"
                | "gputweakiii.exe"
                | "argusmonitor.exe"
                | "signalrgb.exe"
        )
}

#[test]
fn recognizes_a_controller_with_or_without_its_ui() {
    assert!(TAKEOVER.into_iter().all(controller));
    assert!(!controller(&TAKEOVER[0].replace(".exe", ".example.exe")));
}

pub(crate) fn check() -> Value {
    if cfg!(any(test, feature = "studio-lab")) {
        return json!({"mode":"read-only","hardware":"isolated","writes":false});
    }
    let card = Gpu::open().map(|gpu| gpu.report());
    use crate::cooling::readings::{shared, unix_now};
    let shared = unix_now().and_then(shared).map(|board| board.fans.len());
    json!({"mode":"read-only","writes":false,"hardware":card,"known_controllers":crate::hardware::matching(controller).ok().map(|p| p.len()),
         "hwinfo_fan_count":shared,"independent_tach_verified":false})
}
