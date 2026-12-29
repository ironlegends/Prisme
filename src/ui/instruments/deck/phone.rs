//! Vue et réglages du téléphone. Les seuils et l’étalonnage restent sur le PC.
use super::*;
use crate::{
    cooling::replay::direct::Profile,
    mobile_trust::router::app::{Cooling, Probe},
};
use std::path::Path;

impl Deck {
    // Empreinte du pilotage affiché : une modification faite entre-temps l’invalide.
    fn stamp(r: &Routing) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        format!("{r:?}").hash(&mut hash);
        format!("{:016x}", hash.finish())
    }
    pub(in crate::ui) fn phone(&mut self) -> serde_json::Value {
        use serde_json::json;
        self.poll();
        let r = self.routing();
        let live = self.live.as_ref();
        // Le fichier fait foi : le moteur le relit chaque seconde.
        let saved = crate::studio::folder(false)
            .ok()
            .and_then(|dir| Profile::read(&dir).ok());
        let late = live
            .zip(saved.as_ref())
            .is_some_and(|(s, p)| s.profile != *p);
        let origin = Profile::default();
        let outputs: Vec<_> = NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let [start, stop] = r.thresholds(i);
                json!({"name":crate::i18n::text(*name),"duty":live.map(|s| s.frame.duty[i]),
                    "rpm":live.map(|s| s.frame.rpm[i]),"approx":i >= 4,"manual":r.manual[i],
                    "curve":r.curve[i],"min":Routing::MIN[i],"start":start,"stop":stop})
            })
            .collect();
        let curves: Vec<_> = GROUPS
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let probe = r.source[i];
                let points = live.map(|s| &saved.as_ref().unwrap_or(&s.profile).0[i]);
                let before = self.undo[i]
                    .as_ref()
                    .filter(|[_, now]| points == Some(now))
                    .map(|[before, _]| before);
                json!({"name":crate::i18n::text(*name),
                    "source":match probe {Source::Cpu => "cpu", Source::Gpu => "gpu", Source::Max => "max"},
                    "temp":live.map(|s| probe.temperature(s.frame)),"points":points,"before":before,
                    "origin":origin.0[i],"floor":origin.bounds(i, 0)[0][1]})
            })
            .collect();
        json!({"base":Self::stamp(&r),"live":live.is_some(),"ready":self.enabled(),
            "busy":self.running(),"saving":self.pending.is_some() || late,"failed":self.error,
            "cpu":live.map(|s| s.frame.cpu),"gpu":live.map(|s| s.frame.gpu),
            "outputs":outputs,"curves":curves})
    }
}

impl Cooler {
    pub(in crate::ui) fn phone_edit(&mut self, base: &str, change: Cooling) -> Result<(), String> {
        self.deck.poll();
        reject_if(!self.deck.enabled(), "Contrôle indisponible.")?;
        let mut r = self.deck.routing();
        // Un refus sans motif fait relire l’état au téléphone.
        reject_if(Deck::stamp(&r) != base, "")?;
        match change {
            Cooling::Auto { output } if output < 6 => r.manual[output] = None,
            Cooling::Manual { output, value }
                if output < 6 && (Routing::MIN[output]..=100).contains(&value) =>
            {
                r.manual[output] = Some(value)
            }
            Cooling::Curve { output, curve } if output < 6 && curve < 3 => r.curve[output] = curve,
            Cooling::Probe { curve, source } if curve < 3 => {
                r.source[curve] = match source {
                    Probe::Cpu => Source::Cpu,
                    Probe::Gpu => Source::Gpu,
                    Probe::Max => Source::Max,
                }
            }
            Cooling::Points { curve, was, points } if curve < 3 => {
                return self.redraw(&crate::studio::folder(true)?, curve, &was, &points);
            }
            _ => return Err("Valeur invalide.".into()),
        }
        self.deck.save(r)
    }

    /// Remplace une courbe entière. Rien n’est écrit si le PC l’a changée depuis sa lecture par le téléphone.
    fn redraw(
        &mut self,
        dir: &Path,
        g: usize,
        was: &[[u8; 2]],
        points: &[[u8; 2]],
    ) -> Result<(), String> {
        let wide = |list: &[[u8; 2]]| -> Vec<_> { list.iter().map(|p| p.map(f32::from)).collect() };
        let mut next = Profile::read(dir).map_err(|()| "Courbe indisponible.")?;
        reject_if(next.0[g] != wide(was), "")?;
        let before = std::mem::replace(&mut next.0[g], wide(points));
        reject_if(!next.valid(), "Valeur invalide.")?;
        next.save(dir).map_err(|()| "Échec de l’enregistrement")?;
        self.deck.error = false;
        let now = next.0[g].clone();
        // Remettre la courbe d’avant referme l’annulation : elle ne propose pas l’aller-retour.
        let last = self.deck.undo[g].replace([before.clone(), now.clone()]);
        if last == Some([now, before]) {
            self.deck.undo[g] = None;
        }
        if let Some(t) = &mut self.tuner {
            t.adopt(next);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_curve_keeps_the_limits_and_never_overwrites_the_desktop() {
        let dir = std::env::temp_dir().join(format!("prisme-phone-curve-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut d = super::super::super::tests::fan_desk();
        let c = &mut d.cooler;
        c.tuner = Some(Tuner::open(dir.clone()).unwrap());
        let old = [[40, 30], [50, 40], [60, 55], [70, 75], [80, 100]];
        let mut new = old;
        new[1] = [48, 45];
        for (reason, was, bad) in [
            ("", new.as_slice(), new.as_slice()),
            ("Valeur invalide.", &old, &old[1..]),
            ("Valeur invalide.", &old, &[]),
            // Sous le minimum de la pompe, à rebours, ou sans les 100 % à 80 °C.
            (
                "Valeur invalide.",
                &old,
                &[[40, 29], [50, 40], [60, 55], [70, 75], [80, 100]],
            ),
            (
                "Valeur invalide.",
                &old,
                &[[40, 30], [50, 60], [60, 55], [70, 75], [80, 100]],
            ),
            (
                "Valeur invalide.",
                &old,
                &[[40, 30], [50, 40], [60, 55], [70, 75], [80, 99]],
            ),
            (
                "Valeur invalide.",
                &old,
                &[[40, 30], [50, 40], [60, 55], [70, 75], [81, 100]],
            ),
        ] {
            assert_eq!(c.redraw(&dir, 1, was, bad), Err(reason.into()));
            assert_eq!(Profile::read(&dir), Ok(Profile::default()));
        }
        c.redraw(&dir, 1, &old, &new).unwrap();
        // L’éditeur ouvert sur le PC enregistre les trois courbes : il garde celle du téléphone.
        for id in [4191, 4261, 4197] {
            fields::click(null_mut(), &mut d, &View::default(), id).unwrap();
        }
        let both = Profile::read(&dir).unwrap();
        assert_eq!([both.0[0][1], both.0[1][1]], [[50., 46.], [48., 45.]]);
        let c = &mut d.cooler;
        assert_eq!(c.redraw(&dir, 1, &old, &old), Err(String::new()));
        assert_eq!(c.deck.undo[1].as_ref().unwrap()[0][1], [50., 40.]);
        c.redraw(&dir, 1, &new, &old).unwrap();
        assert!(c.deck.undo[1].is_none());
        assert_eq!(Profile::read(&dir).unwrap().0[1], Profile::default().0[1]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
