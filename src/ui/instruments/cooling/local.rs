//! Courbes de simulation de Prisme. Séparées du profil importé et de ses exports.
use super::*;
use crate::{i18n, studio};
use std::{
    fs,
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

const FILE: &str = "courbes-locales-v1.json";
const LIMIT: usize = 64 * 1024;
const BAD: &str = "Courbe indisponible.";
const CAP: usize = 16;
type Points = Vec<[f32; 2]>;

fn valid(points: &[[f32; 2]]) -> bool {
    (2..=48).contains(&points.len())
        && points.iter().all(|[t, v]| {
            (0.0..=120.).contains(t)
                && (0.0..=100.).contains(v)
                && t.fract() == 0.
                && v.fract() == 0.
        })
        && points.windows(2).all(|pair| pair[0][0] < pair[1][0])
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Catalog {
    slots: [Option<Points>; CAP],
}
impl Catalog {
    fn decode(bytes: &[u8]) -> Result<Self, String> {
        reject_if(bytes.len() > LIMIT, BAD)?;
        let items: Self = serde_json::from_slice(bytes).map_err(|_| BAD)?;
        reject_if(
            !items.slots.iter().flatten().all(|points| valid(points)),
            BAD,
        )?;
        Ok(items)
    }
    fn read(dir: &Path) -> Result<Self, String> {
        let path = dir.join(FILE);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err(BAD.into()),
        };
        if !meta.is_file()
            || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || meta.len() > LIMIT as u64
        {
            return Err(BAD.into());
        }
        let mut bytes = Vec::new();
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)
            .and_then(|file| file.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
            .map_err(|_| BAD)?;
        Self::decode(&bytes)
    }
    pub(super) fn ids(&self) -> impl Iterator<Item = usize> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.as_ref().map(|_| i))
    }
    pub(super) fn get(&self, id: usize) -> Option<&[[f32; 2]]> {
        self.slots.get(id)?.as_deref()
    }
}
#[derive(Default)]
pub(in crate::ui) struct Workshop {
    pub(super) catalog: Catalog,
    slot: usize,
    pub(in crate::ui::instruments) points: Points,
    pub(in crate::ui::instruments) point: usize,
    pub(super) unavailable: bool,
}
pub(super) fn label(slot: usize) -> String {
    format!("{} {}", i18n::tr("Courbe locale"), slot + 1)
}
impl Workshop {
    pub(in crate::ui) fn read() -> Self {
        match studio::folder(false).and_then(|dir| Catalog::read(&dir)) {
            Ok(catalog) => Self {
                catalog,
                ..Default::default()
            },
            Err(_) => Self {
                unavailable: true,
                ..Default::default()
            },
        }
    }
    pub(super) fn full(&self) -> bool {
        self.catalog.slots.iter().all(Option::is_some)
    }
    pub(super) fn dirty(&self) -> bool {
        !self.points.is_empty() && self.catalog.get(self.slot) != Some(self.points.as_slice())
    }
    fn begin(&mut self, slot: usize, points: Points) -> Result<(), String> {
        reject_if(slot >= CAP || !valid(&points), BAD)?;
        self.slot = slot;
        self.point = points.len() / 2;
        self.points = points;
        Ok(())
    }
    fn save(&mut self, dir: &Path, delete: bool) -> Result<(), String> {
        // La collection de brouillons reste indépendante des sources tierces.
        reject_if(self.unavailable || Catalog::read(dir)? != self.catalog, BAD)?;
        let mut copy = self.catalog.clone();
        copy.slots[self.slot] = if delete {
            None
        } else {
            Some(self.points.clone())
        };
        let bytes = serde_json::to_vec(&copy).map_err(|_| BAD)?;
        Catalog::decode(&bytes)?;
        studio::safe_write(dir, FILE, &bytes)?;
        self.catalog = copy;
        if delete {
            self.points.clear();
            self.point = 0;
        }
        Ok(())
    }
    fn range(&self) -> (i32, i32) {
        let lo = if self.point == 0 {
            0
        } else {
            self.points[self.point - 1][0] as i32 + 1
        };
        let hi = self
            .points
            .get(self.point + 1)
            .map_or(120, |p| p[0] as i32 - 1);
        (lo, hi)
    }
    pub(in crate::ui::instruments) fn move_to(&mut self, temp: i32, speed: i32) {
        if self.points.get(self.point).is_none() {
            return;
        }
        let (lo, hi) = self.range();
        self.points[self.point] = [temp.clamp(lo, hi) as f32, speed.clamp(0, 100) as f32];
    }
    fn gap(&self) -> Option<usize> {
        if self.points.len() >= 48 {
            return None;
        }
        self.points
            .windows(2)
            .enumerate()
            .filter(|(_, a)| a[1][0] - a[0][0] >= 2.)
            .min_by_key(|(i, _)| i.abs_diff(self.point))
            .map(|(i, _)| i)
    }
    fn insert(&mut self) {
        if let Some(i) = self.gap() {
            let [a, b] = [self.points[i], self.points[i + 1]];
            let point = std::array::from_fn(|k| ((a[k] + b[k]) / 2.).round());
            self.point = i + 1;
            self.points.insert(self.point, point);
        }
    }
    fn removable(&self) -> bool {
        self.points.len() > 2
    }
    fn remove(&mut self) {
        if self.removable() {
            self.points.remove(self.point);
            self.point = self.point.min(self.points.len() - 1);
        }
    }
}

pub(super) fn draw(s: &mut Sheet, edit: &Workshop) {
    let [x, y, w, h] = s.work;
    let Some(&[t, p]) = edit.points.get(edit.point) else {
        return;
    };
    s.title([x, y, w - 435, 35], label(edit.slot));
    s.btn(4458, [x + w - 430, y, 120, 34], "Réinitialiser")
        .when(edit.dirty(), "Aucune modification.");
    s.btn(4459, [x + w - 303, y, 120, 34], "Supprimer")
        .when(edit.catalog.get(edit.slot).is_some(), BAD);
    s.primary(4457, [x + w - 176, y, 176, 34], "Enregistrer")
        .when(edit.dirty(), "Aucune modification.");
    s.art([x, y + 46, w, h - 151], Surface::Fans);
    let base = y + h - 94;
    let point = format!("{} / {}", edit.point + 1, edit.points.len());
    s.combo(4451, [x, base, 143, 36], "Point", point);
    let (min, max) = edit.range();
    let col = (w - 169) / 2;
    let temperature = Value::new(t as i32, min, max, " °C");
    let duty = Value::new(p as i32, 0, 100, " %");
    s.slider(4452, [x + 156, base, col, 36], "Température", temperature)
        .when(min < max, "Limite atteinte.");
    s.slider(4453, [x + 169 + col, base, col, 36], "Consigne", duty);
    s.btn(4454, [x, base + 51, 181, 36], "Ajouter un point")
        .when(edit.gap().is_some(), "Limite atteinte.");
    s.btn(4455, [x + 189, base + 51, 181, 36], "Retirer un point")
        .when(edit.removable(), "Limite atteinte.");
    s.btn(4456, [x + w - 145, base + 51, 145, 36], "Cartes");
}

pub(in crate::ui::instruments) fn change(p: &mut Cooler, id: u32, value: i32) {
    if p.busy || p.view != FanView::Local {
        return;
    }
    let edit = &mut p.local;
    if let Some(&[temp, speed]) = edit.points.get(edit.point) {
        if id == 4452 {
            edit.move_to(value, speed as i32);
        } else if id == 4453 {
            edit.move_to(temp as i32, value);
        }
    }
}

pub(super) fn open(hwnd: HWND, p: &mut Cooler, id: usize) -> Result<(), String> {
    let edit = &mut p.local;
    let dirty = edit.dirty();
    if dirty && edit.slot != id && !confirm(hwnd, "Abandonner les modifications ?") {
        return Ok(());
    }
    if !dirty || edit.slot != id {
        let points = edit.catalog.get(id).ok_or(BAD)?.to_vec();
        edit.begin(id, points)?;
    }
    p.view = FanView::Local;
    Ok(())
}

fn add(hwnd: HWND, p: &mut Cooler) -> Result<(), String> {
    let edit = &mut p.local;
    if edit.dirty() {
        p.view = FanView::Local;
        return Ok(());
    }
    reject_if(edit.unavailable, BAD)?;
    let slot = edit
        .catalog
        .slots
        .iter()
        .position(Option::is_none)
        .ok_or(BAD)?;
    let mut names = ["Graphique", "Linéaire", "Fixe"].map(i18n::text).to_vec();
    let mut choices = vec![
        vec![[20., 0.], [40., 25.], [55., 40.], [70., 65.], [90., 100.]],
        vec![[20., 20.], [90., 100.]],
        vec![[0., 50.], [120., 50.]],
    ];
    if let Some(data) = &p.data {
        for curve in &data.curves {
            let points: Points = curve
                .points
                .iter()
                .map(|[t, v]| [t.round(), v.round()])
                .collect();
            if valid(&points) {
                names.push(format!("{} · {}", i18n::tr("Dupliquer"), curve.name));
                choices.push(points);
            }
        }
    }
    for id in edit.catalog.ids() {
        names.push(format!("{} · {}", i18n::tr("Dupliquer"), label(id)));
        choices.push(edit.catalog.get(id).ok_or(BAD)?.to_vec());
    }
    if let Some(index) = native::menu(hwnd, 4450, &names, None) {
        edit.begin(slot, choices.swap_remove(index))?;
        p.view = FanView::Local;
    }
    Ok(())
}

fn show_cards(p: &mut Cooler) {
    let target = p.local.slot;
    p.curve_page = p
        .data
        .as_ref()
        .and_then(|data| {
            curves(data, p)
                .iter()
                .position(|&i| i == data.curves.len() + target)
        })
        .unwrap_or(0)
        / CURVES;
    p.view = FanView::Cards;
    p.expanded.clear();
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, id: u32) -> Result<(), String> {
    let p = &mut d.cooler;
    if p.busy {
        return Ok(());
    }
    if id == 4450 {
        return add(hwnd, p);
    }
    if p.view != FanView::Local || p.local.points.is_empty() {
        return Ok(());
    }
    let edit = &mut p.local;
    match id {
        4451 => {
            let labels = edit
                .points
                .iter()
                .map(|[t, v]| format!("{t} °C   ·   {v} %"));
            if let Some(i) = select_row(hwnd, id, edit.point, labels) {
                edit.point = i;
            }
        }
        4454 => edit.insert(),
        4455 => edit.remove(),
        4456 => show_cards(p),
        4457 if edit.dirty() => {
            edit.save(&studio::folder(true)?, false)?;
            d.note = i18n::text("Courbe locale enregistrée.");
            show_cards(p);
        }
        4458 if edit.dirty() && confirm(hwnd, "Abandonner les modifications ?") => {
            if let Some(points) = edit.catalog.get(edit.slot) {
                edit.begin(edit.slot, points.to_vec())?;
            } else {
                edit.points.clear();
                show_cards(p);
            }
        }
        4459 if edit.catalog.get(edit.slot).is_some()
            && confirm(hwnd, "Supprimer cette courbe locale ?") =>
        {
            edit.save(&studio::folder(true)?, true)?;
            // Une association de simulation ne doit jamais changer de sens si le
            // même emplacement est réutilisé pour une autre courbe.
            p.drafts.retain(|_, draft| !draft.uses(edit.slot));
            show_cards(p);
        }
        _ => {}
    }
    Ok(())
}

pub(in crate::ui::instruments) fn pointer(d: &mut Desk, a: Area, pt: Pt, first: bool) {
    if d.cooler.busy {
        return;
    }
    let e = &mut d.cooler.local;
    if first {
        if let Some(index) = fan_hit(a, &e.points, pt) {
            e.point = index;
            d.drag = Some(Drag::Graph);
        }
    } else if matches!(d.drag, Some(Drag::Graph)) {
        let [x, y, w, h] = plot(a);
        if w > 0 && h > 0 {
            let temp = (120. * (pt[0] - x) as f32 / w as f32).round() as i32;
            let speed = (100. - 100. * (pt[1] - y) as f32 / h as f32).round() as i32;
            e.move_to(temp, speed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_edits_keep_temperatures_ordered_and_speeds_bounded() {
        let mut edit = Workshop::default();
        edit.begin(0, vec![[10., 0.], [60., 100.]]).unwrap();
        assert!(!edit.removable());
        edit.insert();
        assert_eq!(edit.point, 1);
        assert_eq!(edit.points[1], [35., 50.]);
        edit.move_to(120, -10);
        assert_eq!(edit.points[1], [59., 0.]);
        edit.move_to(-20, 105);
        assert_eq!(edit.points[1], [11., 100.]);
        edit.remove();
        assert_eq!(edit.points.len(), 2);
        assert!(edit.begin(0, vec![[10., 15.], [10., 30.]]).is_err());
        assert_eq!(edit.points, [[10., 0.], [60., 100.]]);
    }

    #[test]
    fn broken_copies_and_duplicates_cannot_replace_a_valid_curve() {
        let mut edit = Workshop::default();
        edit.begin(1, vec![[10., 0.], [80., 100.]]).unwrap();
        let mut stored = edit.catalog.clone();
        stored.slots[1] = Some(edit.points.clone());
        let bytes = serde_json::to_vec(&stored).unwrap();
        assert_eq!(Catalog::decode(&bytes).unwrap().slots, stored.slots);
        assert!(Catalog::decode(&bytes[..bytes.len() - 1]).is_err());
        assert!(Catalog::decode(&vec![b' '; LIMIT + 1]).is_err());
        stored.slots[0] = Some(vec![[1., 50.], [1., 70.]]);
        assert!(Catalog::decode(&serde_json::to_vec(&stored).unwrap()).is_err());
    }

    #[test]
    fn compact_local_edit_stays_separate_from_imported_curves() {
        let mut d = Desk::new();
        d.page = 4;
        d.cooler.refresh(Ok(Cooling {
            current: "Bureau.json".into(),
            profiles: vec!["Bureau.json".into()],
            curves: vec![crate::cooling::Curve {
                name: "Façade".into(),
                points: vec![[25., 20.], [50., 60.]],
            }],
            ..Default::default()
        }));
        let original = d.cooler.points.clone();
        d.cooler.local = Workshop::default();
        d.cooler.local.begin(0, original.clone()).unwrap();
        d.cooler.view = FanView::Local;
        let v = View::default();
        for width in [950, 1344, 1920] {
            let plan = pages::compose(&d, &v, [width, MIN_H]);
            for id in 4451..=4457 {
                assert!(plan.control(id).is_some(), "{id} at {width}");
            }
        }
        d.cooler.local.move_to(35, 7);
        assert_eq!(d.cooler.points, original);
        assert!(!d.cooler.modified());
        assert!(d.cooler.local.dirty());
        assert!(d.cooler.local.catalog.slots[0].is_none());
    }
}
