//! Modèle d’essai local. Une transition dure de 1 à 120 secondes, par pas de 1 s.
use super::*;
use crate::cooling::calibration::Calibration;
use crate::monitor::Metrics;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::VecDeque};

#[derive(Clone, Copy)]
pub(in crate::ui::instruments) struct Sample<'a> {
    pub metrics: &'a Metrics,
    pub now: u64,
    pub history: &'a VecDeque<Metrics>,
    pub last: u64,
}

pub(in crate::ui::instruments) type Live<'a> = Option<Sample<'a>>;

impl<'a> Sample<'a> {
    fn older(self, age: usize) -> Live<'a> {
        let latest = self.history.back()?;
        if self.last == 0
            || latest.sampled_at != Some(self.last)
            || !std::ptr::eq(latest, self.metrics)
            || self.now.checked_sub(self.last)? > SENSOR_HISTORY_GAP_S
        {
            return None;
        }
        // La capture reste fraîche à l’affichage; sa source est évaluée à la capture.
        let i = (self.history.len() - 1).checked_sub(age)?;
        let metrics = self.history.get(i)?;
        let now = metrics.sampled_at?;
        // L’index compte des relevés, mais chaque intervalle consommé doit être valide.
        if age > 0 {
            let later = self.history.get(i + 1)?.sampled_at?;
            if now == 0
                || later > self.last
                || !(1..=SENSOR_HISTORY_GAP_S).contains(&later.checked_sub(now)?)
            {
                return None;
            }
        }
        Some(Self {
            metrics,
            now,
            ..self
        })
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Source {
    #[default]
    Fixed,
    Cpu,
    Gpu,
    Hottest,
    Average,
    Coolest,
    Sum,
    Difference,
}

impl Source {
    pub(super) fn temperature(self, fixed: i32, live: Live<'_>) -> Option<i32> {
        let cpu = || fresh_board(live)?.cpu_temp_c;
        let gpu = || live?.metrics.gpu_temp_c.filter(|&v| v <= 150);
        let value = match self {
            Self::Fixed => return Some(fixed),
            Self::Cpu => cpu()?,
            Self::Gpu => gpu()?,
            Self::Hottest => cpu()?.max(gpu()?),
            Self::Average => (cpu()? + gpu()?).div_ceil(2),
            Self::Coolest => cpu()?.min(gpu()?),
            Self::Sum => cpu()? + gpu()?,
            Self::Difference => return Some(cpu()? as i32 - gpu()? as i32),
        };
        Some(value as i32)
    }

    // Un relevé par pas simulé, même si les captures sont espacées de 1 à 3 s.
    fn samples(
        self,
        fixed: i32,
        live: Live<'_>,
        cfg: Program,
        response: Response,
    ) -> Option<Vec<i32>> {
        let seconds = response.seconds;
        let mut values = Vec::with_capacity(seconds as usize);
        let mut history = VecDeque::new();
        let mut total = 0;
        let (start, target) = if cfg.wave == Wave::History && self != Self::Fixed {
            (2 - cfg.window, None)
        } else {
            (1, Some(self.temperature(fixed, live)?))
        };
        for second in start..=seconds {
            let raw = match target {
                Some(temp) => cfg.input(response.previous, temp, second, seconds),
                None => self.temperature(fixed, live?.older((seconds - second) as usize))?,
            };
            history.push_back(raw);
            total += raw;
            if history.len() > cfg.window as usize {
                total -= history.pop_front()?;
            }
            if second > 0 {
                let avg = (total as f64 / history.len() as f64).round() as i32;
                values.push(shifted(avg, cfg.offset, cfg.proportional));
            }
        }
        Some(values)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Mix {
    #[default]
    Single,
    Max,
    Min,
    Mean,
    Follow,
    Sum,
    Difference,
}

impl Mix {
    pub(super) fn dual(self) -> bool {
        !matches!(self, Self::Single | Self::Follow)
    }
    fn combine(self, values: &[i32]) -> Option<i32> {
        let (&first, rest) = values.split_first()?;
        let count = values.len() as i32;
        Some(match self {
            Self::Max => *values.iter().max()?,
            Self::Min => *values.iter().min()?,
            Self::Mean => (values.iter().sum::<i32>() + count / 2) / count,
            Self::Sum => values.iter().sum::<i32>().min(100),
            Self::Difference => (first - rest.iter().sum::<i32>()).max(0),
            _ => first,
        })
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum CurveRef {
    Imported(usize),
    Local(usize),
}

struct Graph<'a> {
    points: Cow<'a, [[f32; 2]]>,
    rpm: bool,
}

impl CurveRef {
    pub(super) fn usable(self, data: &Cooling, book: &local::Catalog) -> bool {
        self.graph(data, book).is_some()
    }

    fn graph<'a>(self, data: &'a Cooling, book: &'a local::Catalog) -> Option<Graph<'a>> {
        let (points, rpm) = match self {
            Self::Imported(id) => {
                let cfg = &data.settings[ROOT]["FanCurves"][id];
                // A composite is not a graph leaf, even if its payload also contains points.
                // Reject dependencies here; never traverse imported Mix/Sync references.
                if cooling::graph_has_dependencies(cfg) {
                    return None;
                }
                match data.curves.get(id)?.points.as_slice() {
                    [] => (Cow::Owned(cooling::rpm_points(cfg)?), true),
                    points => (Cow::Borrowed(points), false),
                }
            }
            Self::Local(id) => (Cow::Borrowed(book.get(id)?), false),
        };
        let maximum = if rpm { 30_000. } else { 100. };
        (points.len() >= 2
            && points.windows(2).all(|w| w[0][0] < w[1][0])
            && points.iter().all(|[temp, speed]| {
                (-273.0..=1000.0).contains(temp) && (0.0..=maximum).contains(speed)
            }))
        .then_some(Graph { points, rpm })
    }
}

impl Graph<'_> {
    fn sample(
        &self,
        temp: i32,
        cfg: Program,
        calibration: Option<&Calibration>,
    ) -> Option<(i32, bool)> {
        let points = self.points.as_ref();
        let temp = temp as f32;
        let value = match points.partition_point(|p| p[0] < temp) {
            0 => points[0][1],
            i if i == points.len() => points[i - 1][1],
            i => {
                let [x, y] = points[i - 1];
                let [a, b] = points[i];
                y + (b - y) * ((temp - x) / (a - x))
            }
        };
        let at_limit = temp <= points.first()?[0] || temp >= points.last()?[0];
        let speed = if self.rpm {
            calibration?.duty(value.round() as i32)?
        } else if cfg.rpm {
            let rpm =
                cfg.low_rpm + (value * (cfg.high_rpm - cfg.low_rpm) as f32 / 100.).round() as i32;
            calibration?.duty(rpm)?
        } else {
            value.round() as i32
        };
        Some((speed, at_limit))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Response {
    pub up: i32,
    pub down: i32,
    pub rise: i32,
    pub fall: i32,
    pub ignore_limits: bool,
    pub previous: i32,
    pub seconds: i32,
}

impl Default for Response {
    fn default() -> Self {
        Self {
            up: 0,
            down: 0,
            rise: 0,
            fall: 0,
            ignore_limits: false,
            previous: 40,
            seconds: 15,
        }
    }
}

impl Response {
    pub(super) fn import(data: &Cooling, id: Option<usize>) -> Self {
        let Some(i) = id else {
            return Self::default();
        };
        let v = &data.settings[ROOT]["FanCurves"][i]["HysteresisConfig"];
        let read = |key: &str, limit| rounded_setting(&v[key], 0, 0, limit);
        Self {
            up: read("HysteresisValueUp", 30),
            down: read("HysteresisValueDown", 30),
            rise: read("ResponseTimeUp", 120),
            fall: read("ResponseTimeDown", 120),
            ignore_limits: v["IgnoreHysteresisAtLimits"] == true,
            ..Default::default()
        }
    }
    fn wait(self, delta: i32, at_limit: bool) -> Option<i32> {
        if at_limit && self.ignore_limits {
            return Some(0);
        }
        let (band, delay) = if delta >= 0 {
            (self.up, self.rise)
        } else {
            (self.down, self.fall)
        };
        (delta.abs() >= band).then_some(if delta == 0 { 0 } else { delay })
    }
}

pub(in crate::ui::instruments) struct Preview {
    pub base: i32,
    pub target: i32,
    pub trace: Vec<i32>,
    pub rpm: Option<i32>,
    pub temp: Option<i32>,
    pub temperatures: Vec<i32>,
    pub wait: Option<i32>,
}

impl Preview {
    pub fn duty(&self) -> i32 {
        *self.trace.last().unwrap()
    }
}

#[cfg(test)]
fn calibrated(rows: &Json, duty: i32) -> Option<i32> {
    Calibration::read(rows, None)?.rpm(duty)
}

#[derive(Default)]
struct Gate {
    direction: i32,
    elapsed: i32,
}

impl Gate {
    fn ready(&mut self, direction: i32, wait: Option<i32>) -> bool {
        if direction != self.direction || wait.is_none() {
            self.elapsed = 0;
        }
        self.direction = direction;
        self.elapsed += i32::from(wait.is_some());
        wait.is_some_and(|delay| self.elapsed > delay)
    }
}

#[derive(Clone)]
struct Request {
    base: i32,
    temp: Option<i32>,
    wait: Option<i32>,
    release: bool,
}

impl Request {
    fn immediate(base: i32) -> Self {
        Self {
            base,
            temp: None,
            wait: Some(0),
            release: true,
        }
    }
}

impl Simulation {
    pub(super) fn first(&self) -> Option<CurveRef> {
        self.local
            .map(CurveRef::Local)
            .or_else(|| self.curve.map(CurveRef::Imported))
    }

    pub(super) fn complete_duration(&self, window: i32, live: Live<'_>) -> bool {
        let Some(latest) = live.filter(|_| self.fits_duration(window)) else {
            return false;
        };
        let span = (window + self.response.seconds - 2) as usize;
        // Des captures croissantes sur N−1 secondes imposent un relevé par seconde.
        latest
            .older(span)
            .is_some_and(|oldest| latest.last.checked_sub(span as u64) == Some(oldest.now))
    }

    fn follow(
        &self,
        p: &Cooler,
        data: &Cooling,
        i: usize,
        live: Live<'_>,
        calibration: Option<&Calibration>,
    ) -> Option<Vec<Request>> {
        let id = self
            .leader
            .filter(|&id| id != i && id < data.channels.len())?;
        let mut leader = get(p, data, id);
        if leader.mix == Mix::Follow {
            return None;
        }
        leader.response.seconds = self.response.seconds;
        let result = leader.preview(p, data, id, live)?;
        let cfg = self.program;
        let other = if cfg.rpm {
            leader.calibration(data, id)
        } else {
            None
        };
        let sync = |duty| {
            let target = if cfg.rpm {
                calibration?.duty(other.as_ref()?.rpm(duty)?)?
            } else {
                duty
            };
            let shifted = shifted(target, cfg.sync_offset, cfg.sync_proportional);
            Some(Request::immediate(shifted.clamp(0, 100)))
        };
        result.trace.into_iter().skip(1).map(sync).collect()
    }

    fn requests(
        &self,
        p: &Cooler,
        data: &Cooling,
        i: usize,
        live: Live<'_>,
        calibration: Option<&Calibration>,
    ) -> Option<Vec<Request>> {
        let mut cfg = self.program;
        let mut response = self.response;
        if let Some(window) = p.view.average_duration(i) {
            if !self.can_average(data) || !self.complete_duration(window, live) {
                return None;
            }
            cfg.wave = Wave::History;
            cfg.window = window;
        }
        let duration = response.seconds as usize;
        let repeat = |duty| Some(vec![Request::immediate(duty); duration]);
        if self.manual {
            return repeat(self.values[0]);
        }
        let to_duty = |value| {
            if cfg.rpm {
                calibration?.duty(value)
            } else {
                Some(value)
            }
        };
        if self.mix == Mix::Follow {
            return self.follow(p, data, i, live, calibration);
        }
        if cfg.shape == Shape::Flat {
            return repeat(to_duty(if cfg.rpm { cfg.flat_rpm } else { cfg.flat })?);
        }

        if cfg.wave == Wave::History && !self.uses_recorded_input() {
            return None;
        }
        let temps = self.source.samples(self.values[1], live, cfg, response)?;
        let graph = |id: CurveRef| id.graph(data, &p.local.catalog);
        let first = if cfg.shape == Shape::Graph {
            Some(graph(self.first()?)?)
        } else {
            None
        };
        let second = if self.mix.dual() {
            let mut graphs = [Some(graph(self.second?)?), None, None];
            let temps_b = self.source_b.samples(self.temp_b, live, cfg, response)?;
            for (slot, id) in graphs[1..].iter_mut().zip(self.extra.into_iter().flatten()) {
                *slot = Some(graph(id)?);
            }
            Some((graphs, temps_b))
        } else {
            None
        };
        let [low, high] = cfg.bounds();
        let initial = if cfg.rpm && cfg.shape == Shape::Auto {
            calibration?.rpm(self.values[2])?
        } else {
            self.values[2]
        }
        .clamp(low, high);
        let mut auto = Adaptive::new(initial, response.previous);
        let mut gate = Gate::default();
        let mut loaded = response.previous >= cfg.load
            || (response.previous > cfg.idle
                && cfg.shape == Shape::Trigger
                && self.values[2] >= (to_duty(low)? + to_duty(high)?) / 2);
        let mut requests = Vec::with_capacity(duration);
        let mut previous_b = response.previous;
        let sample_graph = |graph: &Graph<'_>, temp| graph.sample(temp, cfg, calibration);
        for (index, temp) in temps.into_iter().enumerate() {
            let mut sample = Request::immediate(0);
            sample.temp = Some(temp);
            match cfg.shape {
                Shape::Flat => unreachable!(),
                Shape::Trigger => {
                    let (direction, delay) = match loaded {
                        false if temp >= cfg.load => (1, response.rise),
                        true if temp <= cfg.idle => (-1, response.fall),
                        _ => (0, 0),
                    };
                    sample.wait = Some(delay);
                    if direction == 0 {
                        gate = Gate::default();
                    } else if gate.ready(direction, sample.wait) {
                        loaded = !loaded;
                    }
                    sample.base = to_duty(if loaded { high } else { low })?;
                }
                Shape::Auto => sample.base = to_duty(auto.next(cfg, temp))?,
                Shape::Graph | Shape::Linear => {
                    let (mut base, mut limit) = if let Some(graph) = &first {
                        sample_graph(graph, temp)?
                    } else {
                        (
                            to_duty(cfg.linear(temp, high))?,
                            temp <= cfg.idle || temp >= cfg.load,
                        )
                    };
                    let mut delta = temp - response.previous;
                    let mut temp_b = previous_b;
                    if let Some((graphs, other)) = &second {
                        temp_b = other[index];
                        let (mut values, mut n) = ([base, 0, 0, 0], 1);
                        for graph in graphs.iter().flatten() {
                            let (value, edge) = sample_graph(graph, temp_b)?;
                            values[n] = value;
                            n += 1;
                            limit &= edge;
                        }
                        base = self.mix.combine(&values[..n])?;
                        let delta_b = temp_b - previous_b;
                        if delta_b.abs() > delta.abs() {
                            delta = delta_b;
                        }
                    }
                    sample.base = base;
                    sample.wait = response.wait(delta, limit);
                    sample.release = gate.ready(delta.signum(), sample.wait);
                    if sample.release {
                        response.previous = temp;
                        previous_b = temp_b;
                        gate = Gate::default();
                    }
                }
            }
            requests.push(sample);
        }
        Some(requests)
    }

    fn calibration(&self, data: &Cooling, i: usize) -> Option<Calibration> {
        Calibration::read(
            &data.settings[ROOT]["Controls"][i]["Calibration"],
            self.custom,
        )
    }

    pub(in crate::ui::instruments) fn preview(
        mut self,
        p: &Cooler,
        data: &Cooling,
        i: usize,
        live: Live<'_>,
    ) -> Option<Preview> {
        // Le palier commun remplace les deux entrées sur une copie, y compris pour le meneur Sync.
        if p.view == FanView::Cards
            && let Some([temp, seconds]) = p.card_step
        {
            let channel = data.channels.get(i)?;
            if !channel.enabled || channel.hidden {
                return None;
            }
            self.source = Source::Fixed;
            self.source_b = Source::Fixed;
            self.values[1] = temp;
            self.temp_b = temp;
            self.program.wave = Wave::Step;
            self.response.seconds = seconds;
        }
        if !self.program.valid() || !(1..=120).contains(&self.response.seconds) {
            return None;
        }
        let calibration = self.calibration(data, i);
        let requests = self.requests(p, data, i, live, calibration.as_ref())?;
        let [_, _, prior, up, down, start, stop, offset, lo, hi] = self.values;
        let mut trace = vec![prior];
        let mut current = prior;
        let mut starting = prior == 0;
        let mut target = prior;
        let mut accepted = None;
        for sample in &requests {
            if sample.release {
                accepted = Some(sample.base);
            }
            if let Some(input) = accepted {
                let requested = (input + offset).clamp(0, hi);
                if requested == 0 || requested < stop {
                    target = 0;
                    starting = false;
                } else {
                    starting |= current == 0;
                    target = requested
                        .max(if starting { start } else { 0 })
                        .clamp(lo, hi);
                }
                let next = target.clamp(current - down, current + up).clamp(0, hi);
                // Keep the descent above Stop %, but do not dwell below it on the way to zero.
                current = if target == 0 && next < stop { 0 } else { next };
                if current >= start.min(hi) {
                    starting = false;
                }
            }
            trace.push(current);
        }
        let last = requests.last()?;
        Some(Preview {
            base: last.base,
            target,
            trace,
            temp: last.temp,
            rpm: calibration.and_then(|c| c.rpm(current)),
            wait: last.wait,
            temperatures: requests.iter().filter_map(|r| r.temp).collect(),
        })
    }
}

#[cfg(test)]
mod cooling_tests;
