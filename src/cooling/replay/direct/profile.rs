//! The user file contains points only. Sensors, outputs, start/stop behaviour
//! and thermal limits remain part of the qualified controller.
use super::{Curves, Frame, preset};
use std::path::Path;

const FILE: &str = "courbes-actives-v1.json";
type Points = Vec<[f32; 2]>;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Profile(pub [Points; 3]);

impl Default for Profile {
    fn default() -> Self {
        Self([0, 2, 4].map(|i| preset(i).points))
    }
}

impl Profile {
    pub fn bounds(&self, group: usize, i: usize) -> [[f32; 2]; 2] {
        let points = &self.0[group];
        if i + 1 == points.len() {
            return [[80., 100.]; 2];
        }
        let min = if i == 0 {
            [20., [35., 30., 0.][group]]
        } else {
            [points[i - 1][0] + 1., points[i - 1][1]]
        };
        [min, [points[i + 1][0] - 1., points[i + 1][1]]]
    }
    pub fn valid(&self) -> bool {
        self.0.iter().enumerate().all(|(g, points)| {
            points.len() == [5, 5, 8][g]
                && points.iter().enumerate().all(|(i, p)| {
                    let [lo, hi] = self.bounds(g, i);
                    (0..2).all(|k| p[k].fract() == 0. && (lo[k]..=hi[k]).contains(&p[k]))
                })
        })
    }
    pub fn read(dir: &Path) -> Result<Self, ()> {
        let Some(raw) = crate::local_file::read_optional(&dir.join(FILE), ".json", 2048)? else {
            return Ok(Self::default());
        };
        let next: Self = serde_json::from_slice(&raw).map_err(|_| ())?;
        next.valid().then_some(next).ok_or(())
    }
    pub fn save(&self, dir: &Path) -> Result<(), ()> {
        if !self.valid() {
            return Err(());
        }
        let raw = serde_json::to_vec(self).map_err(|_| ())?;
        crate::studio::safe_write(dir, FILE, &raw).map_err(|_| ())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Source {
    Cpu,
    Gpu,
    Max,
}

impl Source {
    pub fn temperature(self, s: Frame) -> u8 {
        match self {
            Self::Cpu => s.cpu,
            Self::Gpu => s.gpu,
            Self::Max => s.cpu.max(s.gpu),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Routing {
    pub source: [Source; 3],
    pub curve: [usize; 6],
    pub manual: [Option<u8>; 6],
    pub limits: [Option<[u8; 2]>; 6],
}

impl Default for Routing {
    fn default() -> Self {
        Self {
            source: [Source::Cpu, Source::Cpu, Source::Gpu],
            curve: [0, 0, 1, 1, 2, 2],
            manual: [None; 6],
            limits: [None; 6],
        }
    }
}
impl Routing {
    const FILE: &'static str = "pilotage-v1.json";
    pub const MIN: [u8; 6] = [35, 36, 30, 30, 36, 36];
    pub fn thresholds(&self, i: usize) -> [u8; 2] {
        self.limits[i].unwrap_or(super::THRESHOLDS[i])
    }
    fn valid(&self) -> bool {
        (0..6).all(|i| {
            self.curve[i] < 3
                && self.manual[i].is_none_or(|v| (Self::MIN[i]..=100).contains(&v))
                && self.limits[i].is_none_or(|[start, stop]| {
                    super::FLOOR[i] == 0 && (36..=start).contains(&stop) && start <= 100
                })
        })
    }
    pub fn read(dir: &Path) -> Result<Self, ()> {
        let Some(raw) = crate::local_file::read_optional(&dir.join(Self::FILE), ".json", 1024)?
        else {
            return Ok(Self::default());
        };
        let r: Self = serde_json::from_slice(&raw).map_err(|_| ())?;
        r.valid().then_some(r).ok_or(())
    }
    pub fn save(&self, dir: &Path) -> Result<(), ()> {
        if !self.valid() {
            return Err(());
        }
        crate::studio::safe_write(dir, Self::FILE, &serde_json::to_vec(self).map_err(|_| ())?)
            .map_err(|_| ())
    }
    pub fn input(&self, i: usize, s: Frame) -> u8 {
        let native = s.temperature(i);
        // Even an alternate source or a manual setting cannot hide native overtemperature.
        if native >= 80 {
            native
        } else {
            self.source[self.curve[i]].temperature(s)
        }
    }
}

impl Curves {
    pub(super) fn configure(&mut self, p: &Profile, next: Routing, s: Frame) {
        let old = std::mem::replace(&mut self.routing, next);
        for (i, c) in self.channels.iter_mut().enumerate() {
            let g = next.curve[i];
            let points = &p.0[g];
            if &c.curve.points == points
                && old.curve[i] == g
                && old.source[g] == next.source[g]
                && old.manual[i] == next.manual[i]
                && old.limits[i] == next.limits[i]
            {
                continue;
            }
            c.curve.points.clone_from(points);
            [c.curve.start, c.curve.stop] = next.thresholds(i).map(f64::from);
            // Update only affected controllers. Keep their normal ramp and start pulse.
            c.anchor = next.input(i, s);
            c.target = c.curve.duty(c.anchor);
            c.ramp = if c.output == 0. {
                c.curve.stop
            } else {
                c.output
            };
            c.curve.up.ticks = 0;
            c.curve.down.ticks = 0;
            c.kick_left = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn active_points_survive_reopening_and_invalid_edits_leave_the_file_intact() {
        let dir = std::env::temp_dir().join(format!("prisme-live-curves-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut original = Profile::read(&dir).unwrap();
        assert_eq!(original, Profile::default());
        original.0[0][1] = [49., 42.];
        original.0[1][1] = [51., 39.];
        original.0[2][2] = [53., 55.];
        original.save(&dir).unwrap();
        for (group, index, value) in [
            (0, 0, [40., 34.]),
            (1, 0, [40., 29.]),
            (2, 2, [60., 55.]),
            (0, 1, [47., 65.]),
            (1, 1, [45.5, 45.]),
            (2, 7, [81., 100.]),
            (2, 7, [80., 99.]),
        ] {
            let mut bad = original.clone();
            bad.0[group][index] = value;
            assert!(bad.save(&dir).is_err());
            assert_eq!(Profile::read(&dir), Ok(original.clone()));
        }
        let path = dir.join(FILE);
        fs::write(&path, b"[[[30,0]],[],[]]").unwrap();
        assert!(Profile::read(&dir).is_err());
        fs::write(&path, [b' '; 2049]).unwrap();
        assert!(Profile::read(&dir).is_err());
        Profile::default().save(&dir).unwrap();
        assert_eq!(Profile::read(&dir), Ok(Profile::default()));
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
