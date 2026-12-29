//! Seulement le processus en cours. Le worker de suivi appelle ce code à sa cadence existante.
use std::time::Instant;

#[derive(Default)]
pub(super) struct Usage {
    previous: Option<(Instant, u64)>,
}

impl Usage {
    fn cpu(&mut self, now: Instant, ticks: Option<u64>, processors: u32) -> Option<u32> {
        let old = self.previous.take();
        let ticks = ticks.filter(|_| processors > 0)?;
        self.previous = Some((now, ticks));
        let (then, previous) = old?;
        // FILETIME compte des unités de 100 ns, tous les fils confondus.
        let capacity =
            (now.checked_duration_since(then)?.as_nanos() / 100) * u128::from(processors);
        let used = u128::from(ticks.checked_sub(previous)?);
        if capacity == 0 || used > capacity {
            return None;
        }
        Some(((used * 1000 + capacity / 2) / capacity) as u32)
    }

    pub(super) fn sample(&mut self, metrics: &mut super::Metrics) {
        use windows_sys::Win32::{
            Foundation::FILETIME,
            System::{ProcessStatus::*, Threading::*},
        };
        let mut created = FILETIME::default();
        let mut ended = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let mut memory = PROCESS_MEMORY_COUNTERS {
            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let ticks = |ft: FILETIME| u64::from(ft.dwHighDateTime) << 32 | u64::from(ft.dwLowDateTime);
        // SAFETY: pseudo-handle du processus courant, sans ouverture ni fermeture.
        // Les API écrivent dans des structures locales de la taille attendue.
        unsafe {
            let process = GetCurrentProcess();
            let times = GetProcessTimes(process, &mut created, &mut ended, &mut kernel, &mut user);
            let total = if times != 0 {
                ticks(kernel).checked_add(ticks(user))
            } else {
                None
            };
            metrics.prisme_cpu_tenths = self.cpu(
                Instant::now(),
                total,
                GetActiveProcessorCount(ALL_PROCESSOR_GROUPS),
            );
            if K32GetProcessMemoryInfo(process, &mut memory, memory.cb) != 0
                && memory.WorkingSetSize > 0
            {
                metrics.prisme_ram_mib =
                    u32::try_from(memory.WorkingSetSize.div_ceil(1 << 20)).ok();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dashboard_cpu_uses_elapsed_time_and_all_processors_in_tenths_of_a_percent() {
        let mut usage = Usage::default();
        let t = Instant::now();
        let at = |n| t + Duration::from_secs(n);
        assert_eq!(usage.cpu(t, Some(180_000), 8), None);
        assert_eq!(usage.cpu(at(1), Some(10_180_000), 8), Some(125));
        assert_eq!(usage.cpu(at(3), Some(10_340_000), 8), Some(1));
        assert_eq!(usage.cpu(at(4), Some(10_340_000), 8), Some(0));
        assert_eq!(usage.cpu(at(5), None, 8), None);
        assert_eq!(usage.cpu(at(6), Some(15_000_000), 8), None);
        assert_eq!(usage.cpu(at(6), Some(15_000_000), 8), None);
        assert_eq!(usage.cpu(at(7), Some(0), 8), None);
        assert_eq!(usage.cpu(at(8), Some(200_000_000), 8), None);
        assert_eq!(usage.cpu(at(9), Some(201_000_000), 0), None);
    }
}
