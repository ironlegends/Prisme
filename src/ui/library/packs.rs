//! Parcours et application des packs d’effets.
use super::*;
use crate::engine::{HEIGHT, PIXELS, WIDTH};
use crate::studio::packs::{Effect, Pack, SUFFIX};
use std::time::{Duration, Instant};

const PAGE: usize = 4;
const CLOSED: &str = "Contrôle indisponible.";
const LIB_ERROR: &str = "Profils ou macros illisibles. Fichiers conservés.";

pub(in crate::ui) struct Browser {
    pack: Pack,
    selected: usize,
    preview: Look,
    thumbs: Vec<Vec<Color>>,
    started: Instant,
    paused: Option<(Duration, Vec<Color>)>,
}

fn frame_at(look: &Look, ms: u64) -> Vec<Color> {
    let seconds = ms as f32 / 1000.;
    let mut pixels = vec![[0; 3]; PIXELS];
    look.draw(seconds, &mut pixels);
    look.compose_layers(seconds, &mut pixels, None);
    pixels
}

fn thumbnail(item: &Effect) -> Result<Vec<Color>, String> {
    let image = frame_at(&item.apply(&Look::default())?, 1700);
    Ok((0..800)
        .map(|i| image[(i / 40 * 5 + 2) * WIDTH + i % 40 * 4 + 2])
        .collect())
}

impl Browser {
    fn new(pack: Pack) -> Result<Self, String> {
        let mut browser = Self {
            pack,
            selected: 0,
            preview: Look::default(),
            thumbs: Vec::new(),
            started: Instant::now(),
            paused: None,
        };
        browser.select(0)?;
        Ok(browser)
    }
    fn select(&mut self, index: usize) -> Result<(), String> {
        let preview = self
            .pack
            .effects
            .get(index)
            .ok_or(CLOSED)?
            .apply(&Look::default())?;
        if self.thumbs.is_empty() || index / PAGE != self.selected / PAGE {
            self.thumbs = self
                .pack
                .effects
                .iter()
                .skip(index / PAGE * PAGE)
                .take(PAGE)
                .map(thumbnail)
                .collect::<Result<_, _>>()?;
        }
        self.selected = index;
        self.preview = preview;
        self.started = Instant::now();
        if self.paused.is_some() {
            self.paused = Some((Duration::ZERO, frame_at(&self.preview, 0)));
        }
        Ok(())
    }
    fn toggle(&mut self) {
        if let Some((held, _)) = self.paused.take() {
            self.started = Instant::now() - held;
        } else {
            let held = self.started.elapsed();
            self.paused = Some((held, frame_at(&self.preview, held.as_millis() as u64)));
        }
    }
    fn item(&self) -> &Effect {
        &self.pack.effects[self.selected]
    }
}

pub(in crate::ui) fn draw(dc: HDC, area: Area, d: &Desk) {
    if let Some(browser) = &d.studio.packs {
        let current;
        let frame = if let Some((_, frame)) = &browser.paused {
            frame
        } else {
            current = frame_at(
                &browser.preview,
                browser.started.elapsed().as_millis() as u64,
            );
            &current
        };
        image(dc, area, frame, WIDTH as i32, HEIGHT as i32);
    }
}

pub(super) fn panel(s: &mut Sheet, d: &Desk, b: &Browser) {
    let (left, right) = s.stage();
    let [x, y, w, h] = s.inspector(left, 16);
    s.panel(right);
    s.verbatim([x, y, w - 136, 36], &b.pack.name, 17, 600, INK);
    s.quiet(6001, [x + w - 124, y, 124, 36], "Retour");
    let width = w.min((h - 184) * 8 / 5);
    let height = width * 5 / 8;
    s.art(
        [
            x + (w - width) / 2,
            y + 45 + (h - 184 - height) / 2,
            width,
            height,
        ],
        Surface::Pack,
    );
    s.verbatim([x, y + h - 128, w - 140, 33], &b.item().name, 17, 600, INK);
    let item = b.item();
    let caption = format!(
        "{}   ·   {}   {}",
        item.scene.name(),
        crate::i18n::tr("Calques"),
        item.layers.len()
    );
    s.meta([x, y + h - 92, w - 140, 23], caption);
    let (play, glyph) = if b.paused.is_some() {
        ("Reprendre", "\u{E768}")
    } else {
        ("Pause", "\u{E769}")
    };
    s.ico(6016, [x + w - 94, y + h - 120, 40, 36], play, glyph);
    s.ico(
        6017,
        [x + w - 42, y + h - 120, 40, 36],
        "Rejouer",
        "\u{E72C}",
    );
    let footer = [x, y + h - 44, w, 40];
    s.primary(6005, parts(footer, 3, 0, 8), "Appliquer")
        .explain("Appliquer ces réglages aux sorties déjà actives. Ctrl + Z pour annuler.");
    s.btn(6006, parts(footer, 3, 1, 8), "Nouveau profil")
        .when(!d.lib_error && !d.rules.invalid, LIB_ERROR);
    s.btn(6007, parts(footer, 3, 2, 8), "Exporter l’effet");
    let [x, y, w, h] = inset(right, 16);
    s.buttons([x, y, w, 36], 7, [(6002, "Fjord"), (6003, "Lanterns")]);
    let files = [(6004, "Importer…"), (6009, "Exporter le pack")];
    s.buttons([x, y + 44, w, 36], 7, files);
    let page = b.selected / PAGE;
    let size = b.pack.effects.len().div_ceil(PAGE);
    let pitch = ((h - 200) / PAGE as i32).min(115);
    for (i, thumb) in b.thumbs.iter().enumerate() {
        let index = page * PAGE + i;
        let item = &b.pack.effects[index];
        s.add(
            6010 + i as u32,
            [x, y + 97 + i as i32 * pitch, w, pitch - 6],
            &item.name,
            Kind::Profile(item.scene.name().into(), thumb.clone(), index == b.selected),
        )
        .explain("Aperçu");
    }
    s.ico(6014, [x, y + h - 94, 40, 35], "Page précédente", "\u{E76B}")
        .when(page > 0, "Première page");
    s.meta(
        [x + 54, y + h - 94, w - 108, 35],
        format!("Page {} sur {}", page + 1, size),
    );
    s.ico(
        6015,
        [x + w - 40, y + h - 94, 40, 35],
        "Page suivante",
        "\u{E76C}",
    )
    .when(page + 1 < size, "Dernière page");
    s.btn(6008, [x, y + h - 44, w, 40], "Exporter la scène actuelle")
        .when(
            Pack::current("Prisme", &d.look).is_ok(),
            "Choisis un effet généré.",
        );
    s.bg = BG;
}

fn add_profile(d: &Desk, item: &Effect) -> Result<(Library, usize), String> {
    reject_if(d.lib_error || d.rules.invalid, LIB_ERROR)?;
    let mut next = d.lib.clone();
    let slot = actions::new_slot(&mut next, &d.rules);
    next.set(slot, &item.name, item.apply(&d.look)?)?;
    if next.in_playlist(slot) {
        next.toggle_playlist(slot)?;
    }
    Ok((next, slot))
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    reject_if(d.page != 9 || d.studio.renaming.is_some(), CLOSED)?;
    if id == 6000 && d.studio.packs.is_none() {
        d.studio.packs = Some(Browser::new(Pack::example(0)?)?);
        return Ok(());
    }
    let b = d.studio.packs.as_ref().ok_or(CLOSED)?;
    match id {
        6001 => d.studio.packs = None,
        6002 | 6003 => d.studio.packs = Some(Browser::new(Pack::example((id - 6002) as usize)?)?),
        6004 => {
            if let Some(path) = file_dialog::choose(hwnd, false, "Packs d’effets", SUFFIX)? {
                let pack = Pack::open(&path)?.visible();
                if !pack.effects.is_empty() {
                    d.studio.packs = Some(Browser::new(pack)?);
                }
            }
        }
        6005 => {
            if !v.playing() || v.restoration.is_some() {
                return Err("Reprends l’aperçu et attends la fin du changement de scène.".into());
            }
            let look = b.item().apply(&d.look)?;
            if (v.mode != Mode::default() || d.auxiliary_active())
                && !actions::ask(hwnd, "Prisme", "Appliquer aux sorties actives ?")
            {
                return Ok(());
            }
            actions::choose(hwnd, d, v, look, true)?;
            d.note = "Import terminé. Ctrl+Z pour annuler.".into();
        }
        6006 => {
            let (next, slot) = add_profile(d, b.item())?;
            d.lib.commit(next)?;
            d.collection = slot / 3;
            d.note = "Profil enregistré sur ce PC.".into();
        }
        6007..=6009 => {
            let pack = match id {
                6007 => b.pack.single(b.selected)?,
                6008 => Pack::current(crate::i18n::english(d.look.scene.name()), &d.look)?,
                _ => b.pack.clone(),
            };
            if let Some(path) = file_dialog::choose(hwnd, true, "Packs d’effets", SUFFIX)? {
                pack.write(&path)?;
                d.note = "Fichier exporté.".into();
            }
        }
        6010..=6017 => {
            let b = d.studio.packs.as_mut().ok_or(CLOSED)?;
            let start = b.selected / PAGE * PAGE;
            match id {
                6010..=6013 => b.select(start + (id - 6010) as usize)?,
                6014 => b.select(start.checked_sub(PAGE).ok_or(CLOSED)?)?,
                6015 => b.select(start + PAGE)?,
                6016 => b.toggle(),
                6017 => b.select(b.selected)?,
                _ => (),
            }
        }
        _ => return Err(CLOSED.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packs_every_builtin_effect_animates_and_has_an_independent_preview() {
        for i in 0..2 {
            let mut browser = Browser::new(Pack::example(i).unwrap()).unwrap();
            for index in 0..browser.pack.effects.len() {
                browser.select(index).unwrap();
                let first = frame_at(&browser.preview, 0);
                let later = frame_at(&browser.preview, 1700);
                assert!(
                    first.iter().zip(&later).filter(|(a, b)| a != b).count() > 200,
                    "{}",
                    browser.item().name
                );
            }
        }
    }

    #[test]
    fn packs_skip_existing_and_reserved_slots_and_leave_playlist_alone() {
        let mut d = Desk::new();
        d.lib = Library::default();
        d.lib_error = false;
        d.rules=Automation{layers:vec![serde_json::from_str(r#"{"rules":[{"trigger":"Clock","value":"10:00","action":{"Saved":1},"enabled":false}]}"#).unwrap()],..Default::default()};
        d.lib.set(0, "Existing", Look::default()).unwrap();
        let (next, slot) = add_profile(&d, &Pack::example(1).unwrap().effects[1]).unwrap();
        assert_eq!(slot, 2);
        assert_eq!(next.slots[0].as_ref().unwrap().name, "Existing");
        assert!(next.slots[1].is_none());
        assert_eq!(next.slots[2].as_ref().unwrap().name, "Silk market");
        assert!(next.in_playlist(0));
        assert!(!next.in_playlist(slot));
        assert!(d.lib.slots[2].is_none());
    }

    #[test]
    fn packs_pagination_preserves_literal_titles_and_apply_requires_idle_view() {
        let mut d = Desk::new();
        d.page = 9;
        d.look = Look::default();
        let mut v = View::default();
        let mut pack = Pack::example(0).unwrap();
        for name in ["Example", "Retour", "Pause"] {
            let mut copy = pack.effects[1].clone();
            copy.name = name.into();
            pack.effects.push(copy);
        }
        d.studio.packs = Some(Browser::new(pack).unwrap());
        for size in [[MIN_W, MIN_H], [1344, 836]] {
            let sheet = pages::compose(&d, &v, size);
            assert_eq!(sheet.control(6013).unwrap().title, "Retour");
            for c in sheet
                .controls
                .iter()
                .filter(|c| (6000..6100).contains(&c.id))
            {
                layout::assert_fits(c, size, sheet.page);
                layout::assert_no_overlap(&sheet, c, size);
            }
        }
        for id in [6016, 6015, 6017] {
            click(null_mut(), &mut d, &v, id).unwrap();
        }
        let b = d.studio.packs.as_ref().unwrap();
        assert_eq!(b.item().name, "Pause");
        let (held, frame) = b.paused.as_ref().unwrap();
        assert_eq!(*held, Duration::ZERO);
        assert!(frame == &frame_at(&b.preview, 0));
        assert!(click(null_mut(), &mut d, &v, 6011).is_err());
        assert!(click(null_mut(), &mut d, &v, 6015).is_err());
        for id in [6014, 6016, 6011] {
            click(null_mut(), &mut d, &v, id).unwrap();
        }
        let old = d.look.clone();
        v.pending = true;
        assert!(click(null_mut(), &mut d, &v, 6005).is_err());
        v.pending = false;
        v.paused = true;
        assert!(click(null_mut(), &mut d, &v, 6005).is_err());
        assert_eq!(d.look, old);
        v.paused = false;
        click(null_mut(), &mut d, &v, 6005).unwrap();
        assert_eq!(d.look.scene, Scene::Ocean);
        assert_eq!(d.look.layers.len(), 1);
        assert_eq!(d.look.level, old.level);
    }

    #[test]
    fn packs_browse_two_builtin_collections_and_change_selection_without_output() {
        let mut d = Desk::new();
        d.page = 9;
        d.look = Look::default();
        d.lib = Library::default();
        let v = View::default();
        let look = d.look.clone();
        let mode = d.mode;
        let controls = pages::compose(&d, &v, [MIN_W, MIN_H]);
        assert!(controls.control(6000).is_some_and(|c| c.enabled));
        for id in [6000, 6003, 6011, 6002, 6011] {
            fields::click(null_mut(), &mut d, &v, id).unwrap();
            let sheet = pages::compose(&d, &v, [MIN_W, MIN_H]);
            assert!(sheet.control(6001).is_some_and(|c| c.enabled));
            assert!(sheet.control(6005).is_some_and(|c| c.enabled));
            assert_eq!(d.look, look);
            assert_eq!(d.mode, mode);
            assert!(d.lib.slots.iter().all(Option::is_none));
        }
        fields::click(null_mut(), &mut d, &v, 6001).unwrap();
        assert!(d.studio.packs.is_none());
        assert!(fields::click(null_mut(), &mut d, &v, 6005).is_err());
        assert_eq!(d.look, look);
    }
}
