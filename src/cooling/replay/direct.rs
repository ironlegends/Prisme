//! Six outputs on the qualified ASRock Z690-C/ac and RTX 3080.
//! Physical order differs from profile order. No identifiers come from the UI.
#[cfg(prisme_cooling)]
mod board;
#[cfg(prisme_live)]
mod profile;
#[cfg(prisme_live)]
pub(crate) use profile::{Profile, Routing, Source};
#[cfg(prisme_live)]
pub(crate) mod sweep;

#[cfg(prisme_cooling)]
pub(crate) mod run;
use super::{Controller, Curve, Direction, Sample};

// Normal control may stop only the second case group and the two GPU outputs.
const FLOOR: [u8; 6] = [35, 0, 30, 30, 0, 0];
const THRESHOLDS: [[u8; 2]; 6] = [[0, 0], [42, 36], [0, 0], [0, 0], [45, 36], [45, 36]];

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Frame {
    pub cpu: u8,
    pub gpu: u8,
    pub rpm: [u16; 6],
    pub duty: [u8; 6],
}

// Profile order. Nuvoton channels 0 and 3 are the two case groups, then radiator and pump.
pub(crate) const HEADERS: [usize; 4] = [0, 3, 1, 2];

struct Curves {
    #[cfg(prisme_live)]
    routing: Routing,
    channels: [Controller; 6],
    stalled: [u8; 6],
}

fn preset(i: usize) -> Curve {
    let case = &[[40, 35], [50, 45], [60, 55], [70, 70], [80, 100]];
    let aio = &[[40, 30], [50, 40], [60, 55], [70, 75], [80, 100]];
    let gpu = &[
        [30, 0],
        [40, 30],
        [50, 50],
        [60, 60],
        [65, 70],
        [70, 80],
        [75, 90],
        [80, 100],
    ];
    let (points, rise, fall): (&[[u8; 2]], _, _) = match i {
        0 | 1 => (case, 4, 10),
        2 | 3 => (aio, 3, 10),
        4 | 5 => (gpu, 3, 8),
        _ => unreachable!(),
    };
    let [start, stop] = THRESHOLDS[i].map(f64::from);
    let dir = |delay| Direction {
        band: 2,
        delay,
        step: 8.,
        ticks: 0,
    };
    Curve {
        points: points.iter().map(|p| p.map(f32::from)).collect(),
        up: dir(rise),
        down: dir(fall),
        start,
        stop,
        ignore_limits: true,
        lpc: i < 4,
    }
}

impl Frame {
    fn temperature(&self, i: usize) -> u8 {
        if i < 4 { self.cpu } else { self.gpu }
    }
}

impl Curves {
    fn new(s: Frame) -> Self {
        Self {
            channels: std::array::from_fn(|i| {
                Controller::new(preset(i), s.duty[i].into(), s.temperature(i))
            }),
            #[cfg(prisme_live)]
            routing: Routing::default(),
            stalled: [0; 6],
        }
    }
    fn tick(&mut self, s: Frame) -> [u8; 6] {
        std::array::from_fn(|i| {
            #[cfg(prisme_live)]
            let temperature_c = self.routing.input(i, s);
            #[cfg(not(prisme_live))]
            let temperature_c = s.temperature(i);
            let pct = self.channels[i].advance(&Sample {
                at_ms: 0,
                temperature_c,
                rpm: s.rpm[i].into(),
            });
            #[cfg(prisme_live)]
            let pct = if let Some(manual) = self.routing.manual[i]
                && temperature_c < 80
            {
                let c = &mut self.channels[i];
                let duty = f64::from(manual);
                c.output = if s.rpm[i] == 0 {
                    duty.max(c.curve.start)
                } else {
                    duty
                };
                c.output
            } else {
                pct
            };
            let floor = FLOOR[i];
            let pct = (pct.round() as u8).max(floor);
            // A stopped group gets four seconds to respond to the start pulse.
            // A failed fan on an always-on channel gets full duty immediately.
            let pct = if pct < THRESHOLDS[i][1] { 0 } else { pct };
            if s.rpm[i] > 0 || pct == 0 {
                self.stalled[i] = 0;
            } else {
                self.stalled[i] = self.stalled[i].saturating_add(1);
                if floor > 0 || self.stalled[i] > 4 {
                    return 100;
                }
            }
            pct
        })
    }
}

#[cfg(test)]
fn idle() -> Frame {
    Frame {
        cpu: 40,
        gpu: 30,
        rpm: [735, 0, 860, 1600, 0, 0],
        duty: [35, 0, 30, 30, 0, 0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(prisme_live)]
    #[test]
    fn edited_curve_applies_on_the_next_tick_without_resetting_other_groups() {
        let s = idle();
        let mut c = Curves::new(s);
        let mut p = Profile::default();
        p.0[0][0][1] = 41.;
        c.configure(&p, c.routing, s);
        assert_eq!(c.tick(s), [41, 42, 30, 30, 0, 0]);
        let mut heat = s;
        heat.cpu = 80;
        heat.gpu = 80;
        assert_eq!(c.tick(heat), [100; 6]);
    }
    #[cfg(prisme_live)]
    #[test]
    fn updated_aio_obeys_the_ramp_and_does_not_undo_gpu_hysteresis() {
        let mut s = idle();
        let mut c = Curves::new(s);
        s.gpu = 55;
        let _ = c.tick(s);
        let _ = c.tick(s);
        let mut p = Profile::default();
        p.0[1][0][1] = 40.;
        c.configure(&p, c.routing, s);
        assert_eq!(c.tick(s), [35, 0, 38, 38, 45, 45]);
        c.configure(&p, c.routing, s);
        assert_eq!(c.tick(s)[3], 40);
    }
    #[test]
    fn slow_start_has_time_to_spin_then_a_blocked_group_gets_full_output() {
        let mut s = idle();
        s.cpu = 60;
        s.gpu = 58;
        s.duty = [55, 55, 55, 55, 58, 58];
        let mut c = Curves::new(s);
        for _ in 0..4 {
            assert_eq!(c.tick(s), [55, 55, 55, 55, 58, 58]);
        }
        assert_eq!(c.tick(s), [55, 100, 55, 55, 100, 100]);
        s.rpm[1] = 700;
        s.rpm[4] = 850;
        assert_eq!(c.tick(s), [55, 55, 55, 55, 58, 100]);
    }
    #[test]
    fn automatic_start_values_never_escape_the_valid_duty_ranges() {
        for level in 0..=100 {
            let mut s = idle();
            s.duty = [level; 6];
            let mut c = Curves::new(s);
            for i in 0u16..55 {
                s.cpu = 28 + (i * 13 % 62) as u8;
                s.gpu = 29 + (i * 3 % 60) as u8;
                let d = c.tick(s);
                assert!(d[0] >= 35 && d[2] >= 30 && d[3] >= 30);
                for j in [1, 4, 5] {
                    assert!(d[j] == 0 || (36..=100).contains(&d[j]), "{d:?}");
                }
            }
        }
    }
    #[test]
    fn six_distinct_curves_keep_aio_running_and_handle_edges() {
        assert_eq!(HEADERS, [0, 3, 1, 2]);
        let mut s = idle();
        let mut c = Curves::new(s);
        for _ in 0..14 {
            assert_eq!(c.tick(s), [35, 0, 30, 30, 0, 0]);
        }
        s.cpu = 80;
        assert_eq!(c.tick(s), [100, 100, 100, 100, 0, 0]);
        s.gpu = 80;
        assert_eq!(c.tick(s), [100; 6]);
    }
    #[test]
    fn independent_start_thresholds_and_delays() {
        let mut s = idle();
        let mut c = Curves::new(s);
        s.cpu = 60;
        s.gpu = 54;
        for _ in 0..2 {
            assert_eq!(c.tick(s), [35, 0, 30, 30, 0, 0]);
        }
        let next = c.tick(s);
        assert_eq!(&next[1..], &[0, 38, 38, 45, 45]);
        assert_eq!(c.tick(s)[1], 42);
    }
    #[cfg(prisme_live)]
    #[test]
    fn routing_sources_are_independent_and_cannot_mask_heat_or_a_stall() {
        let mut f = idle();
        let mut c = Curves::new(f);
        let p = Profile::default();
        let mut r = Routing {
            source: [Source::Max, Source::Gpu, Source::Cpu],
            ..Default::default()
        };
        r.manual[2] = Some(45);
        r.manual[4] = Some(50);
        r.curve[1] = 2;
        f.gpu = 60;
        c.configure(&p, r, f);
        let target = c.tick(f);
        assert_eq!(target[0], 43);
        assert_eq!(target[2], 45);
        assert_eq!(target[4], 50);
        assert_eq!(c.channels[1].curve.points, p.0[2]);
        f.cpu = 80;
        assert_eq!(&c.tick(f)[..4], &[100; 4]);
        f.cpu = 39;
        f.gpu = 80;
        assert_eq!(&c.tick(f)[4..], &[100; 2]);
        f.gpu = 30;
        f.rpm[2] = 0;
        assert_eq!(c.tick(f)[2], 100);
    }
    #[cfg(prisme_live)]
    #[test]
    fn routing_rejects_invalid_overrides_and_keeps_the_three_curves_intact() {
        let dir = std::env::temp_dir().join(format!("prisme-routing-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut p = Profile::default();
        p.0[0][1] = [51., 47.];
        p.save(&dir).unwrap();
        let mut r = Routing::read(&dir).unwrap();
        assert_eq!(r, Routing::default());
        r.source[0] = Source::Gpu;
        r.curve[3] = 0;
        r.save(&dir).unwrap();
        let saved = r;
        r.manual[3] = Some(0);
        assert!(r.save(&dir).is_err());
        r = saved;
        r.curve[1] = 3;
        assert!(r.save(&dir).is_err());
        assert_eq!(saved, Routing::read(&dir).unwrap());
        assert_eq!(p, Profile::read(&dir).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn pump_and_radiator_never_take_an_idle_stop() {
        let mut s = idle();
        s.duty = [0; 6];
        let mut c = Curves::new(s);
        let powers = c.tick(s);
        assert_eq!(powers, [35, 0, 30, 30, 0, 0]);
        s.rpm[2] = 0;
        assert_eq!(c.tick(s)[2], 100);
    }
}
