//! Lecture ponctuelle. Le profil et le studio ne changent qu’après confirmation.
use super::*;
use signal_import::{Before, Fidelity, Setting};

const GROUPS: [&str; 6] = [
    "Tout afficher",
    "Général",
    "Effet",
    "Disposition",
    "Appareils",
    "Référence",
];
const FILTERS: [&str; 5] = [
    "Tout afficher",
    "Exact",
    "Approximation",
    "Référence",
    "Absent",
];
const UNAVAILABLE: &str = "Commande indisponible.";
const STALE: &str = "Copie modifiée";

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Live,
    Named,
    Saved,
}
impl Source {
    fn read(self, d: &Desk) -> Result<Snapshot, String> {
        match self {
            Self::Live => signal_import::read_current(),
            Self::Named => d.preferences.manager.as_ref().ok_or(UNAVAILABLE)?.current(),
            Self::Saved => signal_import::saved()?.ok_or_else(|| STALE.into()),
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Live => "Profil SignalRGB",
            Self::Named => "Profils enregistrés",
            Self::Saved => "Copie locale importée.",
        }
    }
}

fn favorite_lists(snap: &Snapshot, current: &workbench::Favorites) -> [Vec<Scene>; 2] {
    let effective = |favorites: &workbench::Favorites| {
        studio::SCENES
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(i, scene)| favorites.contains(i).then_some(scene))
            .collect::<Vec<_>>()
    };
    let mut next = current.clone();
    next.import(&snap.imported_favorites());
    [effective(current), effective(&next)]
}

fn rows(
    snap: &Snapshot,
    d: &Desk,
    v: &View,
    live: Option<&crate::profile::Profile>,
) -> Vec<Setting> {
    let profile = v.original.as_ref().map(|p| d.look.apply(p));
    let [favorites, after_favorites] = favorite_lists(snap, &d.studio.favorites);
    snap.compare(Some(&Before {
        look: &d.look,
        profile: profile.as_ref(),
        live,
        interval: d.interval,
        grid: d.preferences.grid(),
        expanded: !d.studio.collapsed,
        hidden: d.studio.hidden,
        favorites: &favorites,
        after_favorites: &after_favorites,
    }))
}

fn working_copy() -> Result<Option<Vec<u8>>, String> {
    signal_import::saved()?
        .map(|s| s.checked_bytes())
        .transpose()
}

pub(super) struct Comparison {
    source: Source,
    name: Option<String>,
    candidate: Vec<u8>,
    working: Option<Vec<u8>>,
    rows: Vec<Setting>,
    visible: Vec<usize>,
    page: usize,
    group: usize,
    filter: usize,
    changed: bool,
}

fn status(f: Fidelity) -> (usize, u32) {
    match f {
        Fidelity::Exact => (1, SKY),
        Fidelity::Approximate => (2, GOLD),
        Fidelity::Reference => (3, SOFT),
        Fidelity::Missing => (4, DANGER),
    }
}

impl Comparison {
    fn read(source: Source, d: &Desk, v: &View) -> Result<Self, String> {
        let working = working_copy()?;
        let snap = source.read(d)?;
        let live = if source == Source::Live {
            None
        } else {
            signal_import::live_constraints()?
        };
        let rows = rows(&snap, d, v, live.as_ref());
        let name = d
            .preferences
            .manager
            .as_ref()
            .and_then(manager::Manager::selected_name);
        Ok(Self {
            source,
            name,
            candidate: snap.checked_bytes()?,
            working,
            visible: (0..rows.len()).collect(),
            rows,
            page: 0,
            group: 0,
            filter: 0,
            changed: false,
        })
    }
    fn category(&self) -> &'static str {
        if self.group < GROUPS.len() {
            GROUPS[self.group]
        } else {
            studio::ZONES[self.group - GROUPS.len()].1
        }
    }
    fn refresh(&mut self) {
        self.page = 0;
        self.visible = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                (self.group == 0 || r.group == self.category() || r.scope == self.category())
                    && (!self.changed || r.changed())
                    && (self.filter == 0 || status(r.fidelity).0 == self.filter)
            })
            .map(|(i, _)| i)
            .collect();
    }
    fn pages(&self) -> usize {
        self.visible.len().div_ceil(PAGE).max(1)
    }
    fn verified(&self, d: &Desk, v: &View) -> Result<Snapshot, String> {
        let snap = self.source.read(d)?;
        let live = if self.source == Source::Live {
            None
        } else {
            signal_import::live_constraints()?
        };
        if snap.checked_bytes()? != self.candidate
            || working_copy()? != self.working
            || rows(&snap, d, v, live.as_ref()) != self.rows
        {
            return Err(STALE.into());
        }
        Ok(snap)
    }
    pub(super) fn compose(&self, s: &mut Sheet, v: &View) {
        let [x, y, w, h] = s.centered(1250);
        let right = x + w;
        if let Some(name) = &self.name {
            s.verbatim(
                [x, y, w - 344, 38],
                format!("{}  ·  {name}", i18n::tr("Comparer")),
                17,
                600,
                INK,
            );
        } else {
            s.title(
                [x, y, w - 344, 38],
                format!("Comparer  ·  {}", self.source.title()),
            );
        }
        if self.source != Source::Saved {
            s.primary(4917, [right - 334, y, 168, 38], "Appliquer")
                .when(available(v), WAIT);
        }
        s.btn(4216, [right - 156, y, 156, 38], "Retour");
        s.combo(
            4914,
            [x, y + 51, 202, 36],
            "Réglages",
            if self.group == 0 {
                "Réglages"
            } else {
                self.category()
            },
        );
        s.combo(
            4919,
            [x + 212, y + 51, 202, 36],
            "Filtrer",
            if self.filter == 0 {
                "Fidélité"
            } else {
                FILTERS[self.filter]
            },
        );
        s.toggle(
            4918,
            [x + 424, y + 51, 214, 36],
            "Changements",
            self.changed,
        );
        s.right(
            [x + 645, y + 51, w - 645, 36],
            format!("{} / {}", self.visible.len(), self.rows.len()),
            14,
            SOFT,
        );
        let columns = [0, 35, 51, 67, 83, 100].map(|n| x + w * n / 100);
        let cell = |i: usize, top, height| {
            [
                columns[i] + 4,
                top,
                columns[i + 1] - columns[i] - 10,
                height,
            ]
        };
        for (i, label) in ["Réglages", "Avant", "SignalRGB", "Après", "Fidélité"]
            .iter()
            .enumerate()
        {
            s.meta(cell(i, y + 95, 28), *label);
        }
        let step = ((h - 188) / PAGE as i32).min(62);
        let first = y + 125;
        for (i, &index) in page_rows(&self.visible, self.page, PAGE) {
            let r = &self.rows[index];
            let top = first + i as i32 * step;
            let scope = if r.scope.is_empty() {
                r.group
            } else {
                &r.scope
            };
            s.meta(cell(0, top, step / 2), scope);
            s.text(cell(0, top + step / 2 - 2, step / 2), &r.name, 14, 600, INK);
            for (n, value) in [&r.before, &r.source, &r.after].iter().enumerate() {
                let color = if n == 2 && r.changed() {
                    SKY
                } else if n == 0 {
                    SOFT
                } else {
                    INK
                };
                s.text(
                    cell(n + 1, top, step),
                    value.as_deref().unwrap_or("—"),
                    14,
                    400,
                    color,
                );
            }
            let (label, color) = status(r.fidelity);
            s.text(cell(4, top, step), FILTERS[label], 14, 600, color);
            s.fill([x, top + step - 1, w, 1], LINE);
        }
        if self.visible.is_empty() {
            s.hint([x, first, w, 40], "Aucun élément dans cette catégorie.");
        }
        let bottom = y + h - 51;
        s.meta(
            [x, bottom, w - 476, 38],
            if available(v) {
                "Aperçu local. Aucune commande envoyée."
            } else {
                WAIT
            },
        );
        let layout = [464, 173, 288, 99, 175];
        pager(s, 4915, [right, bottom], layout, self.page, self.pages());
    }
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    reject_if(id == 4917 && !available(v), WAIT)?;
    if id == 4216 {
        d.preferences.comparison = None;
        return Ok(());
    }
    if d.preferences.comparison.is_none() {
        let source = match id {
            4911 => Source::Live,
            4912 => Source::Named,
            4913 => Source::Saved,
            _ => return Err(UNAVAILABLE.into()),
        };
        d.preferences.comparison = Some(Comparison::read(source, d, v)?);
        return Ok(());
    }
    if id == 4917 {
        let page = d.preferences.comparison.as_ref().ok_or(UNAVAILABLE)?;
        reject_if(page.source == Source::Saved, UNAVAILABLE)?;
        let prompt = page.name.as_ref().map_or_else(
            || manager::CONFIRM.to_owned(),
            |name| format!("Profil · {name}\n\n{}", manager::CONFIRM),
        );
        if actions::ask(hwnd, "Prisme · SignalRGB", &prompt) {
            let snap = page.verified(d, v)?;
            return activate(hwnd, d, Some(snap));
        }
        return Ok(());
    }
    let page = d.preferences.comparison.as_mut().ok_or(UNAVAILABLE)?;
    match id {
        4914 => {
            let mut items = GROUPS.map(String::from).to_vec();
            let mut indices = (0..GROUPS.len()).collect::<Vec<_>>();
            for (i, (_, name)) in studio::ZONES.iter().enumerate() {
                if page.rows.iter().any(|r| r.scope == *name) {
                    items.push((*name).into());
                    indices.push(GROUPS.len() + i);
                }
            }
            let selected = indices.iter().position(|index| *index == page.group);
            if let Some(n) = native::menu(hwnd, id, &items, selected) {
                page.group = indices[n];
                page.refresh();
            }
        }
        4919 => {
            if let Some(n) = native::menu(hwnd, id, &FILTERS.map(String::from), Some(page.filter)) {
                page.filter = n;
                page.refresh();
            }
        }
        4915 | 4916 => page.page = turn_page(page.page, page.pages(), id == 4916),
        4918 => {
            page.changed = !page.changed;
            page.refresh();
        }
        _ => return Err(UNAVAILABLE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_import_effective_favorites_preserve_local_choices_and_muting() {
        let mut current = workbench::Favorites::default();
        current.test_choices(&[0, 4], &[0]);
        let fixture = serde_json::json!({
            "version":1,
            "profile":{"fps":60,"display":0,"brightness":75,"smoothing":30,"blur":5,"zones":{},"warnings":[]},
            "archive":{"effects":[
                {"kind":"Screen","selected":true,"previous":false,"favorite":true,"color":null,"settings":{},"corrections":[null,null,null,null]},
                {"kind":"Solid","selected":false,"previous":false,"favorite":false,"color":[1,2,3],"settings":{},"corrections":[null,null,null,null]}],
                "settings":{},"layout_named":false,"devices":[],"endpoints":[],"device_views":[],"layout_views":[],"curves":[],"fans":[],"skipped":{}}
        });
        let snap: Snapshot = serde_json::from_value(fixture).unwrap();
        let preview = |current: &workbench::Favorites| {
            let [favorites, after_favorites] = favorite_lists(&snap, current);
            snap.compare(Some(&Before {
                look: &Look::default(),
                profile: None,
                live: None,
                interval: 30,
                grid: None,
                expanded: true,
                hidden: 0,
                favorites: &favorites,
                after_favorites: &after_favorites,
            }))
        };
        let actual = preview(&current);
        let fav: Vec<_> = actual.iter().filter(|r| r.name == "Favori").collect();
        assert_eq!(fav.len(), 2);
        assert!(current.contains(0) && current.contains(4));
        assert_eq!(fav[0].before.as_deref(), Some("Oui"));
        assert_eq!(fav[0].after.as_deref(), Some("Non"));
        assert!(fav[0].changed());
        assert_eq!(fav[1].before.as_deref(), Some("Oui"));
        assert_eq!(fav[1].after.as_deref(), Some("Oui"));
        assert!(!fav[1].changed());
        current.import(&[Scene::Screen]);
        assert!(!current.contains(0) && current.contains(4));
        assert!(
            preview(&current)
                .iter()
                .filter(|r| r.name == "Favori")
                .all(|r| !r.changed())
        );
    }

    #[test]
    fn signal_import_filters_and_controls_fit_all_languages_and_keep_the_preview_intact() {
        let mut d = Desk::new();
        d.page = 16;
        let v = View::default();
        let old = d.look.clone();
        let fixture = serde_json::json!({
            "version":1,
            "profile":{"fps":90,"display":3,"brightness":75,"smoothing":30,"blur":5,"zones":{},"warnings":[]},
            "archive":{"effects":[{"kind":"Solid","color":[12,34,56],"selected":true,"previous":false,"favorite":null,
               "settings":{"audio_reactive":true},"corrections":[null,null,null,null]}],
               "settings":{"video":{"display":3,"framerate":90}},"layout_named":false,"devices":[],"endpoints":[],
               "device_views":[],"layout_views":[],"curves":[],"fans":[],"skipped":{}}
        });
        let snap: Snapshot = serde_json::from_value(fixture).unwrap();
        let rows = rows(&snap, &d, &v, None);
        let mut page = Comparison {
            source: Source::Named,
            name: Some("Desktop".into()),
            candidate: vec![],
            working: None,
            rows,
            visible: vec![],
            page: 0,
            group: 0,
            filter: 0,
            changed: false,
        };
        page.refresh();
        assert!(page.pages() > 1);
        d.preferences.comparison = Some(page);
        for &(code, _) in i18n::LANGUAGES {
            i18n::test_language(code);
            for size in [[MIN_W, MIN_H], [1150, 696], [1344, 836]] {
                let layout = pages::compose(&d, &v, size);
                let [x, y, w, h] = layout.work;
                for id in [4216, 4914, 4915, 4916, 4917, 4918, 4919] {
                    let ctrl = layout.control(id).unwrap();
                    let [a, b, c, e] = ctrl.pos;
                    assert!(a >= x && b >= y && a + c <= x + w && b + e <= y + h);
                    for other in layout.controls.iter().filter(|ctrl| ctrl.id != id) {
                        let [l, t, u, k] = other.pos;
                        assert!(
                            a + c <= l || l + u <= a || b + e <= t || t + k <= b,
                            "{code} {id} {}",
                            other.id
                        );
                    }
                }
                if code == "en" {
                    assert!(
                        layout
                            .marks
                            .iter()
                            .any(|m| matches!(m,Mark::Text(_,s,..) if s=="Fidelity"))
                    );
                    assert_ne!(
                        layout.control(4914).unwrap().title,
                        layout.control(4919).unwrap().title
                    );
                }
            }
        }
        i18n::test_language("en");
        click(null_mut(), &mut d, &v, 4916).unwrap();
        assert_eq!(d.preferences.comparison.as_ref().unwrap().page, 1);
        d.preferences.comparison.as_mut().unwrap().filter = status(Fidelity::Exact).0;
        click(null_mut(), &mut d, &v, 4918).unwrap();
        let c = d.preferences.comparison.as_ref().unwrap();
        assert!(
            c.page == 0 && !c.visible.is_empty() && c.visible.iter().all(|&n| c.rows[n].changed())
        );
        assert_eq!(c.filter, status(Fidelity::Exact).0);
        click(null_mut(), &mut d, &v, 4216).unwrap();
        assert!(d.preferences.comparison.is_none());
        assert!(old == d.look && !d.playlist && d.studio.api.is_none());
    }
}
