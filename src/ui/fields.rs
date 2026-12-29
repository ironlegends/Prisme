//! Réglages d’un effet et choix de l’écran source.
//! Les sélecteurs donnent une valeur absolue. Changer une sortie ne l’active jamais.
use super::*;
use crate::{
    art::{Art, STYLES},
    studio::PALETTES,
};
use std::time::{Duration, Instant};

pub(super) fn sources() -> Vec<[i32; 4]> {
    match crate::capture::display_bounds() {
        Ok(bounds) if !bounds.is_empty() => bounds,
        // Quand DXGI est indisponible, seule la source principale a un repli GDI.
        _ => gdi_monitors().into_iter().take(1).collect(),
    }
}

pub(super) fn output_bounds() -> Vec<[i32; 4]> {
    output_order(
        crate::capture::display_bounds().unwrap_or_default(),
        gdi_monitors,
    )
}

fn output_order(dxgi: Vec<[i32; 4]>, gdi: impl FnOnce() -> Vec<[i32; 4]>) -> Vec<[i32; 4]> {
    if dxgi.is_empty() { gdi() } else { dxgi }
}

fn screen_labels(screens: &[[i32; 4]]) -> Vec<String> {
    let Some(&[_, _, width, height]) = screens
        .iter()
        .find(|s| s[0] == 0 && s[1] == 0)
        .or_else(|| screens.first())
    else {
        return Vec::new();
    };
    screens
        .iter()
        .enumerate()
        .map(|(i, &[x, y, w, h])| {
            let position = if (x, y) == (0, 0) {
                "Principal"
            } else if x + w <= 0 {
                "À gauche"
            } else if x >= width {
                "À droite"
            } else if y + h <= 0 {
                "Au-dessus"
            } else if y >= height {
                "En dessous"
            } else {
                "En miroir"
            };
            format!("Écran {}   ·   {}   ·   {} × {}", i + 1, position, w, h)
        })
        .collect()
}

pub(super) fn choose_screen(
    hwnd: HWND,
    id: u32,
    current: Option<usize>,
) -> Result<Option<usize>, String> {
    let epoch = crate::desktop::output_epoch();
    let enumerate = if id == 510 { output_bounds } else { sources };
    let screens = enumerate();
    let mut labels = screen_labels(&screens);
    if id != 510 {
        labels.truncate(16);
    }
    match picker::screen_list(hwnd, id, &labels, current, &screens[..labels.len()]) {
        Some(_) if epoch != crate::desktop::output_epoch() => {
            Err("La disposition des écrans a changé. Choisis à nouveau l’écran.".into())
        }
        Some(i) => checked_screen(&screens, &enumerate(), i).map(Some),
        None => Ok(None),
    }
}

fn checked_screen(before: &[[i32; 4]], after: &[[i32; 4]], i: usize) -> Result<usize, String> {
    if before != after || i >= after.len() {
        return Err("La disposition des écrans a changé. Choisis à nouveau l’écran.".into());
    }
    Ok(i)
}

#[cfg(test)]
const PRIMARY: [i32; 4] = [0, 0, 1080, 1920];
#[cfg(test)]
const RIGHT: [i32; 4] = [1080, 1200, 1600, 900];
#[cfg(test)]
const LEFT: [i32; 4] = [-1920, -120, 1920, 1080];

#[test]
fn display_order_output_keeps_the_capture_index_for_three_displays() {
    let dxgi = vec![PRIMARY, RIGHT, LEFT];
    let output = output_order(dxgi.clone(), || vec![PRIMARY, LEFT, RIGHT]);
    assert_eq!(output, dxgi);
}

#[test]
fn display_order_selection_requires_the_same_topology() {
    let before = [PRIMARY, RIGHT, LEFT];
    assert_eq!(checked_screen(&before, &before, 1), Ok(1));
    assert!(checked_screen(&before, &[PRIMARY, LEFT, RIGHT], 1).is_err());
    assert!(checked_screen(&before, &[PRIMARY, RIGHT], 1).is_err());
}

#[test]
fn display_order_labels_use_primary_edges_with_offset_neighbours() {
    let labels = screen_labels(&[PRIMARY, RIGHT, LEFT, [120, 1920, 1280, 720]]);
    assert!(labels[1].contains("À droite"), "{}", labels[1]);
    assert!(labels[2].contains("À gauche"));
    assert!(labels[3].contains("En dessous"));
}

#[test]
fn display_labels_keep_capture_ids_when_the_primary_is_not_first() {
    let list = screen_labels(&[RIGHT, LEFT, PRIMARY, [150, 1920, 1440, 900]]);
    assert!(list[0].contains("Écran 1") && list[0].contains("À droite"));
    assert!(list[2].contains("Écran 3") && list[2].contains("Principal"));
    assert!(list[3].contains("En dessous"));
}

fn palette(l: &Look) -> Option<usize> {
    PALETTES.iter().position(|a| a.1 == [l.first, l.second])
}
pub fn palette_label(l: &Look) -> &'static str {
    palette(l).map_or("Palette personnalisée", |i| PALETTES[i].0)
}
const AXES: [&str; 2] = ["Horizontale", "Verticale"];
pub(super) fn axis(s: &mut Sheet, a: Area, l: &Look) {
    s.combo(408, a, "Orientation", AXES[usize::from(l.vertical)]);
}
pub(super) fn rate(s: &mut Sheet, a: Area, fps: i32) {
    s.fader(410, a, "Cadence", Value::new(fps, 1, 60, " i/s"));
}

pub const BLEND: [&str; 4] = ["Normal", "Ajout", "Produit", "Écran"];
pub fn style_index(current: Option<Art>) -> usize {
    STYLES
        .iter()
        .position(|&a| Some(a) == current)
        .map_or(0, |i| i + 1)
}
// Annuler le menu et sélectionner le premier choix (sans motif) sont deux actions distinctes.
pub fn choose_style(hwnd: HWND, id: u32, name: &str, current: Option<Art>) -> Option<Option<Art>> {
    let labels: Vec<_> = std::iter::once(name)
        .chain(STYLES.iter().map(|a| a.name()))
        .collect();
    native::menu(hwnd, id, &labels, Some(style_index(current)))
        .map(|i| i.checked_sub(1).map(|j| STYLES[j]))
}
fn scene(hwnd: HWND, d: &mut Desk, v: &View, i: usize) -> Result<(), String> {
    let scene = *SCENES.get(i).ok_or("Scène absente")?;
    actions::choose(hwnd, d, v, d.look.with_scene(scene), true)
}
fn favorite(d: &mut Desk, i: usize) -> Result<(), String> {
    let scene = SCENES.get(i).ok_or("Scène absente")?;
    if scene.retired() {
        return Ok(());
    }
    let name = scene.name();
    d.note = if d.studio.favorites.toggle(i)? {
        format!("{name} · Ajoutée aux favoris")
    } else {
        format!("{name} · Retirée des favoris")
    };
    Ok(())
}
// Les sélections n’activent que le réglage choisi. Annuler ne renvoie aucune commande.
fn appearance(hwnd: HWND, l: &mut Look, id: u32) -> Option<()> {
    match id {
        407 => {
            let i = native::menu(hwnd, id, &PALETTES.map(|p| p.0), palette(l))?;
            [l.first, l.second] = PALETTES[i].1;
        }
        408 => l.vertical = native::choose_index(hwnd, id, &AXES, l.vertical.into())? == 1,
        409 => {
            let names: [_; 24] = std::array::from_fn(|i| sound::name(i as u8));
            l.visual = native::choose_index(hwnd, id, &names, l.visual)?;
        }
        800..=802 => l.motion.mode = editors::MODES[(id - 800) as usize].0,
        804 | 805 => {
            let m = &mut l.motion;
            actions::pick_pair(hwnd, id == 804, &mut m.first, &mut m.second).then_some(())?;
        }
        808 => l.motion = Default::default(),
        _ => return None,
    }
    Some(())
}

fn filter(hwnd: HWND, d: &mut Desk, id: u32) {
    let studio = &mut d.studio;
    if id == 436 {
        let Some(series) = native::menu(hwnd, id, &workbench::SERIES, Some(studio.series)) else {
            return;
        };
        studio.series = series;
        studio.filter = usize::from(studio.filter == 1);
    } else {
        studio.filter = if id == 435 { 0 } else { (id - 430) as usize };
        if studio.filter != 1 {
            studio.series = 0;
        }
    }
    d.gallery = 0;
    if id == 435 {
        studio.query.clear();
        actions::set_edit(hwnd, 207, "");
    }
}

fn choose_source(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    let current = d.capture(v).map(|p| p.display as usize);
    if let Some(i) = choose_screen(hwnd, id, current)? {
        let mut look = d.look.clone();
        look.display = Some(i as u32);
        if !look.scene.uses_screen() {
            look.scene = Scene::Screen;
        }
        actions::choose(hwnd, d, v, look, true)?;
        d.note = format!("Source de l’éclairage    ·    Écran {}", i + 1);
    }
    Ok(())
}

pub fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    devices::settle(d, v);
    if let Some(page) = shell::destination(id) {
        // Les raccourcis historiques effacent le message même hors de la fenêtre principale.
        if matches!(id, 20..=29 | 171 | 326 | 327) {
            d.note.clear();
        }
        actions::navigate(d, page);
        return Ok(());
    }
    match id {
        401 | 402 => workbench::undo(hwnd, d, v, id == 402),
        403 if d.page != 2 => {
            actions::navigate(d, 9);
            d.note = String::from(
                "Nomme le profil, puis enregistre-le dans un emplacement libre ou remplace un profil.",
            );
            Ok(())
        }
        403 | 479 | 811..=816 => plans::click(hwnd, d, v, id),
        405 | 925 => {
            let list: Vec<_> = SCENES.into_iter().filter(|s| !s.retired()).collect();
            let Some(scene) = native::choose(hwnd, id, &list, d.look.scene, Scene::name) else {
                return Ok(());
            };
            actions::choose(hwnd, d, v, d.look.with_scene(scene), true)
        }
        406 | 921 => choose_source(hwnd, d, v, id),
        407..=409 | 800..=802 | 804 | 805 | 808 => {
            if appearance(hwnd, &mut d.look, id).is_some() {
                actions::apply(d)
            }
            Ok(())
        }
        922..=924 => shell::navigate(hwnd, d, id),
        927 => {
            d.shuffle = !d.shuffle;
            d.note = state_label(
                d.shuffle,
                "Lecture aléatoire activée pour les profils.",
                "Lecture des profils dans l’ordre.",
            )
            .into();
            Ok(())
        }
        928 => {
            d.studio.output_preview = !d.studio.output_preview;
            Ok(())
        }
        420 => favorite(d, d.look.scene.index()),
        427..=429 => devices::group(d, v, id),
        806 => scene(hwnd, d, v, Scene::Screen.index()),
        430..=436 => {
            filter(hwnd, d, id);
            Ok(())
        }
        1000..=1999 => scene(hwnd, d, v, (id - 1000) as usize),
        2000..=2999 => favorite(d, (id - 2000) as usize),
        172 | 173 => {
            let n = pages::page_size(&current_sheet());
            let max = d.studio.matches().len().div_ceil(n).saturating_sub(1);
            d.gallery = d
                .gallery
                .min(max)
                .saturating_add_signed(if id == 173 { 1 } else { -1 })
                .min(max);
            Ok(())
        }
        900..=918 | 6100..=6101 => sound::click(hwnd, d, v, id),
        6300..=6305 | 6307 => dashboard::click(d, id),
        5204..=5215
        | 5220..=5299
        | 11
        | 440..=478
        | 840..=847
        | 850..=857
        | 890
        | 891
        | 932..=935
        | 940..=947
        | 950..=957
        | 6403..=6414
        | 6423..=6434 => devices::click(hwnd, d, v, id),
        5800..=5999 => lan::click(hwnd, d, v, id),
        480..=509 | 5600..=5699 => layers::click(hwnd, d, id),
        4200..=4216 | 4900..=4999 => settings::click(hwnd, d, v, id),
        540..=559
        | 830..=839
        | 4100..=4199
        | 4250..=4255
        | 4260..=4267
        | 6500..=6575
        | 6600..=6659
        | 4300..=4425
        | 4450..=4459
        | 4500..=4645
        | 4700..=4899 => instruments::click(hwnd, d, id),
        560..=599 | 870..=881 | 5400..=5599 | 6000..=6099 => library::click(hwnd, d, v, id),
        104 => {
            if actions::ask(
                hwnd,
                "Prisme · Historique",
                "Effacer les relevés enregistrés en mémoire ? Les fichiers CSV seront conservés.",
            ) {
                dashboard::click(d, id)?
            }
            Ok(())
        }
        _ => actions::click(hwnd, d, v, id),
    }
}
// Un réglage partagé entre éditeurs garde le même champ, les mêmes bornes
// et la même écriture, même si le second contrôle a son propre identifiant.
pub(super) fn grade(l: &Look) -> [Binding<Look>; 6] {
    [
        bind!(304, "Exposition", l.grade.exposure, 0, 200, " %"),
        bind!(306, "Contraste", l.grade.contrast, 0, 200, " %"),
        bind!(308, "Saturation", l.grade.tint.saturation, 0, 200, " %"),
        bind!(310, "Teinte", l.grade.tint.hue, -180, 180, "°"),
        bind!(312, "Gamma", l.grade.gamma, 30, 300, "", 2),
        bind!(314, "Noir", l.grade.black, 0, 80, ""),
    ]
}
pub(super) fn base(l: &Look) -> [Binding<Look>; 2] {
    [
        bind!(318, "Opacité", l.opacity, 0, 100, " %"),
        bind!(322, "Vitesse", l.speed, 0, 100, " %"),
    ]
}
pub(super) fn motion(l: &Look) -> [Binding<Look>; 3] {
    [
        bind!(803, "Sensibilité", l.motion.sensitivity, 0, 100, " %"),
        bind!(6105, "Rayon", l.motion.radius, 50, 200, " %"),
        bind!(6106, "Déclin", l.motion.fade_ms, 50, 1000, " ms"),
    ]
}

pub(super) fn lighting(l: &Look) -> [Binding<Look>; 3] {
    let [mut exposure, _, mut saturation, ..] = grade(l);
    let [_, mut speed] = base(l);
    [speed.id, saturation.id, exposure.id] = [411, 414, 415];
    [speed, saturation, exposure]
}

pub(super) fn correction(l: &Look, id: u32) -> Option<Binding<Look>> {
    grade(l).into_iter().chain(base(l)).find(|p| p.id == id)
}

pub fn change(d: &mut Desk, v: &View, id: u32, n: i32) -> Result<(), String> {
    devices::settle(d, v);
    match id {
        6200..=6205 => pigments::change(d, id, n),
        400 => update(d, |l| &mut l.level, n as u8),
        910..=912 => update(d, |l| &mut l.audio_gains[(id - 910) as usize], n as u8),
        6102..=6104 => sound::change(d, v, id, n),
        6306 => dashboard::threshold(d, n),
        410 => update(d, |l| &mut l.fps, Some(n as u32)),
        412 => update(d, |l| &mut l.smoothing, Some(n as u8)),
        413 => update(d, |l| &mut l.blur, Some(n as u8)),
        416 => update(d, |l| &mut l.cold, n as u8),
        417 => update(d, |l| &mut l.hot, n as u8),
        440..=479 | 930 | 931 | 5200..=5203 | 5220..=5299 => devices::change(d, v, id, n),
        5400..=5599 => library::change(d, id, n),
        480..=509 | 5600..=5699 => layers::change(d, id, n),
        540..=559
        | 4180..=4189
        | 6530..=6535
        | 4340..=4345
        | 4400..=4405
        | 4452..=4453
        | 4500..=4645
        | 4700..=4899 => instruments::change(d, id, n),
        161 => {
            d.interval = n as u64;
            d.next = Instant::now() + Duration::from_secs(d.interval);
            Ok(())
        }
        _ => {
            let l = &d.look;
            let p = correction(l, id)
                .or_else(|| {
                    motion(l)
                        .into_iter()
                        .chain(lighting(l))
                        .find(|p| p.id == id)
                })
                .ok_or("Commande indisponible.")?;
            (p.write)(&mut d.look, n);
            validate(d, |l| (p.write)(l, p.raw))
        }
    }
}

// La validation porte sur tout le profil. Seul le champ modifié doit être restauré.
fn update<T>(d: &mut Desk, field: impl Fn(&mut Look) -> &mut T, value: T) -> Result<(), String> {
    let previous = std::mem::replace(field(&mut d.look), value);
    validate(d, |l| *field(l) = previous)
}

fn validate(d: &mut Desk, rollback: impl FnOnce(&mut Look)) -> Result<(), String> {
    if !d.look.valid() {
        rollback(&mut d.look);
        return Err("Valeur incompatible avec ce profil.".into());
    }
    actions::apply(d);
    Ok(())
}
pub fn pointer(d: &mut Desk, v: &View, s: &Sheet, pt: Pt, first: bool) {
    if s.page != d.page {
        return;
    }
    if first {
        d.drag = None;
    }
    match d.page {
        2 | 15 => devices::pointer(d, v, s, pt, first),
        4 | 5 => instruments::pointer(d, s, pt, first),
        14 => layers::pointer(d, s, pt, first),
        13 => editors::pointer(d, s, pt, first),
        _ => (),
    }
}
pub fn percent(start: Pt, end: Pt, [x, y, w, h]: Area) -> [u8; 4] {
    let span = |a: i32, b: i32, o: i32, s: i32| {
        let low = ((a.min(b) - o) * 100 / s.max(1)).clamp(0, 99);
        let high = (((a.max(b) - o) * 100 + s - 1) / s.max(1)).clamp(low + 1, 100);
        [low as u8, (high - low) as u8]
    };
    let [u, r] = span(start[0], end[0], x, w);
    let [v, b] = span(start[1], end[1], y, h);
    [u, v, r, b]
}
pub fn crop(dc: HDC, [x, y, w, h]: Area, mask: [u8; 4], scale: [i32; 2], ink: u32) {
    let [a, b, c, d] = mask.map(i32::from);
    let p = pages::corners([
        x + w * a / scale[0],
        y + h * b / scale[1],
        (w * c / scale[0]).max(3),
        (h * d / scale[1]).max(3),
    ]);
    pages::outline(dc, p, 4, BG);
    pages::outline(dc, p, 2, ink);
    for [x, y] in p {
        frame(dc, [x - 4, y - 4, 8, 8], 2, INK, BG)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grade_shortcuts_and_continuous_inputs_keep_the_same_bounds() {
        let mut d = Desk::new();
        d.page = 13;
        d.look = Look::default();
        let v = View::default();
        let button = |d: &mut Desk, id| click(std::ptr::null_mut(), d, &v, id).unwrap();
        for id in [304, 306, 308, 310, 312, 314, 318, 322] {
            let read = |d: &Desk| {
                pages::compose(d, &v, [WIDTH, HEIGHT])
                    .control(id)
                    .unwrap()
                    .range()
                    .unwrap()
            };
            let range = read(&d);
            for (edge, action, undo) in [(range.hi, id + 1, id), (range.lo, id, id + 1)] {
                change(&mut d, &v, id, edge).unwrap();
                let previous = d.look.clone();
                button(&mut d, action);
                assert_eq!(d.look, previous);
                button(&mut d, undo);
                assert_eq!(
                    (read(&d).current - edge).abs(),
                    if id == 314 { 2 } else { 5 }
                );
                button(&mut d, action);
                assert_eq!(d.look, previous);
            }
        }
    }

    #[test]
    fn aliases_share_render_and_effect_values_without_touching_other_properties() {
        let v = View::default();
        let mut d = Desk::new();
        d.look = Look::default();
        let shown = |d: &Desk, id| {
            pages::compose(d, &v, [WIDTH, HEIGHT])
                .control(id)
                .unwrap()
                .range()
                .unwrap()
        };
        for (id, alias, scene) in [
            (304, 415, Scene::Solid),
            (308, 414, Scene::Gradient),
            (322, 411, Scene::Breathe),
        ] {
            d.look.scene = scene;
            let mut expected = d.look.clone();
            for (from, page, to, value) in [(alias, 13, id, 47), (id, 0, alias, 86)] {
                change(&mut d, &v, from, value).unwrap();
                match id {
                    304 => expected.grade.exposure = value as u8,
                    308 => expected.grade.tint.saturation = value as u8,
                    _ => expected.speed = value as u8,
                }
                assert_eq!(d.look, expected);
                d.page = page;
                assert_eq!(shown(&d, to).current, value);
            }
        }
    }

    #[test]
    fn crop_is_editable_before_a_new_raw_frame_arrives_without_unpausing_the_source() {
        for paused in [false, true] {
            let mut d = Desk::new();
            d.page = 13;
            d.original = true;
            d.look.scene = Scene::Screen;
            let mut v = View::default();
            v.scene = Scene::Screen;
            v.paused = paused;
            let s = pages::compose(&d, &v, [1344, 836]);
            assert!(v.raw_preview.is_empty());
            let start = [310, 155];
            pointer(&mut d, &v, &s, start, true);
            pointer(&mut d, &v, &s, start, false);
            assert_eq!(d.look.grade.crop, [0, 0, 100, 100]);
            pointer(&mut d, &v, &s, [757, 480], false);
            assert!((55..75).contains(&d.look.grade.crop[2]));
            assert_eq!(d.look.scene, Scene::Screen);
            assert_eq!(v.paused, paused);
        }
    }
    #[test]
    fn crop_in_both_directions_stays_on_canvas() {
        let r = [110, 90, 500, 300];
        assert_eq!(percent([120, 120], [560, 240], r), [2, 10, 88, 40]);
        assert_eq!(percent([690, 480], [0, 0], r), [0, 0, 100, 100]);
        assert_eq!(percent([610, 390], [610, 390], r), [99, 99, 1, 1])
    }
}
