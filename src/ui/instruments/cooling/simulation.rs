//! Simulation de réglage sans aucune dépendance au service de ventilation.
//! Les valeurs restent dans Cooler et ne font jamais partie d’un export.
use super::*;
mod curve;
mod model;
mod program;
mod store;
use model::*;
use program::*;
pub(in crate::ui) use store::Plans;

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::ui) struct Simulation {
    pub(super) manual: bool,
    pub(super) curve: Option<usize>,
    pub(super) local: Option<usize>,
    pub(super) values: [i32; 10],
    source: Source,
    source_b: Source,
    temp_b: i32,
    mix: Mix,
    second: Option<CurveRef>,
    #[serde(default, skip_serializing_if = "no_extra_curves")]
    extra: [Option<CurveRef>; 2],
    leader: Option<usize>,
    response: Response,
    custom: Option<[i32; 2]>,
    #[serde(default)]
    program: Program,
    pub(super) probe: Option<[u32; 3]>,
}

fn no_extra_curves(extra: &[Option<CurveRef>; 2]) -> bool {
    extra.iter().all(Option::is_none)
}

pub(super) const INPUTS: [(&str, &str, i32, i32); 10] = [
    ("Consigne", " %", 0, 100),
    ("Température", " °C", 0, 120),
    ("Dernière valeur", " %", 0, 100),
    ("Montée", " %/s", 0, 100),
    ("Descente", " %/s", 0, 100),
    ("Démarrage", " %", 0, 100),
    ("Arrêt", " %", 0, 100),
    ("Décalage", " %", -100, 100),
    ("Minimum", " %", 0, 100),
    ("Maximum", " %", 0, 100),
];

fn rounded_setting(value: &Json, default: i32, lo: i32, hi: i32) -> i32 {
    value
        .as_f64()
        .map_or(default, |v| v.round().clamp(lo as f64, hi as f64) as i32)
}

impl CurveRef {
    fn label(self, data: &Cooling) -> Option<String> {
        match self {
            Self::Local(slot) => Some(local::label(slot)),
            Self::Imported(id) => data.curves.get(id).map(|c| c.name.clone()),
        }
    }
}

impl Simulation {
    fn from_control(data: &Cooling, i: usize) -> Self {
        let cfg = &data.settings[ROOT]["Controls"][i];
        let percent = |key: &str, default| rounded_setting(&cfg[key], default, 0, 100);
        let low = percent("MinimumPercent", 0);
        let curve = data.curve_for(i);
        Self {
            manual: data.channels[i].manual,
            curve,
            local: None,
            values: [
                percent("ManualControlValue", 50),
                55,
                40,
                percent("SelectedCommandStepUp", 100),
                percent("SelectedCommandStepDown", 100),
                percent("SelectedStart", 0),
                percent("SelectedStop", 0),
                rounded_setting(&cfg["SelectedOffset"], 0, -100, 100),
                low,
                percent("MaximumPercent", 100).max(low),
            ],
            temp_b: 65,
            response: Response::import(data, curve),
            ..Default::default()
        }
    }
    pub(super) fn follows(&self) -> bool {
        self.mix == Mix::Follow && !self.manual
    }
    pub(super) fn custom_mode(&self) -> bool {
        !self.manual && (self.mix != Mix::Single || self.program.shape != Shape::Graph)
    }

    fn independent(&self) -> bool {
        !self.manual && self.mix != Mix::Follow
    }
    fn accepts_temperature(&self) -> bool {
        self.independent() && self.program.shape != Shape::Flat
    }
    fn uses_recorded_input(&self) -> bool {
        self.source != Source::Fixed || self.mix.dual() && self.source_b != Source::Fixed
    }

    fn can_average(&self, data: &Cooling) -> bool {
        !data.demo && self.accepts_temperature() && self.uses_recorded_input()
    }

    fn duration_capacity(&self) -> Option<i32> {
        let capacity = SENSOR_HISTORY_CAPACITY as i32;
        let response = self.response.seconds;
        (1..=capacity)
            .contains(&response)
            .then(|| capacity + 1 - response)
    }

    fn fits_duration(&self, window: i32) -> bool {
        self.duration_capacity()
            .is_some_and(|max| (1..=max).contains(&window))
    }

    fn duration_view(&self, data: &Cooling, i: usize, seconds: i32) -> Option<FanView> {
        if !self.can_average(data) {
            return None;
        }
        Some(FanView::TimeAverage(
            i,
            seconds.clamp(1, self.duration_capacity()?),
        ))
    }

    fn leader_label(&self, data: &Cooling) -> Option<String> {
        data.channels.get(self.leader?).map(|c| c.name.clone())
    }

    pub(super) fn label(&self, data: &Cooling) -> Option<String> {
        if self.follows() {
            return self.leader_label(data);
        }
        if self.program.shape != Shape::Graph {
            return Some(crate::i18n::text(self.program.shape.title()));
        }
        self.first()?.label(data)
    }

    pub(super) fn open(&self, hwnd: HWND, p: &mut Cooler) -> Result<(), String> {
        if let Some(slot) = self.local {
            local::open(hwnd, p, slot)?;
        } else if let Some(index) = self.curve {
            open_curve(hwnd, p, index);
        }
        Ok(())
    }

    pub(super) fn choose(&mut self, hwnd: HWND, id: u32, p: &Cooler, data: &Cooling) -> bool {
        let personal: Vec<_> = p.local.catalog.ids().filter(|_| !data.demo).collect();
        let names = data
            .curves
            .iter()
            .map(|c| c.name.clone())
            .chain(personal.iter().map(|&i| local::label(i)))
            .collect::<Vec<_>>();
        let current = self
            .local
            .and_then(|slot| personal.iter().position(|&i| slot == i))
            .map(|i| data.curves.len() + i)
            .or(self.curve);
        let Some(n) = native::menu(hwnd, id, &names, current) else {
            return false;
        };
        self.program.shape = Shape::Graph;
        self.curve = (n < data.curves.len()).then_some(n);
        self.local = n
            .checked_sub(data.curves.len())
            .and_then(|i| personal.get(i).copied());
        self.response = Response {
            previous: self.response.previous,
            seconds: self.response.seconds,
            ..Response::import(data, self.curve)
        };
        if self.mix == Mix::Follow {
            self.mix = Mix::Single;
        }
        true
    }

    pub(super) fn input(&self, i: usize) -> (&'static str, Value) {
        let (name, unit, mut lo, mut hi) = INPUTS[i];
        if i == 8 {
            hi = self.values[9];
        } else if i == 9 {
            lo = self.values[8];
        }
        (name, Value::new(self.values[i], lo, hi, unit))
    }

    fn editable(&self, i: usize) -> bool {
        match i {
            0 => self.manual,
            1 => self.accepts_temperature() && self.source == Source::Fixed,
            _ => true,
        }
    }

    #[cfg(test)]
    fn estimate(self, data: &Cooling) -> Option<[i32; 3]> {
        let mut sim = self;
        sim.response.seconds = 1;
        let result = sim.preview(&Cooler::default(), data, 0, None)?;
        Some([result.base, result.target, result.duty()])
    }
}

pub(super) fn get(p: &Cooler, data: &Cooling, i: usize) -> Simulation {
    p.drafts
        .get(&(data.selected, i))
        .copied()
        .unwrap_or_else(|| Simulation::from_control(data, i))
}

mod panel;
pub(in crate::ui::instruments) use model::{Live, Sample};
pub(in crate::ui::instruments) use panel::plot;
pub(super) use panel::{action, draw};

// Les formulaires lisent une copie de la simulation. Seule la saisie modifie le brouillon.
type Parameter<'a> = (&'static str, &'a mut i32, i32, i32, &'static str);

impl Simulation {
    fn parameter(&mut self, id: u32) -> Option<Parameter<'_>> {
        let r = &mut self.response;
        let cfg = &mut self.program;
        Some(match id {
            4710 => ("Température B", &mut self.temp_b, 0, 120, " °C"),
            4711 => ("Hystérésis en hausse", &mut r.up, 0, 30, " °C"),
            4712 => ("Hystérésis en baisse", &mut r.down, 0, 30, " °C"),
            4713 => ("Délai en hausse", &mut r.rise, 0, 120, " s"),
            4714 => ("Délai en baisse", &mut r.fall, 0, 120, " s"),
            4715 => ("Température initiale", &mut r.previous, 0, 120, " °C"),
            4716 | 4717 => {
                let [lo, hi] = self.custom.as_mut()?;
                if id == 4716 {
                    ("Minimum", lo, 0, *hi - 1, " rpm")
                } else {
                    ("Maximum", hi, *lo + 1, 30_000, " rpm")
                }
            }
            4718 => ("Durée", &mut r.seconds, 1, 120, " s"),
            4752 if cfg.wave == Wave::History => ("relevés", &mut cfg.window, 1, 90, ""),
            4752 => ("Moyenne", &mut cfg.window, 1, 90, " s"),
            4753 => {
                let unit = if cfg.proportional { " %" } else { " °C" };
                ("Décalage", &mut cfg.offset, -100, 100, unit)
            }
            4755 => ("Décalage", &mut cfg.sync_offset, -100, 100, " %"),
            _ => return cfg.parameter(id),
        })
    }

    fn slider<'a>(&mut self, s: &'a mut Sheet, id: u32, area: Area) -> &'a mut Widget {
        let (name, value, lo, hi, unit) = self.parameter(id).expect("Paramètre absent");
        let range = Value::new(*value, lo, hi, unit);
        if matches!(id, 4711..=4715) {
            let [x, y, w, h] = area;
            let space = (w * 42 / 100).min(200);
            s.hint([x, y, space - 6, h], name);
            s.range(id, [x + space, y, w - space, h], name, range)
        } else {
            s.slider(id, area, name, range)
        }
    }
}

const INACTIVE: &str = "Paramètre inactif dans ce mode.";

fn slider(s: &mut Sheet, a: Area, sim: Simulation, i: usize) {
    let (label, value) = sim.input(i);
    s.slider(4180 + i as u32, a, label, value)
        .when(sim.editable(i), INACTIVE);
}

fn profile(p: &Cooler, i: usize) -> Result<&Cooling, String> {
    let data = p.data.as_ref().ok_or("Profil absent.")?;
    data.channels.get(i).ok_or("Contrôle indisponible.")?;
    Ok(data)
}

pub(in crate::ui::instruments) fn change(p: &mut Cooler, id: u32, n: i32) -> Result<(), String> {
    if p.view == FanView::Cards
        && let Some([temp, seconds]) = &mut p.card_step
    {
        match id {
            4783 => *temp = n.clamp(0, 120),
            4784 => *seconds = n.clamp(1, 120),
            _ => {}
        }
        return Ok(());
    }
    if let FanView::TimeAverage(i, _) = p.view {
        if id == 4752
            && let Ok(data) = profile(p, i)
            && let Some(view) = get(p, data, i).duration_view(data, i, n)
        {
            p.view = view;
        }
        return Ok(());
    }
    let FanView::Simulation(i) = p.view else {
        return Ok(());
    };
    if id < 4700 {
        return set(p, i, (id - 4180) as usize, n);
    }
    if matches!(id, 4730 | 4731) && p.sim_tab == 3 {
        return set(p, i, 5 + (id - 4730) as usize, n);
    }
    let data = profile(p, i)?;
    let mut sim = get(p, data, i);
    let enabled = match (id, p.sim_tab) {
        (4710, 1) => sim.independent() && sim.mix.dual() && sim.source_b == Source::Fixed,
        (4711..=4715, 2) => sim.independent(),
        (4716 | 4717, 3) | (4718, _) => true,
        (4743..=4749, 4) | (4752, 1) | (4753, 2) => sim.accepts_temperature(),
        (4750, 4) => !sim.manual && sim.program.shape == Shape::Flat,
        (4755, 1) => sim.follows(),
        _ => false,
    };
    if enabled && let Some((_, target, lo, hi, _)) = sim.parameter(id) {
        *target = n.clamp(lo, hi);
        p.drafts.insert((data.selected, i), sim);
    }
    Ok(())
}
pub(super) fn set(p: &mut Cooler, i: usize, index: usize, n: i32) -> Result<(), String> {
    let data = profile(p, i)?;
    let &(_, _, lo, hi) = INPUTS.get(index).ok_or("Contrôle indisponible.")?;
    let mut sim = get(p, data, i);
    if !sim.editable(index) {
        return Ok(());
    }
    sim.values[index] = n.clamp(lo, hi);
    reject_if(
        sim.values[8] > sim.values[9],
        "Le minimum doit rester inférieur ou égal au maximum.",
    )?;
    p.drafts.insert((data.selected, i), sim);
    Ok(())
}

pub(super) fn click(hwnd: HWND, p: &mut Cooler, id: u32) -> Result<(), String> {
    if id == 558
        && let FanView::Channel(i) = p.view
    {
        p.simulate(i, 0);
        return Ok(());
    }
    let FanView::Simulation(i) = p.view else {
        return Ok(());
    };
    let data = p.data.as_ref().ok_or("Profil absent.")?;
    let mut sim = get(p, data, i);
    let key = (data.selected, i);
    match id {
        558 => p.view = FanView::Channel(i),
        559 => {
            p.drafts.remove(&key);
        }
        557 => {
            sim.manual = !sim.manual;
            p.drafts.insert(key, sim);
        }
        556 if !sim.manual && sim.choose(hwnd, id, p, data) => {
            p.drafts.insert(key, sim);
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod cooling_tests {
    use super::*;
    #[test]
    fn cooling_direct_card_access_and_curve_editing_are_available_at_minimum_width() {
        let mut p = Cooler {
            data: Some(Cooling {
                channels: vec![cooling::Channel::default(); 2],
                ..Default::default()
            }),
            ..Default::default()
        };
        inline::click(std::ptr::null_mut(), &mut p, 4360).unwrap();
        assert!(p.view == FanView::Simulation(0));
        let mut sim = Simulation::from_control(p.data.as_ref().unwrap(), 0);
        sim.program.shape = Shape::Auto;
        p.drafts.insert((0, 0), sim);
        p.sim_tab = 4;
        change(&mut p, 4743, 39).unwrap();
        let s = panel::render(&p);
        assert!(s.control(4740).unwrap().enabled);
        assert_eq!(s.control(4743).unwrap().range().unwrap().current, 39);
        assert!(s.control(4749).unwrap().enabled);
        layout::assert_control_geometry(&s, 0..=u32::MAX);
        let sim = p.drafts.get_mut(&(0, 0)).unwrap();
        sim.program.shape = Shape::Graph;
        sim.mix = Mix::Max;
        let s = panel::render(&p);
        for id in [4760, 4761] {
            let c = s.control(id).unwrap();
            assert!(c.enabled && c.pos[1] + c.pos[3] <= s.work[1] + s.work[3]);
        }
    }

    #[test]
    fn stop_has_priority_over_the_running_floor() {
        let mut sim = Simulation {
            manual: true,
            values: [5, 60, 8, 8, 100, 24, 10, 0, 20, 80],
            ..Default::default()
        };
        let data = Cooling::default();
        assert_eq!(sim.estimate(&data), Some([5, 0, 0]));
        sim.values[0] = 10;
        sim.values[2] = 0;
        assert_eq!(sim.estimate(&data), Some([10, 24, 8]));
    }

    #[test]
    fn manual_preview_obeys_limits_start_stop_and_ramps() {
        let mut sim = Simulation {
            manual: true,
            values: [15, 60, 0, 8, 6, 24, 10, 0, 0, 80],
            ..Default::default()
        };
        let data = Cooling::default();
        assert_eq!(sim.estimate(&data), Some([15, 24, 8]));
        sim.values[0] = 9;
        sim.values[2] = 43;
        assert_eq!(sim.estimate(&data), Some([9, 0, 37]));
        sim.values[2] = 16;
        sim.response.seconds = 2;
        assert_eq!(
            sim.preview(&Cooler::default(), &data, 0, None)
                .unwrap()
                .trace,
            [16, 10, 0]
        );
        sim.values[2] = 43;
        sim.values[0] = 75;
        sim.values[7] = 10;
        assert_eq!(sim.estimate(&data), Some([75, 80, 51]));
    }
}
