//! Historique d’annulation, favoris et recherche du studio.
//! État propre à la session. Les deux historiques ne contiennent aucune autorisation.
use super::*;
use crate::local_api;
use std::{
    collections::{BTreeSet, VecDeque},
    io::Read,
};

#[derive(Default)]
pub struct History {
    pub back: VecDeque<Look>,
    pub next: Vec<Look>,
    pub gesture: Option<Look>,
}
impl History {
    pub fn push(&mut self, before: Look, after: &Look) {
        if self.gesture.is_some() || &before == after {
            return;
        }
        if self.back.len() >= 36 {
            self.back.pop_front();
        }
        self.back.push_back(before);
        self.next.clear()
    }
    fn restore(&mut self, redo: bool, item: Look) {
        if redo {
            self.next.push(item);
        } else {
            self.back.push_back(item);
        }
    }
    pub fn begin(&mut self, before: &Look) {
        self.gesture.get_or_insert_with(|| before.clone());
    }
    pub fn end(&mut self, after: &Look) {
        if let Some(before) = self.gesture.take() {
            self.push(before, after)
        }
    }
}

#[derive(Clone, Default)]
pub struct Favorites {
    items: BTreeSet<usize>,
    imported: BTreeSet<usize>,
    muted: BTreeSet<usize>,
    bad: bool,
}
impl Favorites {
    #[cfg(test)]
    pub(super) fn test_choices(&mut self, local: &[usize], muted: &[usize]) {
        self.items = local.iter().copied().collect();
        self.muted = muted.iter().copied().collect();
    }
    const FILE: &'static str = "favoris.json";
    const MUTED: &'static str = "favoris-signalrgb.json";
    fn load() -> Self {
        let read = |name: &str| -> Result<BTreeSet<usize>, ()> {
            let path = studio::folder(false).map_err(|_| ())?.join(name);
            if !path.try_exists().map_err(|_| ())? {
                return Ok(BTreeSet::new());
            }
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .map_err(|_| ())?
                .take(16385)
                .read_to_end(&mut bytes)
                .map_err(|_| ())?;
            if bytes.len() > 16384 {
                return Err(());
            }
            let items: BTreeSet<usize> = serde_json::from_slice(&bytes).map_err(|_| ())?;
            if items.iter().any(|i| *i >= SCENES.len()) {
                return Err(());
            }
            Ok(items)
        };
        match (read(Self::FILE), read(Self::MUTED)) {
            (Ok(items), Ok(muted)) => Self {
                items,
                muted,
                ..Default::default()
            },
            _ => Self {
                bad: true,
                ..Default::default()
            },
        }
    }
    pub fn import(&mut self, values: &[Scene]) {
        self.imported = values
            .iter()
            .filter_map(|s| SCENES.iter().position(|v| s == v))
            .collect();
    }
    pub fn contains(&self, i: usize) -> bool {
        if self.imported.contains(&i) {
            !self.muted.contains(&i)
        } else {
            self.items.contains(&i)
        }
    }
    pub fn toggle(&mut self, i: usize) -> Result<bool, String> {
        reject_if(
            self.bad || i >= SCENES.len(),
            "Favoris illisibles. Fichier conservé.",
        )?;
        // Le masquage d’un favori de SignalRGB n’altère jamais les favoris locaux.
        let imported = self.imported.contains(&i);
        let (source, file) = if imported {
            (&mut self.muted, Self::MUTED)
        } else {
            (&mut self.items, Self::FILE)
        };
        let mut items = source.clone();
        let added = items.insert(i);
        if !added {
            items.remove(&i);
        }
        studio::safe_write(
            &studio::folder(true)?,
            file,
            &serde_json::to_vec(&items).map_err(|e| e.to_string())?,
        )?;
        *source = items;
        Ok(added != imported)
    }
}
#[test]
fn imported_favorites_can_be_hidden_without_erasing_the_users_collection() {
    let mut f = Favorites::default();
    f.items.insert(1);
    f.import(&[Scene::Screen, Scene::Solid]);
    assert!(f.contains(0) && f.contains(1) && f.contains(4));
    f.muted.insert(0);
    assert!(!f.contains(0) && f.contains(4));
    f.import(&[]);
    assert!(f.contains(1) && !f.contains(4));
}
pub const SERIES: [&str; 10] = [
    "Toutes les collections",
    "Essentiels",
    "Lumières",
    "Illustrations",
    "Paysages",
    "Ciel et espace",
    "Géométrie",
    "Mécanismes",
    "Monde vivant",
    "Atelier",
];
pub(super) fn series(i: usize) -> usize {
    match i {
        0..=16 => 1,
        17..=47 => 2,
        48..=75 => 3,
        _ => 4 + (i - 76) / 30,
    }
}
pub struct Studio {
    pub series: usize,
    pub signal: usize,
    pub renaming: Option<usize>,
    pub packs: Option<library::packs::Browser>,
    pub last_usb: u8,
    pub group: devices::Group,
    pub segment_count: usize,
    pub plans: Option<plans::Editor>,
    pub undo: History,
    pub api: Option<local_api::Server>,
    pub filter: usize,
    pub query: String,
    pub favorites: Favorites,
    pub layer: usize,
    pub envelope: Option<usize>,
    pub knot: Option<usize>,
    pub brush: Color,
    pub second: Color,
    pub erase: bool,
    pub point: usize,
    pub snap: bool,
    pub solo: bool,
    pub hidden: u32,
    pub expanded_device: Option<usize>,
    pub layout_hover: Option<usize>,
    pub deselected: bool,
    pub tones: bool,
    pub trimming: bool,
    pub hues: [Option<picker::Hsv>; 2],
    pub sources: bool,
    pub capture_permission: Option<(u64, u16)>,
    pub grid: bool,
    pub collapsed: bool,
    pub output_preview: bool,
}
impl Studio {
    pub fn new() -> Self {
        Self {
            undo: History::default(),
            api: None,
            filter: 0,
            series: 0,
            signal: 0,
            renaming: None,
            packs: None,
            last_usb: 31,
            group: Default::default(),
            segment_count: 10,
            plans: None,
            query: String::new(),
            favorites: Favorites::load(),
            layer: 0,
            envelope: None,
            knot: None,
            brush: [255, 111, 62],
            second: [0, 214, 226],
            erase: false,
            point: 0,
            snap: false,
            solo: true,
            hidden: 0,
            expanded_device: None,
            layout_hover: None,
            deselected: false,
            tones: false,
            trimming: false,
            hues: [None; 2],
            sources: false,
            capture_permission: None,
            grid: false,
            collapsed: false,
            output_preview: false,
        }
    }
    pub fn matches(&self) -> Vec<usize> {
        static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        let q = fold(&self.query);
        let names = (!q.is_empty())
            .then(|| NAMES.get_or_init(|| SCENES.iter().map(|s| fold(s.name())).collect()));
        SCENES
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                if s.retired() {
                    return None;
                }
                let group = match s {
                    Scene::Audio | Scene::Screen | Scene::Heat => 2,
                    Scene::Solid | Scene::Gradient => 4,
                    _ => 3,
                };
                let filter = match self.filter {
                    0 => true,
                    1 => self.favorites.contains(i),
                    f => f == group,
                };
                (filter
                    && (self.series == 0 || self.series == series(i))
                    && names.is_none_or(|all| {
                        all[i].contains(&q)
                            || (crate::i18n::current() != 0
                                && fold(&crate::i18n::tr(s.name())).contains(&q))
                    }))
                .then_some(i)
            })
            .collect()
    }
}
pub(super) fn fold(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'å' | 'ă' | 'ą' | 'ạ'..='ặ' => 'a',
            'é' | 'ê' | 'è' | 'ë' | 'ę' | 'ẹ'..='ệ' => 'e',
            'ï' | 'î' | 'í' | 'ì' | 'ı' | 'ĩ' | 'ỉ' | 'ị' => 'i',
            'ù' | 'ü' | 'û' | 'ú' | 'ũ' | 'ư' | 'ụ'..='ự' => 'u',
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'ø' | 'ơ' | 'ọ'..='ợ' => 'o',
            'ç' | 'ć' | 'č' => 'c',
            'ñ' | 'ń' => 'n',
            'š' | 'ś' | 'ş' => 's',
            'đ' => 'd',
            'ğ' => 'g',
            'ł' => 'l',
            'ź' | 'ż' | 'ž' => 'z',
            'ý' | 'ỳ'..='ỹ' => 'y',
            c => c,
        })
        .collect()
}
pub fn settle(d: &mut Desk) {
    d.studio.layer = d.studio.layer.min(d.look.layers.len().saturating_sub(1));
    if let Some(idx) = d.studio.envelope {
        if let Some(layer) = d.look.layers.get(d.studio.layer) {
            let idx = idx.min(layer.links.len().saturating_sub(1));
            d.studio.envelope = Some(idx);
            d.studio.knot = d.studio.knot.filter(|&key| {
                layer
                    .links
                    .get(idx)
                    .is_some_and(|link| key < link.keys.len())
            });
        } else {
            d.studio.envelope = None;
            d.studio.knot = None;
        }
    }
    d.studio.point = d
        .studio
        .point
        .min(crate::paint::limit(d.key()).saturating_sub(1));
}
pub fn undo(hwnd: HWND, d: &mut Desk, v: &View, redo: bool) -> Result<(), String> {
    d.studio.undo.end(&d.look);
    let mut choice = if redo {
        d.studio.undo.next.pop()
    } else {
        d.studio.undo.back.pop_back()
    }
    .ok_or("Aucune modification.")?;
    if choice.scene == d.look.scene {
        std::mem::swap(&mut d.look, &mut choice);
        d.playlist = false;
        actions::apply(d);
    } else {
        let result = actions::select(hwnd, d, v, &mut choice, true);
        if !matches!(result, Ok(true)) {
            // Sur refus ou erreur, la destination reste disponible dans sa pile d’origine.
            d.studio.undo.restore(redo, choice);
            return result.map(|_| ());
        }
    }
    d.studio.undo.restore(!redo, choice);
    d.note = state_label(redo, "Modification rétablie.", "Modification annulée.").into();
    settle(d);
    Ok(())
}
pub fn poll_api(hwnd: HWND, d: &mut Desk) {
    let Some(mut api) = d.studio.api.take() else {
        return;
    };
    api.poll(|cmd| {
        let v = snapshot();
        #[cfg(feature = "mobile-studio-remote")]
        reconcile_mobile(d, &v);
        reject_if(
            v.in_queue && cmd != local_api::Command::Status,
            "Attends la fin de la commande en cours.",
        )?;
        if !matches!(cmd, local_api::Command::Status | local_api::Command::Pause)
            && (v.pending
                || v.paused
                || v.restoration.is_some()
                || v.scene.needs_consent()
                || d.look.scene.needs_consent()
                || d.drag.is_some()
                || d.studio.undo.gesture.is_some())
        {
            return Err("Commande indisponible.".into());
        }
        match cmd {
            local_api::Command::Status => (),
            local_api::Command::Pause => {
                d.stop_aux();
                if !v.paused || v.pending {
                    d.playlist = false;
                    command(Command::Pause);
                }
            }
            local_api::Command::Scene(scene) | local_api::Command::SceneAt(scene, _) => {
                let mut look = d.look.clone();
                look.scene = scene;
                if let local_api::Command::SceneAt(_, level) = cmd {
                    look.level = level;
                }
                actions::choose(hwnd, d, &v, look, false)?;
                d.playlist = false;
            }
            local_api::Command::Brightness(level) => {
                d.look.level = level;
                actions::apply(d)
            }
            local_api::Command::Color(color) | local_api::Command::ColorAt(color, _) => {
                let mut look = d.look.clone();
                look.scene = Scene::Solid;
                if let local_api::Command::ColorAt(_, level) = cmd {
                    look.level = level;
                }
                look.first = color;
                look.second = color;
                look.overlay = None;
                look.layers.clear();
                actions::choose(hwnd, d, &v, look, false)?;
                d.playlist = false;
            }
        }
        Ok(local_api::Status {
            scene: d.look.scene,
            brightness: d.look.level,
            paused: v.paused || matches!(cmd, local_api::Command::Pause),
        })
    });
    d.studio.api = Some(api)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_drag_is_a_single_undo_step_and_an_edit_clears_redo() {
        let mut h = History::default();
        let mut look = Look::default();
        h.begin(&look);
        for i in 1..70 {
            let before = look.clone();
            look.level = i;
            h.push(before, &look)
        }
        h.end(&look);
        assert_eq!(h.back.len(), 1);
        assert_eq!(h.back.back().unwrap().level, 100);
        h.next.push(look.clone());
        h.push(look.clone(), &look);
        assert_eq!(h.next.len(), 1);
        h.push(Look::default(), &look);
        assert!(h.next.is_empty())
    }
    #[test]
    fn fixed_cover_is_true_to_color_and_breathing_uses_both_selected_colors() {
        let mut l = Look::default();
        l.first = [252, 0, 0];
        l.second = [0, 232, 0];
        let fixed = cards::cover(&l, Scene::Solid);
        let breathe = cards::cover(&l, Scene::Breathe);
        assert!(fixed.iter().all(|v| *v == l.first));
        assert!(breathe.iter().any(|v| v[1] > 100 && v[0] < 32));
        assert!(breathe.iter().any(|v| v[0] > 100 && v[1] < 32));
    }
    #[test]
    fn catalogue_covers_every_collection_and_has_unique_searchable_names() {
        let mut names = std::collections::HashMap::new();
        let mut counts = vec![0; SERIES.len()];
        for (i, scene) in SCENES
            .iter()
            .enumerate()
            .filter(|(_, scene)| !scene.retired())
        {
            let name = fold(scene.name());
            assert!(!name.is_empty());
            if let Some(older) = names.insert(name, i) {
                panic!(
                    "{} shares its name with scenes {} and {}",
                    scene.name(),
                    older,
                    i
                );
            }
            counts[series(i)] += 1;
        }
        assert_eq!(counts, [0, 14, 31, 28, 30, 30, 30, 30, 30, 30]);
    }
    #[test]
    fn selecting_an_art_collection_never_reorders_profile_or_favorite_indices() {
        let mut s = Studio::new();
        s.series = 2;
        let first = s.matches();
        assert!(first.contains(&17) && !first.contains(&0));
        assert_eq!(SCENES[first[0]].name(), "Plasma");
        s.series = 3;
        assert_eq!(s.matches().len(), 28);
        s.series = 0;
        let visible = s.matches();
        assert_eq!(visible.len(), SCENES.len() - 3);
        for removed in [Scene::Camera, Scene::Game, Scene::Timeline] {
            assert!(!visible.contains(&removed.index()));
        }
        assert!(visible.windows(2).all(|w| w[0] < w[1]));
    }
    #[test]
    fn localized_search_also_matches_the_original_scene_without_reordering() {
        let mut s = Studio::new();
        s.query = "Aurore boréale".into();
        assert_eq!(s.matches(), vec![1]);
        crate::i18n::test_language("ja");
        assert_eq!(s.matches(), vec![1]);
        s.query = "オーロラ".into();
        assert!(s.matches().contains(&1));
        crate::i18n::test_language("fr");
        assert!(s.matches().is_empty());
    }
    #[test]
    fn filtering_in_french_accepts_plain_keyboard_input() {
        assert_eq!(fold(" ÉCRãn "), "ecrãn");
        let mut s = Studio::new();
        s.query = "ecran".into();
        assert_eq!(s.matches(), vec![0]);
        s.query = "AURORE BOREALE".into();
        assert_eq!(s.matches(), vec![1]);
        s.filter = 2;
        assert!(s.matches().is_empty())
    }
}
