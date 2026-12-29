//! One physical channel at a time. Samples arrive once per control cycle.
//! The pump, radiator and continuously running case header never enter the stop search.
use super::{FLOOR, Frame};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Table {
    pub points: Vec<[u16; 2]>,
    pub stop: Option<u8>,
    pub start: Option<u8>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) enum Failure {
    Heat,
    Rotation,
    Unstable,
    Cancelled,
    Save,
    Sensor,
}

#[derive(Default)]
pub(crate) struct Scan {
    pub index: usize,
    pub table: Table,
    pct: u8,
    samples: [u16; 3],
    waited: u8,
    ticks: u16,
}

impl Scan {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            pct: 100,
            ..Self::default()
        }
    }
    pub fn ready(s: Frame) -> Result<(), Failure> {
        if s.cpu >= 70 || s.gpu >= 60 {
            return Err(Failure::Heat);
        }
        if [0, 2, 3].iter().any(|&i| s.rpm[i] == 0) {
            return Err(Failure::Rotation);
        }
        Ok(())
    }

    // None completes the scan. Every setpoint is acknowledged by Hardware::drive.
    pub fn step(&mut self, s: Frame) -> Result<Option<u8>, Failure> {
        Self::ready(s)?;
        let i = self.index;
        let pct = self.pct;
        self.ticks += 1;
        if self.ticks > 300 || self.waited >= 14 {
            return Err(Failure::Unstable);
        }
        if self.ticks == 1 {
            return Ok(Some(pct));
        }
        let floor = if i >= 4 { 30 } else { FLOOR[i] };
        let fine = FLOOR[i] == 0 && pct <= 50;
        let Some(rpm) = self.settled(s, floor, fine) else {
            return Ok(Some(self.pct));
        };
        self.waited = 0;
        if self.table.stop.is_some() {
            if rpm > 0 {
                self.table.start = Some(pct);
                return Ok(None);
            }
            if pct == 100 {
                return Err(Failure::Rotation);
            }
        } else {
            self.table.points.insert(0, [u16::from(pct), rpm]);
            if rpm == 0 {
                if pct >= 60 || FLOOR[i] != 0 {
                    return Err(Failure::Rotation);
                }
                self.table.stop = Some(pct);
            } else if pct == floor {
                // The card's automatic policy is not a 0% manual setting.
                return Ok(None);
            }
        }
        self.pct = if self.table.stop.is_some() {
            (pct + 2).min(100)
        } else {
            pct.saturating_sub(if fine { 2 } else { 10 }).max(floor)
        };
        Ok(Some(self.pct))
    }

    fn settled(&mut self, s: Frame, floor: u8, fine: bool) -> Option<u16> {
        let i = self.index;
        let pct = self.pct;
        self.samples.rotate_left(1);
        self.samples[2] = s.rpm[i];
        self.waited += 1;
        let mut sorted = self.samples;
        sorted.sort_unstable();
        let [lo, rpm, hi] = sorted;
        // Let the rotor settle. A single zero or a short coast never counts as a stop.
        // NVML reports the output, not the acknowledged target. Below the
        // start speed both the output and all three RPM samples can be zero.
        let gpu_idle = i >= 4 && pct <= 50 && hi == 0 && s.duty[i] == 0 && self.waited >= 8;
        let off_target = s.duty[i].abs_diff(pct) > 3 && !gpu_idle;
        if self.waited < 5 || (i < 4 && off_target) {
            return None;
        }
        let pulsing = lo == 0 && hi != 0;
        if !off_target && hi - lo <= (rpm / 25).max(24) && !pulsing {
            return Some(rpm);
        }
        // A rotor can pulse at the stall boundary, including on the GPU.
        // Skip the ambiguous point, never use it as a stop or a restart.
        let rising = self.table.stop.is_some();
        if fine && self.waited >= 8 && (rising || (pulsing && pct >= floor + 2)) {
            self.pct = if rising { pct + 2 } else { pct - 2 };
            self.waited = 0;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::idle;

    fn simulate(i: usize, mut sample: impl FnMut(u8, usize, bool) -> (u8, u16)) -> Table {
        let mut frame = idle();
        let mut scan = Scan::new(i);
        for tick in 0..300 {
            let Some(pct) = scan.step(frame).unwrap() else {
                return scan.table;
            };
            assert!(([35, 0, 30, 30, 30, 30][i]..=100).contains(&pct));
            (frame.duty[i], frame.rpm[i]) = sample(pct, tick, scan.table.stop.is_some());
        }
        panic!("unbounded sweep");
    }

    #[test]
    fn sweep_measures_separate_stop_and_restart_without_stopping_protected_fans() {
        for i in 0..6 {
            let mut spinning = idle().rpm[i] > 0;
            let m = simulate(i, |pct, _, _| {
                spinning = matches!(i, 0 | 2 | 3) || pct >= if spinning { 36 } else { 44 };
                (pct, if spinning { u16::from(pct) * 20 } else { 0 })
            });
            assert_eq!(m.points.last(), Some(&[100, 2000]));
            assert!(m.points.windows(2).all(|p| p[0][0] < p[1][0]));
            assert_eq!(m.points.iter().find(|p| p[0] == 50), Some(&[50, 1000]));
            assert_eq!(m.stop, matches!(i, 1 | 4 | 5).then_some(34));
            assert_eq!(m.start, matches!(i, 1 | 4 | 5).then_some(44));
        }
    }

    #[test]
    fn a_pulsing_case_fan_is_neither_stopped_nor_restarted() {
        let m = simulate(1, |pct, tick, _| {
            let rpm = match pct {
                0..=24 => 0,
                26..=28 if tick % 2 == 0 => 0,
                _ => u16::from(pct) * 12,
            };
            (pct, rpm)
        });
        assert_eq!((m.stop, m.start), (Some(24), Some(30)));
        assert!(m.points.iter().all(|[p, _]| !(26..=28).contains(p)));
    }

    #[test]
    fn a_stopped_gpu_reports_zero_output_while_its_manual_target_is_acknowledged() {
        let mut spinning = false;
        let m = simulate(5, |pct, _, _| {
            spinning = pct >= if spinning { 34 } else { 42 };
            if spinning {
                (pct, u16::from(pct) * 25)
            } else {
                (0, 0)
            }
        });
        assert_eq!((m.stop, m.start), (Some(32), Some(42)));
    }

    #[test]
    fn gpu_startup_pulses_and_output_lag_cannot_become_thresholds() {
        for i in [4, 5] {
            let m = simulate(i, |pct, tick, rising| {
                let duty = match pct {
                    0..=32 => 0,
                    34..=38 if tick % 2 == 0 => 0,
                    34..=38 => 28,
                    40 if rising => 22,
                    _ => pct,
                };
                (duty, u16::from(duty) * 30)
            });
            assert_eq!((m.stop, m.start), (Some(32), Some(42)));
            assert!(m.points.iter().all(|[p, _]| !(34..=38).contains(p)));
        }
    }

    #[test]
    fn sweep_cannot_invent_a_gpu_stop_outside_the_manual_range() {
        let m = simulate(4, |pct, _, _| (pct, u16::from(pct) * 20));
        assert_eq!((m.start, m.stop), (None, None));
        assert_eq!(m.points.first(), Some(&[30, 600]));
    }

    #[test]
    fn sweep_aborts_on_heat_stall_or_unstable_readings() {
        let mut s = idle();
        s.gpu = 80;
        assert!(Scan::new(1).step(s).is_err());
        s = idle();
        s.rpm[3] = 0;
        assert!(Scan::new(2).step(s).is_err());
        s = idle();
        let mut scan = Scan::new(0);
        assert!((0..25).any(|j| {
            s.rpm[0] = if j % 2 == 0 { 600 } else { 1100 };
            scan.step(s).is_err()
        }));
    }
}
