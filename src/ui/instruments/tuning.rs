//! Live local editing is separate from imported copies and simulation drafts.
use super::*;
use crate::cooling::replay::direct::Profile;
use std::path::PathBuf;

pub(in crate::ui) struct Tuner {
    dir: PathBuf,
    pub(super) draft: Profile,
    saved: Profile,
    pub(super) original: Profile,
    undo: Option<Vec<[f32; 2]>>,
    pub(super) group: usize,
    pub(super) point: usize,
    offset: Pt,
    error: bool,
}
impl Tuner {
    pub(super) fn open(dir: PathBuf) -> Result<Self, String> {
        let saved = Profile::read(&dir).map_err(|_| crate::i18n::text("Courbe indisponible."))?;
        Ok(Self {
            dir,
            draft: saved.clone(),
            saved,
            original: Profile::default(),
            undo: None,
            group: 0,
            point: 1,
            offset: [0; 2],
            error: false,
        })
    }
    fn position(&mut self, p: [f32; 2]) {
        let [lo, hi] = self.draft.bounds(self.group, self.point);
        self.draft.0[self.group][self.point] =
            std::array::from_fn(|k| p[k].round().clamp(lo[k], hi[k]));
    }
    /// Repart des courbes que le téléphone vient d’enregistrer.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(super) fn adopt(&mut self, saved: Profile) {
        self.draft.clone_from(&saved);
        self.saved = saved;
        self.undo = None;
    }
    pub(in crate::ui) fn finish(&mut self, commit: bool) {
        if self.draft == self.saved {
            return;
        }
        self.error = commit && self.draft.save(&self.dir).is_err();
        if self.error || !commit {
            self.draft.clone_from(&self.saved);
        } else {
            self.undo = Some(self.saved.0[self.group].clone());
            self.saved.clone_from(&self.draft);
        }
    }

    pub(super) fn pointer(&mut self, drag: &mut Option<Drag>, a: Area, pt: Pt, first: bool) {
        if first {
            if let Some(i) = fan_hit(a, &self.draft.0[self.group], pt) {
                self.point = i;
                let [x, y] = graph_point(a, self.draft.0[self.group][i]);
                self.offset = [pt[0] - x, pt[1] - y];
                *drag = Some(Drag::Graph);
            }
        } else if matches!(drag, Some(Drag::Graph)) {
            let [x, y, w, h] = plot(a);
            if w > 0 && h > 0 {
                self.position([
                    120. * (pt[0] - x - self.offset[0]) as f32 / w as f32,
                    100. - 100. * (pt[1] - y - self.offset[1]) as f32 / h as f32,
                ]);
            }
        }
    }
}
pub(super) fn click(p: &mut Cooler, id: u32) -> Result<(), String> {
    if id == 4190 {
        if p.tuner.is_some() {
            p.tuner = None;
        } else if !p.busy && !p.data.as_ref().is_some_and(|v| v.demo) {
            #[cfg(not(test))]
            {
                p.tuner = Some(Tuner::open(crate::studio::folder(true)?)?);
            }
        }
        return Ok(());
    }
    let Some(t) = p.tuner.as_mut() else {
        return Ok(());
    };
    let g = t.group;
    match id {
        4191..=4193 if (id - 4191) as usize != g => {
            t.group = (id - 4191) as usize;
            t.point = 1;
            t.undo = None;
        }
        4260..=4267 if ((id - 4260) as usize) < t.draft.0[g].len() => {
            t.point = (id - 4260) as usize
        }
        4194..=4197 => {
            let mut value = t.draft.0[g][t.point];
            value[usize::from(id >= 4196)] += if id.is_multiple_of(2) { -1. } else { 1. };
            t.position(value);
            t.finish(true);
        }
        4198 => {
            if let Some(last) = t.undo.as_ref() {
                t.draft.0[g].clone_from(last);
                t.finish(true);
            }
        }
        4199 => {
            t.draft.0[g].clone_from(&t.original.0[g]);
            t.finish(true);
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn draw(s: &mut Sheet, t: &Tuner, deck: &Deck) {
    let [x, y, w, h] = s.work;
    let g = t.group;
    let points = &t.draft.0[g];
    s.btn(4190, [x, y, 114, 36], "Retour");
    let tabs = [x + 124, y, w - 124, 36];
    for (i, label) in deck::GROUPS.into_iter().enumerate() {
        s.tab(4191 + i as u32, parts(tabs, 3, i as i32, 6), label, i == g);
    }
    let current = &deck.live;
    let r = deck.routing();
    let (msg, color) = if t.error {
        ("Échec de l’enregistrement", GOLD)
    } else if t.draft != t.saved {
        ("Déplacement en cours", SOFT)
    } else if let Some(live) = current {
        if !live.profile_ok {
            ("Courbe indisponible.", GOLD)
        } else if live.profile == t.saved && live.routing == r {
            ("Appliqué et enregistré", ACCENT)
        } else {
            ("Application en cours", SOFT)
        }
    } else {
        ("Moteur hors ligne", GOLD)
    };
    s.text([x, y + 45, w / 2, 28], msg, 15, 600, color);
    deck.sensor(s, [x + w - 300, y + 43, 300, 32], g, "    ·    ");
    let (left, right) = s.stage();
    let [x, _, w, _] = left;
    s.art([x, y + 82, w, h - 231], Surface::Fans);
    let values = points[t.point];
    let [lo, hi] = t.draft.bounds(g, t.point);
    let bottom = y + h;
    for (i, label) in ["−1 °C", "+1 °C", "−1 %", "+1 %"].into_iter().enumerate() {
        let k = i / 2;
        let enabled = if i % 2 == 0 {
            values[k] > lo[k]
        } else {
            values[k] < hi[k]
        };
        s.btn(
            4194 + i as u32,
            parts([x, bottom - 138, w, 35], 4, i as i32, 6),
            label,
        )
        .when(enabled, "Limite atteinte.");
    }
    s.hint(
        [x, bottom - 94, w, 24],
        "Déplace un point pour appliquer et enregistrer.",
    );
    s.meta([x, bottom - 69, w, 22], "80 °C   ·   100 %");
    let action = |i| parts([x, bottom - 36, w, 36], 2, i, 7);
    s.btn(4198, action(0), "Annuler la modification")
        .when(t.undo.is_some(), "Aucune modification.");
    s.btn(4199, action(1), "Réinitialiser")
        .when(*points != t.original.0[g], "Courbe d’origine");
    let [x, _, w, _] = right;
    let [x, y, w, h] = s.inspector([x, y + 82, w, h - 82], 14);
    if let Some(live) = current {
        let probe = deck::source(r.source[g]);
        let c = r.source[g].temperature(live.frame);
        s.title([x, y, w, 26], format!("{probe}   ·   {c} °C"));
        let linked: Vec<_> = (0..6)
            .filter(|&i| r.curve[i] == g && r.manual[i].is_none())
            .collect();
        if linked.is_empty() || linked.len() > 2 {
            s.meta(
                [x, y + 37, w, 25],
                format!("{}   ·   {}", tr("Contrôles associés"), linked.len()),
            );
        } else {
            for (row, i) in linked.into_iter().enumerate() {
                let y = y + 31 + row as i32 * 24;
                s.meta([x, y, 111, 23], deck::NAMES[i]);
                let rpm = deck::rpm(live.frame.rpm[i], i);
                let reading = format!("{} %  ·  {rpm}", live.frame.duty[i]);
                s.right([x + 111, y, w - 111, 23], reading, 14, INK);
            }
        }
    } else {
        s.title([x, y, w, 26], "Moteur hors ligne");
    }
    s.meta([x, y + 89, w, 22], "Point");
    let pitch = ((h - 116) / points.len() as i32).clamp(25, 43);
    for (i, [temp, pct]) in points.iter().enumerate() {
        s.tab(
            4260 + i as u32,
            [x, y + 116 + i as i32 * pitch, w, pitch - 4],
            format!("{temp} °C      ·      {pct} %"),
            t.point == i,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn active_editor_saves_on_release_undoes_and_keeps_export_drafts() {
        let dir = std::env::temp_dir().join(format!("prisme-tuner-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut d = super::super::tests::fan_desk();
        d.cooler.points[1][1] = 70.;
        let exported = d.cooler.points.clone();
        let view = View::default();
        let click = |d: &mut Desk, id| fields::click(std::ptr::null_mut(), d, &view, id).unwrap();
        let sheet = |d: &Desk| pages::compose(d, &view, [MIN_W, MIN_H]);
        assert!(sheet(&d).control(4190).is_some_and(|b| b.enabled));
        d.cooler.tuner = Some(Tuner::open(dir.clone()).unwrap());
        for id in [4193, 4192, 4191] {
            click(&mut d, id);
            for size in [[MIN_W, MIN_H], [WIDTH, HEIGHT], [1920, 1080]] {
                layout::assert_page_geometry(&pages::compose(&d, &view, size), size);
            }
        }
        let page = sheet(&d);
        let area = page.find(Surface::Fans).unwrap();
        let drag = |d: &mut Desk| {
            super::super::pointer(d, &page, graph_point(area, [50., 45.]), true);
            super::super::pointer(d, &page, graph_point(area, [52., 49.]), false);
        };
        drag(&mut d);
        assert_eq!(Profile::read(&dir).unwrap(), Profile::default());
        d.cooler.tuner.as_mut().unwrap().finish(false);
        assert_eq!(d.cooler.tuner.as_ref().unwrap().draft, Profile::default());
        drag(&mut d);
        d.cooler.tuner.as_mut().unwrap().finish(true);
        d.drag = None;
        let a = Profile::read(&dir).unwrap();
        assert_eq!(a.0[0][1], [52., 49.]);
        assert_eq!(a.0[1..], Profile::default().0[1..]);
        click(&mut d, 4198);
        assert_eq!(Profile::read(&dir).unwrap(), Profile::default());
        click(&mut d, 4192);
        click(&mut d, 4261);
        click(&mut d, 4197);
        click(&mut d, 4190);
        assert_eq!(d.cooler.points, exported);
        assert_eq!(sheet(&d).control(403).unwrap().title, "Save RGB");
        assert!(d.cooler.tuner.is_none());
        assert_eq!(Tuner::open(dir.clone()).unwrap().saved.0[1][1], [50., 41.]);
        fs::remove_file(dir.join("courbes-actives-v1.json")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
