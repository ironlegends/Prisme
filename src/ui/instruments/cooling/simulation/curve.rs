//! Sélection du modèle et commandes en unités physiques ou en pourcentage.
use super::*;
use crate::i18n::{text, tr};

pub(super) const MODES: [(Shape, Mix); 7] = [
    (Shape::Auto, Mix::Single),
    (Shape::Linear, Mix::Single),
    (Shape::Graph, Mix::Single),
    (Shape::Graph, Mix::Max),
    (Shape::Trigger, Mix::Single),
    (Shape::Flat, Mix::Single),
    (Shape::Graph, Mix::Follow),
];

pub(super) fn mode_title((shape, mix): (Shape, Mix)) -> String {
    text(if mix.dual() {
        "Mélange de courbes"
    } else if mix == Mix::Follow {
        "Synchroniser"
    } else {
        shape.title()
    })
}

impl Simulation {
    pub(super) fn mode(self) -> (Shape, Mix) {
        (
            self.program.shape,
            if self.mix.dual() { Mix::Max } else { self.mix },
        )
    }

    pub(super) fn imported_rpm(self, data: &Cooling) -> bool {
        !self.follows()
            && self.program.shape == Shape::Graph
            && self
                .curve
                .is_some_and(|index| data.settings[ROOT]["FanCurves"][index]["CommandMode"] == 1)
    }

    pub(super) fn needs_rpm(self, data: &Cooling) -> bool {
        self.program.rpm
            || self.imported_rpm(data)
            || (self.mix.dual()
                && [self.second].into_iter().chain(self.extra).flatten().any(|r| {
                    matches!(r, CurveRef::Imported(index) if data.settings[ROOT]["FanCurves"][index]["CommandMode"] == 1)
                }))
    }
}

impl Program {
    // Ordre des contrôles 4743 à 4750, y compris la consigne du mode fixe.
    pub(super) fn parameter(&mut self, id: u32) -> Option<Parameter<'_>> {
        let [lo, hi] = self.bounds();
        let (low, high, flat, max, unit) = if self.rpm {
            (
                &mut self.low_rpm,
                &mut self.high_rpm,
                &mut self.flat_rpm,
                30_000,
                " rpm",
            )
        } else {
            (&mut self.low, &mut self.high, &mut self.flat, 100, " %")
        };
        Some(match id {
            4743 => ("Au repos", &mut self.idle, 0, self.load - 1, " °C"),
            4744 => ("En charge", &mut self.load, self.idle + 1, 120, " °C"),
            4745 => ("Minimum", low, 0, hi, unit),
            4746 => ("Maximum", high, lo, max, unit),
            4747 => ("Variation", &mut self.step, 1, 100, " %"),
            4748 => ("Zone neutre", &mut self.band, 0, 30, " °C"),
            4749 => ("Intervalle", &mut self.interval, 1, 60, " s"),
            4750 => ("Consigne", flat, 0, max, unit),
            _ => return None,
        })
    }
}

pub(super) fn draw(s: &mut Sheet, mut sim: Simulation, data: &Cooling, row: impl Fn(i32) -> Area) {
    let cfg = sim.program;
    if sim.manual {
        s.hint(row(0), "Mode manuel");
        s.meta(row(1), SIMULATION_ONLY);
        return;
    }
    let imported = sim.imported_rpm(data) && !sim.mix.dual();
    s.toggle(
        4742,
        row(0),
        format!("{} · {}", tr("Cible"), tr("tr/min")),
        cfg.rpm || imported,
    )
    .when(!imported, "Réglages importés");
    if sim.follows() {
        s.meta(row(1), SIMULATION_ONLY);
        return;
    }
    if cfg.shape == Shape::Graph {
        let local = sim.local.is_some();
        let action = if local { "Modifier" } else { "Voir la courbe" };
        s.btn(4757, row(1), action)
            .when(local || sim.curve.is_some(), "Aucune courbe disponible");
        let show_bounds = cfg.rpm && !imported;
        if !show_bounds {
            let source = state_label(local, "Courbes locales", "Réglages importés");
            s.meta(row(2), source);
            if let Some(index) = sim.curve
                && !data.can_export(&data.curves[index].name)
            {
                s.meta(row(3), data.export_reason(index));
            }
        } else {
            s.meta(row(2), "Plage de régime pour les graphes en %");
        }
        if sim.mix.dual() {
            s.btn(4758, row(5), "Mélange de courbes");
            for (n, (label, curve)) in ["Courbe C", "Courbe D"]
                .into_iter()
                .zip(sim.extra)
                .enumerate()
            {
                let name = CurveRef::title(curve, data);
                let title = format!("{} · {} · {name}", tr(label), tr("Source B"));
                s.combo(4760 + n as u32, row(6 + n as i32), label, title);
            }
        }
        if !show_bounds {
            return;
        }
    }
    let ids = match cfg.shape {
        Shape::Flat => 4750..=4750,
        Shape::Graph => 4745..=4746,
        Shape::Auto => 4743..=4749,
        _ => 4743..=4746,
    };
    for id in ids {
        let line = if id == 4750 { 1 } else { (id - 4742) as i32 };
        sim.slider(s, id, row(line));
    }
}
