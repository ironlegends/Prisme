//! Moyennes par minute des dernières 24 heures, en mémoire uniquement.
use crate::{cooling::readings::Role, monitor::Metrics};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, fmt::Write};

const DAY: usize = 24 * 60;

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Metric {
    #[default]
    Cpu,
    Ram,
    Gpu,
    Temperature,
    Power,
    Fans,
    Vram,
    GpuClock,
    MemoryClock,
    MemoryLoad,
    CpuTemperature,
    CpuRpm,
    CaseRpm,
    PumpRpm,
    PrismeCpu,
    PrismeRam,
}

impl Metric {
    pub const ALL: [Self; 16] = [
        Self::Cpu,
        Self::Ram,
        Self::Gpu,
        Self::Temperature,
        Self::Power,
        Self::Fans,
        Self::Vram,
        Self::GpuClock,
        Self::MemoryClock,
        Self::MemoryLoad,
        Self::CpuTemperature,
        Self::CpuRpm,
        Self::CaseRpm,
        Self::PumpRpm,
        Self::PrismeCpu,
        Self::PrismeRam,
    ];

    pub fn live(self, m: &Metrics, now: u64) -> Option<u32> {
        if matches!(
            self,
            Self::CpuTemperature | Self::CpuRpm | Self::CaseRpm | Self::PumpRpm
        ) && !m.board.as_ref()?.fresh(now)
        {
            return None;
        }
        self.value(m)
    }

    pub fn value(self, m: &Metrics) -> Option<u32> {
        match self {
            Self::Cpu => m.cpu_pct,
            Self::Ram => m.ram_pct,
            Self::PrismeCpu => m.prisme_cpu_tenths,
            Self::PrismeRam => m.prisme_ram_mib,
            Self::Gpu => m.gpu_pct,
            Self::Temperature => m.gpu_temp_c,
            Self::Power => m.gpu_power_w,
            Self::Fans => m.gpu_fans.iter().copied().max(),
            Self::Vram => m.vram_pct,
            Self::GpuClock => m.gpu_clock_mhz,
            Self::MemoryClock => m.memory_clock_mhz,
            Self::MemoryLoad => m.memory_load_pct,
            Self::CpuTemperature => m.board.as_ref()?.cpu_temp_c,
            Self::CpuRpm => m.board.as_ref()?.rpm(Role::Cpu),
            Self::CaseRpm => m.board.as_ref()?.rpm(Role::Case),
            Self::PumpRpm => m.board.as_ref()?.rpm(Role::Pump),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Cpu => "Processeur",
            Self::Ram => "Mémoire",
            Self::PrismeCpu => "CPU de Prisme",
            Self::PrismeRam => "RAM de Prisme",
            Self::Gpu => "Carte graphique",
            Self::Temperature => "Température GPU",
            Self::Power => "Puissance GPU",
            Self::Fans => "Ventilateurs GPU",
            Self::Vram => "VRAM occupée",
            Self::GpuClock => "Fréquence GPU",
            Self::MemoryClock => "Fréquence VRAM",
            Self::MemoryLoad => "Activité VRAM",
            Self::CpuTemperature => "Température CPU",
            Self::CpuRpm => "Ventilateur CPU",
            Self::CaseRpm => "Boîtier · max.",
            Self::PumpRpm => "Pompe",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Temperature | Self::CpuTemperature => "°C",
            Self::CpuRpm | Self::CaseRpm | Self::PumpRpm => "RPM",
            Self::Power => "W",
            Self::GpuClock | Self::MemoryClock => "MHz",
            Self::PrismeRam => "MiB",
            _ => "%",
        }
    }

    pub fn scale(self) -> u32 {
        match self {
            Self::Power => 500,
            Self::GpuClock => 3500,
            Self::MemoryClock => 18000,
            Self::CpuRpm | Self::CaseRpm | Self::PumpRpm => 3000,
            Self::CpuTemperature => 120,
            Self::PrismeCpu => 1000,
            Self::PrismeRam => 256,
            _ => 100,
        }
    }

    pub fn max_limit(self) -> u32 {
        match self {
            Self::PrismeRam => 4096,
            Self::CpuRpm | Self::CaseRpm | Self::PumpRpm => 20000,
            Self::Power => 2000,
            Self::GpuClock => 10000,
            Self::MemoryClock => 40000,
            Self::Temperature | Self::CpuTemperature => 150,
            _ => self.scale(),
        }
    }

    pub fn divisor(self) -> u32 {
        if self == Self::PrismeCpu { 10 } else { 1 }
    }
}

#[derive(Default)]
struct Average {
    sum: u64,
    count: u32,
}

impl Average {
    fn add(&mut self, value: u32) {
        if self.count < u32::MAX {
            self.sum += u64::from(value);
            self.count += 1;
        }
    }

    fn rounded(&self) -> Option<u32> {
        let n = u64::from(self.count);
        (n > 0).then(|| ((self.sum + n / 2) / n) as u32)
    }
}

struct Minute {
    time: u64,
    sensors: [Average; Metric::ALL.len()],
}

#[derive(Default)]
pub struct History {
    minutes: VecDeque<Minute>,
}

impl History {
    pub fn push(&mut self, now_s: u64, m: &Metrics) {
        let now = now_s / 60;
        // Un recul de l’horloge invalide les minutes devenues futures.
        while self.minutes.back().is_some_and(|b| b.time > now) {
            self.minutes.pop_back();
        }
        while self
            .minutes
            .front()
            .is_some_and(|b| now - b.time >= DAY as u64)
        {
            self.minutes.pop_front();
        }
        let values = Metric::ALL.map(|metric| metric.live(m, now_s));
        if values.iter().all(Option::is_none) {
            return;
        }
        if self.minutes.back().is_none_or(|b| b.time != now) {
            self.minutes.push_back(Minute {
                time: now,
                sensors: Default::default(),
            });
        }
        let minute = self.minutes.back_mut().unwrap();
        for (sensor, value) in minute.sensors.iter_mut().zip(values) {
            if let Some(v) = value {
                sensor.add(v);
            }
        }
    }

    fn window(&self, now: u64, minutes: usize) -> impl Iterator<Item = &Minute> {
        let range = now.saturating_sub(minutes as u64 - 1)..=now;
        self.minutes.iter().filter(move |b| range.contains(&b.time))
    }

    pub fn series(&self, now_s: u64, minutes: usize, metric: Metric) -> Vec<Option<u32>> {
        let now = now_s / 60;
        let minutes = minutes.clamp(1, DAY);
        let mut points = vec![None; minutes];
        for b in self.window(now, minutes) {
            let age = (now - b.time) as usize;
            points[minutes - 1 - age] = b.sensors[metric as usize].rounded();
        }
        points
    }

    pub fn csv(&self, now_s: u64) -> String {
        let mut csv = String::from(concat!(
            "unix_s,cpu_pct,ram_pct,gpu_pct,gpu_temp_c,gpu_power_w,gpu_fan_max_pct,",
            "vram_pct,gpu_clock_mhz,memory_clock_mhz,memory_load_pct,",
            "cpu_temp_c,cpu_fan_rpm,case_fan_max_rpm,pump_rpm\n"
        ));
        for b in self.window(now_s / 60, DAY) {
            // Le CSV matériel existant conserve ses 14 colonnes de capteurs.
            let hardware = &b.sensors[..Metric::PrismeCpu as usize];
            if hardware.iter().all(|s| s.count == 0) {
                continue;
            }
            write!(csv, "{}", b.time * 60).unwrap();
            for sensor in hardware {
                csv.push(',');
                if let Some(value) = sensor.rounded() {
                    write!(csv, "{value}").unwrap();
                }
            }
            csv.push('\n');
        }
        csv
    }

    #[cfg(test)]
    pub fn len(&self, now_s: u64) -> usize {
        self.window(now_s / 60, DAY).count()
    }

    pub fn clear(&mut self) {
        self.minutes.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dashboard_process_metrics_are_distinct_from_machine_readings() {
        for name in ["PrismeCpu", "PrismeRam"] {
            let metric: Metric = serde_json::from_value(name.into()).unwrap();
            assert!(Metric::ALL.contains(&metric));
            assert_eq!(metric.live(&cpu(89), 60), None);
        }
        let mut history = History::default();
        let mut reading = cpu(89);
        reading.prisme_cpu_tenths = Some(14);
        reading.prisme_ram_mib = Some(17);
        history.push(60, &reading);
        reading.prisme_cpu_tenths = Some(12);
        reading.prisme_ram_mib = None;
        history.push(61, &reading);
        assert_eq!(history.series(120, 2, Metric::PrismeCpu), [Some(13), None]);
        assert_eq!(history.series(120, 2, Metric::PrismeRam), [Some(17), None]);
        assert_eq!(
            history.csv(120).lines().nth(1).unwrap().split(',').count(),
            15
        );
        assert_eq!(Metric::PrismeCpu.divisor(), 10);
        assert_eq!(Metric::PrismeRam.divisor(), 1);
        history.clear();
        reading.cpu_pct = None;
        history.push(120, &reading);
        assert_eq!(history.series(120, 1, Metric::PrismeCpu), [Some(12)]);
        assert_eq!(history.csv(120).lines().count(), 1);
    }

    fn cpu(n: u32) -> Metrics {
        Metrics {
            cpu_pct: Some(n),
            ..Metrics::default()
        }
    }

    #[test]
    fn board_metrics_preserve_units_valid_zeroes_and_time_gaps() {
        let input = br#"{"unix_s":59,"cpu_temp_c":60,"fans":[
            {"id":"one","role":"cpu","rpm":0},
            {"id":"two","role":"case","rpm":1430}
        ]}"#;
        let mut history = History::default();
        let sample = Metrics {
            board: crate::cooling::readings::decode(input, 60),
            ..Default::default()
        };
        history.push(60, &sample);
        history.push(120, &sample);
        assert_eq!(
            history.csv(120).lines().nth(1),
            Some("60,,,,,,,,,,,60,0,1430,")
        );
        assert_eq!(history.csv(120).lines().count(), 2);
    }

    #[test]
    fn rounds_each_sensor_separately_and_averages_fan_maxima() {
        let mut h = History::default();
        h.push(
            60,
            &Metrics {
                ram_pct: Some(67),
                gpu_pct: Some(0),
                gpu_temp_c: Some(53),
                gpu_power_w: Some(155),
                gpu_fans: vec![25, 105],
                ..cpu(10)
            },
        );
        h.push(
            119,
            &Metrics {
                gpu_fans: vec![55, 30],
                ..cpu(11)
            },
        );
        assert_eq!(h.series(119, 1, Metric::Fans), [Some(80)]);
        assert_eq!(
            h.csv(119).lines().nth(1),
            Some("60,11,67,0,53,155,80,,,,,,,,")
        );
    }

    #[test]
    fn new_gpu_readings_append_to_csv_and_allow_independent_gaps() {
        let mut h = History::default();
        h.push(
            60,
            &Metrics {
                vram_pct: Some(25),
                gpu_clock_mhz: Some(900),
                memory_clock_mhz: Some(7000),
                memory_load_pct: Some(0),
                ..Metrics::default()
            },
        );
        h.push(
            61,
            &Metrics {
                gpu_clock_mhz: Some(1100),
                ..Metrics::default()
            },
        );
        assert_eq!(
            h.csv(61),
            concat!(
                "unix_s,cpu_pct,ram_pct,gpu_pct,gpu_temp_c,gpu_power_w,gpu_fan_max_pct,",
                "vram_pct,gpu_clock_mhz,memory_clock_mhz,memory_load_pct,",
                "cpu_temp_c,cpu_fan_rpm,case_fan_max_rpm,pump_rpm\n",
                "60,,,,,,,25,1000,7000,0,,,,\n"
            )
        );
        assert_eq!(h.series(120, 2, Metric::GpuClock), [Some(1000), None]);
        assert_eq!(h.series(120, 2, Metric::MemoryClock), [Some(7000), None]);
        assert_eq!(h.series(120, 2, Metric::Vram), [Some(25), None]);
        assert_eq!(h.series(120, 2, Metric::MemoryLoad), [Some(0), None]);
    }

    #[test]
    fn empty_minutes_leave_gaps_and_missing_values_stay_blank() {
        let mut h = History::default();
        h.push(59, &cpu(0));
        h.push(60, &Metrics::default());
        h.push(120, &cpu(2));
        assert_eq!(
            h.series(120, 4, Metric::Cpu),
            [None, Some(0), None, Some(2)]
        );
        assert_eq!(h.series(120, 1, Metric::Fans), [None]);
        assert_eq!(h.len(120), 2);
        assert_eq!(
            h.csv(120).lines().skip(1).collect::<Vec<_>>(),
            ["0,0,,,,,,,,,,,,,", "120,2,,,,,,,,,,,,,"]
        );
        h.clear();
        assert_eq!(h.len(120), 0);
        assert_eq!(h.csv(120).lines().count(), 1);
    }

    #[test]
    fn twenty_four_hours_include_the_current_minute_and_expire_without_new_samples() {
        let mut h = History::default();
        for i in 0..=1440 {
            h.push(i * 60, &cpu(42));
        }
        assert_eq!(h.len(86400), 1440);
        assert_eq!(h.csv(86400).lines().nth(1), Some("60,42,,,,,,,,,,,,,"));
        assert_eq!(h.series(86400, usize::MAX, Metric::Cpu).len(), 1440);
        assert_eq!(h.series(86400, 0, Metric::Cpu), [Some(42)]);
        assert_eq!(h.len(172800), 0);
        assert_eq!(h.csv(172800).lines().count(), 1);
    }

    #[test]
    fn clock_rollback_hides_then_discards_future_samples() {
        let mut h = History::default();
        h.push(60, &cpu(5));
        h.push(180, &cpu(99));
        assert_eq!(h.len(120), 1);
        assert_eq!(h.csv(120).lines().count(), 2);
        h.push(120, &cpu(10));
        assert_eq!(h.series(180, 3, Metric::Cpu), [Some(5), Some(10), None]);
        h.push(u64::MAX, &cpu(7));
        assert_eq!(h.series(u64::MAX, 2, Metric::Cpu), [None, Some(7)]);
        assert_eq!(h.len(u64::MAX), 1);
    }
}
