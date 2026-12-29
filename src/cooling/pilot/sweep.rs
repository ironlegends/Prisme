//! Case-fan calibration through the same unshipped supervisor contract.
use super::*;

pub type Row = (i32, i32, bool);
#[derive(Debug)]
pub struct Report {
    pub stall: Option<[u8; 2]>,
    pub start: Option<[u8; 2]>,
    pub rows: Vec<Row>,
}

pub trait CalibrationBackend: Backend<1> {
    // A bounded, cancellable wait. Does not manufacture a fresh timestamp.
    fn tick(&mut self, deadline: Instant) -> bool;
}

impl<B: CalibrationBackend> Pilot<B, 1> {
    pub fn calibrate(&mut self) -> Result<Report, Fault> {
        self.reserve(Purpose::CaseCalibration, Duration::from_secs(4))?;
        let result = self.sweep();
        self.stop()?; // A report is not publishable until Auto was read back.
        result
    }

    fn sweep(&mut self) -> Result<Report, Fault> {
        let grant = self.trial.as_ref().unwrap().grant;
        let [min, max] = grant.bounds;
        let (floor, ceiling) = (min.max(30), max.min(80));
        if max > 100 || floor >= ceiling {
            return Err(Fault::Interlock);
        }
        let mut rows = Vec::<Row>::new();
        let mut duty = ceiling;
        let stall = loop {
            let rpm = self.plateau(duty)?;
            let stopped = rpm == 0;
            if stopped {
                let last = rows.last().ok_or(Fault::Feedback)?;
                break [duty, last.0 as u8];
            }
            rows.push((i32::from(duty), i32::from(rpm), false));
            if duty == floor {
                rows.reverse();
                for row in &mut rows {
                    row.2 = true;
                }
                return Ok(Report {
                    stall: None,
                    start: None,
                    rows,
                });
            }
            duty = duty.saturating_sub(10).max(floor);
        };

        // Rise from a measured stop. Descending sustainable points do not
        // imply that the fan can start at the same setpoint.
        let mut lower = stall[0];
        while lower < ceiling {
            let upper = (lower + 10).min(ceiling);
            let rpm = self.plateau(upper)?;
            if rpm >= 200 {
                for row in &mut rows {
                    row.2 = row.0 < i32::from(upper);
                }
                rows.retain(|r| r.0 != i32::from(upper));
                rows.push((i32::from(upper), i32::from(rpm), false));
                rows.sort_unstable_by_key(|r| r.0);
                return Ok(Report {
                    stall: Some(stall),
                    start: Some([lower, upper]),
                    rows,
                });
            }
            lower = upper;
        }
        Err(Fault::Feedback)
    }

    fn plateau(&mut self, duty: u8) -> Result<u16, Fault> {
        let run = self.trial.as_ref().unwrap();
        let (end, before) = (run.end, run.before);
        let expected = if before.is_none() {
            Mode::Auto
        } else {
            Mode::Manual
        };
        let (initial, valid) = self.observe([expected], 0)?;
        let thermal = before.unwrap_or(initial).thermal.1;
        if initial.thermal.1 > thermal + 4 {
            return Err(Fault::Feedback);
        }
        let issued = self.issue(duty, initial, valid)?;
        let settled = issued + Duration::from_millis(120);
        let limit = end.min(issued + Duration::from_millis(650));
        let mut last = issued;
        let mut stable = None::<(Instant, u16, u8)>;
        for _ in 0..16 {
            if self.back.now() >= limit {
                break;
            }
            if !self.back.tick(limit) {
                return Err(Fault::Cancelled);
            }
            let (f, _) = self.observe([Mode::Manual], 0)?;
            if f.thermal.1 > thermal + 4 {
                return Err(Fault::Feedback);
            }
            if self.back.now() >= limit {
                break;
            }
            let (stamp, [rpm]) = f.tach;
            if stamp <= settled || stamp <= last {
                continue;
            }
            last = stamp;
            if (1..200).contains(&rpm) {
                stable = None;
                continue;
            }
            let (since, reference, count) = stable
                .filter(|(_, base, _)| base.abs_diff(rpm) <= 25)
                .unwrap_or((stamp, rpm, 0));
            if count >= 2 && stamp.duration_since(since) >= Duration::from_millis(80) {
                return Ok(rpm);
            }
            stable = Some((since, reference, count + 1));
        }
        Err(if self.back.now() >= end {
            Fault::Expired
        } else {
            Fault::Feedback
        })
    }
}
