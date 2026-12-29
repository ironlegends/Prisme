//! Un seul ventilateur explicitement attribué. Le catalogue ne confère aucun droit d’écriture.
use super::super::super::board::Monitor;
use super::super::{Board, Card, Reading, WriteError, gpu_result, raw_duty};
use super::{
    aqua::Aqua,
    lease::{Device, Result, Setting},
};
use crate::cooling::compatibility::control_kind;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    model: String,
    unit: String,
    channel: usize,
    pub minimum: u8,
    independent_fan: bool,
    monitor: Option<String>,
    radiator_for: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Driver {
    Board(Monitor),
    Nvidia,
    Aqua(u16),
}

pub(super) fn driver(model: &str, i: usize) -> Option<Driver> {
    match control_kind(model)? {
        "board" if i < 2 => Some(Driver::Board(match model {
            "ASRock Z690-C/ac" => Monitor::Nct6796dr,
            // LHM SuperIOHardware.cs, sorties de châssis 0 et 3 uniquement.
            "ASUS PROART B760-CREATOR D4"
            | "ASUS ROG MAXIMUS Z690 FORMULA"
            | "ASUS ROG MAXIMUS Z690 HERO"
            | "ASUS ROG MAXIMUS Z790 DARK HERO"
            | "ASUS ROG STRIX Z790-E GAMING WIFI II"
            | "ASUS TUF GAMING B760M-PLUS WIFI D4" => Monitor::Nct6798d,
            "ASUS ROG STRIX B760-I GAMING WIFI" | "ASUS ROG MAXIMUS Z690 EXTREME GLACIAL"
                if i == 0 =>
            {
                Monitor::Nct6798d
            }
            _ => return None,
        })),
        "gpu" if model.starts_with("NVIDIA ") && i < 2 => Some(Driver::Nvidia),
        "controller" if model == "Aqua Computer OCTO" && i < 8 => Some(Driver::Aqua(0xf011)),
        "controller" if model == "Aqua Computer QUADRO" && i < 4 => Some(Driver::Aqua(0xf00d)),
        _ => None,
    }
}

impl Driver {
    pub(super) fn manual(self, pct: u8) -> Setting {
        match self {
            Self::Board(_) => [0, raw_duty(pct), 0],
            Self::Nvidia => [1, pct, 0],
            Self::Aqua(_) => {
                let [hi, lo] = (u16::from(pct) * 100).to_be_bytes();
                [0, hi, lo]
            }
        }
    }
}
pub enum Channel {
    Case(Board, usize),
    Gpu(Card, usize),
    Usb(Aqua),
}
impl Binding {
    pub fn curve(&self, gpu: bool) -> usize {
        if self.radiator_for.is_some() {
            2
        } else if gpu {
            4
        } else {
            0
        }
    }
    fn route(&self) -> Result<Driver> {
        let driver =
            driver(&self.model, self.channel).ok_or("No reversible control for this channel")?;
        if let Some(aio) = &self.radiator_for
            && (!matches!(driver, Driver::Board(_)) || control_kind(aio) != Some("aio"))
        {
            return Err("Radiator needs an independent motherboard fan");
        }
        match (driver, self.monitor.as_deref()) {
            (Driver::Board(Monitor::Nct6798d), Some("NCT6798D@0290")) => Ok(driver),
            (Driver::Board(Monitor::Nct6798d), _) | (_, Some(_)) => {
                Err("Unexpected monitor binding")
            }
            _ => Ok(driver),
        }
    }
    pub fn open(&self) -> Result<Channel> {
        if !self.independent_fan
            || self.unit.trim().is_empty()
            || !(50..=100).contains(&self.minimum)
        {
            return Err("Missing fan approval or limits");
        }
        let i = self.channel;
        match self.route()? {
            Driver::Board(chip) => Board::open_bound(Some((&self.model, &self.unit, chip)))
                .map(|b| Channel::Case(b, i)),
            Driver::Nvidia => Card::bound(&self.model, &self.unit)
                .map(|c| Channel::Gpu(c, i))
                .ok_or("NVML identity or capability mismatch"),
            Driver::Aqua(pid) => Aqua::open(pid, &self.unit, i)
                .map(Channel::Usb)
                .ok_or("USB identity unavailable or ambiguous"),
        }
    }
}
impl Channel {
    pub fn feedback(&self) -> Result<(u8, u16)> {
        match self {
            Self::Case(b, i) => b.feedback(*i),
            Self::Gpu(c, i) => c.feedback(*i).ok_or("Missing NVML feedback"),
            Self::Usb(a) => a.feedback(),
        }
    }
}
impl Device for Channel {
    fn recheck(&self) -> Result<()> {
        match self {
            Self::Case(b, _) => b.recheck(),
            _ => Err("Unexpected driver"),
        }
    }
    fn manual(&self, pct: u8) -> Setting {
        match self {
            Self::Case(..) => [0, raw_duty(pct), 0],
            Self::Gpu(..) => Driver::Nvidia.manual(pct),
            Self::Usb(a) => a.manual(pct),
        }
    }
    fn read(&self) -> Result<Setting> {
        match self {
            Self::Case(b, i) => {
                let (mode, command) = b.command(*i)?;
                if !(Reading {
                    mode,
                    command,
                    ..Default::default()
                })
                .restorable(*i)
                {
                    return Err("Unknown board baseline");
                }
                Ok([mode, command, 0])
            }
            Self::Gpu(c, i) => c
                .channel_command(*i)
                .map(|p| [u8::from(p != 0), p, 0])
                .ok_or("Unknown GPU baseline"),
            Self::Usb(a) => a.read(),
        }
    }
    fn write(&self, expected: Setting, target: Setting, attempted: &mut bool) -> Result<()> {
        let result = match self {
            Self::Case(b, i) => {
                if target[0] != 0 {
                    *attempted = true;
                    return b.restore_one(
                        *i,
                        (target[0], target[1]),
                        (u16::from(expected[1]) * 100).div_ceil(255) as u8,
                    );
                }
                b.set(
                    *i,
                    Reading {
                        mode: expected[0],
                        command: expected[1],
                        ..Default::default()
                    },
                    target[1],
                    false,
                )
            }
            Self::Gpu(c, i) => {
                if self.read()? != expected {
                    return Err("GPU control changed");
                }
                gpu_result(c.request(*i, target[1], true))
            }
            Self::Usb(a) => return a.write(expected, target, attempted),
        };
        *attempted = !matches!(result, Err(WriteError::Refused(_)));
        result.map_err(WriteError::message)
    }
}

#[test]
fn kraken_radiator_requires_a_separate_mapped_output() {
    let mut b: Binding = serde_json::from_str(
        r#"{
        "model":"ASRock Z690-C/ac","unit":"19.01","minimum":50,"independent_fan":true,
        "channel":0,"radiator_for":"NZXT Kraken X3"
    }"#,
    )
    .unwrap();
    for name in [
        "NZXT Kraken X",
        "NZXT Kraken X3",
        "NZXT Kraken Z3",
        "NZXT Kraken Elite (2023)",
        "NZXT Kraken (2023)",
        "NZXT Kraken Elite v2",
    ] {
        b.radiator_for = Some(name.into());
        assert_eq!(b.route(), Ok(Driver::Board(Monitor::Nct6796dr)));
        assert_eq!(b.curve(false), 2);
    }
    b.radiator_for = Some("NZXT GRID+ V3".into());
    assert!(b.route().is_err());
    b.radiator_for = Some("NZXT Kraken X3".into());
    b.model = "NZXT Kraken X3".into();
    assert!(b.route().is_err());
    b.model = "NVIDIA GeForce RTX 3080".into();
    assert!(b.route().is_err());
}

#[test]
fn reject_boards_without_the_qualified_register_layout() {
    assert_eq!(driver("Gigabyte B550 AORUS MASTER", 0), None);
    assert_eq!(driver("ASRock 880GMH/USB3", 0), None);
    assert_eq!(
        driver("ASRock Z690-C/ac", 0),
        Some(Driver::Board(Monitor::Nct6796dr))
    );
    let mut binding = Binding {
        model: "ASUS ROG MAXIMUS Z690 EXTREME GLACIAL".into(),
        channel: 0,
        unit: "sim".into(),
        minimum: 50,
        independent_fan: true,
        monitor: None,
        radiator_for: None,
    };
    assert!(binding.route().is_err());
    binding.monitor = Some("NCT6798D@0290".into());
    assert_eq!(binding.route(), Ok(Driver::Board(Monitor::Nct6798d)));
    binding.channel = 1;
    assert!(binding.route().is_err());
}

#[test]
fn simulate_each_route_and_reject_unsupported_outputs_before_opening_a_driver() {
    use super::super::super::{Controller, preset};
    use super::{demand, lease::Lease};
    use std::cell::Cell;
    struct Sim(Driver, Cell<Setting>);
    impl Device for Sim {
        fn read(&self) -> Result<Setting> {
            Ok(self.1.get())
        }
        fn manual(&self, pct: u8) -> Setting {
            self.0.manual(pct)
        }
        fn write(&self, expected: Setting, target: Setting, attempted: &mut bool) -> Result<()> {
            assert_eq!(self.1.get(), expected);
            *attempted = true;
            self.1.set(target);
            Ok(())
        }
    }
    let mut counts = [0; 4];
    for row in include_str!("../../../../compatibility/models.txt")
        .lines()
        .filter(|s| !s.starts_with('#'))
    {
        let mut names = row.split('|');
        let kind = names.next().unwrap();
        let model = names.next().unwrap();
        let route = driver(model, 0);
        counts[match route {
            Some(Driver::Board(_)) => 0,
            Some(Driver::Nvidia) => 1,
            Some(Driver::Aqua(_)) => 2,
            None => 3,
        }] += 1;
        if let Some(entry) = route {
            let (before, hot, curve) = match entry {
                Driver::Board(_) => ([0x40, 91, 0], [0, 255, 0], 0),
                Driver::Nvidia => ([0; 3], [1, 100, 0], 4),
                Driver::Aqua(_) => ([2, 0x16, 0x29], [0, 0x27, 0x10], 0),
            };
            let sim = Sim(entry, Cell::new(before));
            let mut worker = Lease::new(&sim).unwrap();
            let mut guard = Lease::new(&sim).unwrap();
            let mut controller = Controller::new(preset(curve), 60., 40);
            for (temp, rpm) in [(40, 750), (40, 0), (80, 1500)] {
                let pct = demand(&mut controller, 55, temp, rpm);
                assert!((55..=100).contains(&pct));
                worker.set(pct, |msg| guard.receive(msg)).unwrap();
                assert_eq!(sim.1.get() == hot, temp >= 80 || rpm == 0);
            }
            guard.restore().unwrap();
            assert_eq!(sim.1.get(), before);
        }
        if kind == "board" {
            for alias in names {
                assert_eq!(driver(alias, 0), route)
            }
        }
        assert_eq!(driver(model, 8), None);
    }
    assert_eq!(counts, [9, 23, 2, 263]);
    for name in [
        "NZXT Kraken X3",
        "NVIDIA GeForce RTX 3080 Laptop",
        "AMD Radeon RX 7900 XT",
        "NZXT GRID+ V3",
        "Unknown",
    ] {
        assert_eq!(driver(name, 0), None);
    }
}
