//! Effet des clics et des raccourcis : effets, profils, lecture et navigation.
use super::*;
use crate::rules::{Action, Book, Matcher, Rule};
use std::time::{Duration, Instant};
mod automation;
use automation::rule_click;
#[cfg(any(test, feature = "mobile-trust-rgb-owner"))]
pub(super) use automation::save_draft;
#[cfg(test)]
use automation::schedule;
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(super) use automation::{PAUSED, enable_rules, try_rule};
pub use automation::{advance, disable_rules, prepare_scan, tick};

pub(super) fn ask(hwnd: HWND, caption: &str, message: &str) -> bool {
    let before = crate::desktop::output_epoch();
    unsafe {
        MessageBoxW(
            hwnd,
            wide(&crate::i18n::tr(message)).as_ptr(),
            wide(&crate::i18n::tr(caption)).as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
            && before == crate::desktop::output_epoch()
    }
}

pub(super) fn edit(hwnd: HWND, id: i32) -> String {
    let mut bytes = [0u16; 300];
    let len = unsafe { GetDlgItemTextW(hwnd, id, bytes.as_mut_ptr(), 300) };
    String::from_utf16_lossy(&bytes[..len as usize])
        .trim()
        .into()
}

pub(super) fn set_edit(hwnd: HWND, id: i32, value: &str) {
    // SAFETY: le tampon UTF-16 reste valide pendant l’envoi synchrone au contrôle.
    unsafe {
        SetDlgItemTextW(hwnd, id, wide(value).as_ptr());
    }
}

pub(super) fn pick(hwnd: HWND, c: Color) -> Option<Color> {
    picker::color_dialog(hwnd, c)
}

pub(super) fn pick_pair(hwnd: HWND, first: bool, a: &mut Color, b: &mut Color) -> bool {
    let target = if first { a } else { b };
    let Some(value) = pick(hwnd, *target) else {
        return false;
    };
    *target = value;
    true
}

pub(super) fn for_runtime(d: &Desk) -> Box<Look> {
    let mut look = d.look.clone();
    look.sampling.permission = d.studio.capture_permission;
    Box::new(look)
}

pub fn apply(d: &Desk) {
    if !d.look.scene.retired() {
        command(Command::Apply(for_runtime(d), false));
    }
}

pub(super) fn choose(
    hwnd: HWND,
    d: &mut Desk,
    v: &View,
    mut look: Look,
    manual: bool,
) -> Result<(), String> {
    select(hwnd, d, v, &mut look, manual).map(|_| ())
}

// Distinguer le refus d’accès d’un chargement effectif avant de changer le nom,
// la page ou la position dans la collection.
// En cas de succès, restituer le profil précédent permet de l’annuler sans le recopier.
pub(super) fn select(
    hwnd: HWND,
    d: &mut Desk,
    v: &View,
    look: &mut Look,
    manual: bool,
) -> Result<bool, String> {
    if look.scene.retired() {
        return Ok(false);
    }
    if cfg!(feature = "mobile-studio-pilot") && !crate::local_api::public_scene(look.scene) {
        return Err("Le pilote mobile n’affiche que les scènes d’aperçu publiques.".into());
    }
    reject_if(!look.valid(), "Réglages invalides")?;
    reject_if(
        !manual && look.scene.needs_consent(),
        "Sélection manuelle requise pour cette source.",
    )?;
    let request_epoch = crate::desktop::output_epoch();
    let consent = look.scene.needs_consent() && look.scene != v.scene;
    if consent {
        reject_if(
            v.paused,
            "Reprends l’aperçu avant de sélectionner cette source.",
        )?;
        let text = "Analyser la sortie audio Windows pour l’éclairage ?\n\nL’analyse reste en mémoire et exclut l’entrée micro. Elle reste active quand la fenêtre est réduite. Pause ou un autre effet l’arrête.";
        if !ask(hwnd, "Prisme · Source locale", text) {
            return Ok(false);
        }
    }
    if manual {
        d.playlist = false;
    }
    std::mem::swap(&mut d.look, look);
    workbench::settle(d);
    command_at(Command::Select(for_runtime(d), consent), request_epoch);
    Ok(true)
}

pub(super) fn load_slot(hwnd: HWND, d: &mut Desk, v: &View, i: usize) -> Result<(), String> {
    reject_if(
        d.lib_error,
        "Profils ou macros illisibles. Fichiers conservés.",
    )?;
    let mut saved = d.lib.profile(i).ok_or("Cet emplacement est vide.")?.clone();
    if select(hwnd, d, v, &mut saved.look, true)? {
        d.collection = i / 3;
        d.studio.renaming = None;
        set_edit(hwnd, 206, &saved.name);
    }
    Ok(())
}

pub(super) fn next_scene(from: Scene, forward: bool) -> Scene {
    let mut i = from.index();
    loop {
        i = step(i, forward, SCENES.len());
        if !SCENES[i].needs_consent() && !SCENES[i].retired() {
            return SCENES[i];
        }
    }
}

fn adjust(d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    let p = d.capture(v).ok_or("Profil non chargé")?;
    let delta = if id % 2 == 1 { 1 } else { -1 };
    let modify = |v: u8, by: i32, max: i32| (v as i32 + delta * by).clamp(0, max) as u8;
    let look = &mut d.look;
    match (id, look.scene) {
        (32 | 33, _) => look.fps = Some((p.fps.min(60) as i32 + 5 * delta).clamp(5, 60) as u32),
        (34 | 35, scene) if scene.uses_screen() => {
            look.smoothing = Some(modify(p.smoothing, 5, 100))
        }
        (34 | 35, Scene::Heat) => look.cold = modify(look.cold, 1, i32::from(look.hot) - 1),
        (34 | 35, Scene::Solid | Scene::Gradient) => {
            look.grade.tint.saturation = modify(look.grade.tint.saturation, 5, 200)
        }
        (34 | 35, _) => look.speed = modify(look.speed, 5, 100),
        (36 | 37, scene) if scene.uses_screen() => look.blur = Some(modify(p.blur, 1, 20)),
        (36 | 37, Scene::Heat) => look.hot = modify(look.hot, 1, 120).max(look.cold + 1),
        (36 | 37, Scene::Audio) => look.visual = step(look.visual as usize, delta > 0, 24) as u8,
        (36 | 37, _) => {
            // Les raccourcis parcourent les six palettes historiques. « Glace » reste au menu.
            let colors = &studio::PALETTES[..6];
            let i = colors
                .iter()
                .position(|p| p.1 == [look.first, look.second])
                .unwrap_or_default();
            [look.first, look.second] = colors[step(i, delta > 0, colors.len())].1;
        }
        (38 | 39, scene) if scene.uses_screen() => {
            let count = fields::sources().len().min(16);
            look.display = Some(step(p.display as usize, delta > 0, count) as u32);
        }
        (_, Scene::Breathe | Scene::Heat | Scene::Solid) => {
            look.grade.exposure = modify(look.grade.exposure, 5, 200)
        }
        _ => look.vertical = !look.vertical,
    }
    Ok(())
}

fn device(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    match id {
        936 if !v.in_queue => command(Command::RefreshDevices),
        961 => openrgb_panel::choose_direct(hwnd, d, v)?,
        960 => openrgb_panel::manage(hwnd, d, v)?,
        958 => d.openrgb.probe(v)?,
        959 => openrgb_panel::details(hwnd, d, v),
        10 if d.mode.usb == 0 => d.mode.usb = d.studio.last_usb,
        10 => {
            d.studio.last_usb = std::mem::take(&mut d.mode.usb);
        }
        85 if v.permits_lamp(LampMode::Solid) => d.mode.rope = d.mode.rope.next(v.rope_profile),
        12 | 86 => {
            if !d.mode.sdk {
                d.openrgb.ready(d.mode.usb, v)?;
                d.note = "OpenRGB sélectionné. Synchroniser appliquera les couleurs aux appareils reconnus.".into();
            }
            d.mode.sdk = !d.mode.sdk;
        }
        80..=84 => d.mode.usb ^= 1 << (id - 80),
        87 => d.mode.gpu ^= true,
        88 if d.mode.ram || crate::vengeance::ready() => d.mode.ram ^= true,
        88 if d.memory.is_none() => {
            // La question de Windows masque le bureau et couperait la synchronisation en cours.
            reject_if(
                v.busy() || v.mode != Mode::default(),
                "Arrête d’abord la synchronisation dans le lecteur.",
            )?;
            let ask = std::thread::Builder::new().name("RAM".into());
            d.memory = ask.spawn(crate::vengeance::launch).ok();
        }
        962 => d.openrgb.expanded ^= true,
        963..=966 => d.openrgb.toggle_group(hwnd, v, (id - 963) as usize)?,
        967 => d.openrgb.automatic(hwnd, v)?,
        _ => {}
    }
    Ok(())
}

fn layout(d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    let key = d.key();
    let forward = id % 2 == 1;
    let delta = if forward { 1 } else { -1 };
    let p = v.original.as_deref().ok_or("Profil non chargé")?;
    let look = &mut d.look;
    match id {
        60 | 61 => {
            command(Command::Reference(None));
            d.zone = step(d.zone, forward, ZONES.len());
            d.studio.group = Default::default();
            d.studio.point = 0;
            return Ok(());
        }
        62 | 63 if key == "govee" => {
            command(Command::Reference(None));
            d.segment = step(d.segment, forward, devices::segments(v));
            return Ok(());
        }
        64..=67 if key == "govee" => {
            let orig = v
                .original_areas
                .as_deref()
                .ok_or("Découpage Govee absent.")?;
            look.rope_edit(
                orig,
                d.segment,
                None,
                if id <= 65 { [delta, 0] } else { [0, delta] },
            );
        }
        62 | 63 => look.transform(p, key, 1., delta as f32 * 15.),
        64..=67 => {
            let factor = if forward { 1.1 } else { 1. / 1.1 };
            look.resize(
                p,
                key,
                if id <= 65 { [factor, 1.] } else { [1., factor] },
                0.,
            );
        }
        68..=73 => {
            let tint = look.calibration.entry(key.into()).or_default();
            match id {
                68 | 69 => tint.hue = (tint.hue + delta as i16 * 5).clamp(-180, 180),
                70 | 71 => {
                    tint.saturation = (tint.saturation as i32 + delta * 5).clamp(0, 200) as u8
                }
                _ => tint.brightness = (tint.brightness as i32 + delta * 5).clamp(0, 100) as u8,
            }
        }
        74 => {
            look.reset_zone(key, d.segment);
            look.calibration.remove(key);
        }
        75 => {
            for (name, _) in ZONES {
                look.reset_zone(name, 0);
            }
            look.reset_areas();
            d.note = "Positions importées rétablies.".into();
        }
        76..=79 => return devices::group(d, v, id),
        _ => {}
    }
    apply(d);
    Ok(())
}

fn fan(hwnd: HWND, id: u32, d: &mut Desk) -> Result<(), String> {
    reject_if(d.cooler.busy, "Import ou opération en cours…")?;
    if id == 99 {
        if (d.cooler.modified() || d.cooler.simulations_changed())
            && !ask(
                hwnd,
                "Prisme · Cooling",
                "Relire les profils et abandonner les brouillons de courbe et de simulation ?",
            )
        {
            return Ok(());
        }
        d.job(Job::Cooling);
        return Ok(());
    }
    let s = &mut d.cooler;
    let data = s.data.as_ref().ok_or("Profil indisponible.")?;
    let job = match id {
        90 | 91 => {
            if s.modified()
                && !ask(
                    hwnd,
                    "Prisme · Cooling",
                    "Quitter cette courbe sans exporter les points modifiés ?",
                )
            {
                return Ok(());
            }
            s.curve = step(s.curve, id == 91, data.curves.len());
            s.reset();
            None
        }
        92..=98 => {
            reject_if(
                !s.editable(),
                "Courbe protégée. Édition désactivée pour cette affectation.",
            )?;
            let curve = s.selected().ok_or("Aucune courbe")?;
            match id {
                92 | 93 => {
                    if let Some([_, speed]) = s.points.get(s.point).copied() {
                        s.set_point(speed + if id == 93 { 1. } else { -1. });
                    }
                    None
                }
                94 => {
                    s.reset();
                    None
                }
                95..=97 => {
                    s.points = cooling::preview_points(&curve.points, ((id - 94) * 5) as u8);
                    None
                }
                _ => {
                    reject_if(
                        s.points == curve.points,
                        "Modifie un point admissible avant d’exporter.",
                    )?;
                    Some(Job::Export(
                        data.origin()?,
                        curve.name.clone(),
                        curve.points.clone(),
                        s.points.clone(),
                    ))
                }
            }
        }
        101 | 102 => {
            if s.modified()
                && !ask(
                    hwnd,
                    "Prisme · Cooling",
                    "Abandonner les modifications de la courbe en cours ?",
                )
            {
                return Ok(());
            }
            let next = step(data.selected, id == 102, data.profiles.len());
            s.data
                .as_mut()
                .ok_or("Profil indisponible.")?
                .select(next)?;
            s.profile_changed();
            None
        }
        _ => None,
    };
    if let Some(j) = job {
        d.job(j);
    }
    Ok(())
}

// Une référence de macro survit au retrait d’un profil. Réserver ces emplacements
// aux remplacements explicites évite de changer le sens d’une règle existante.
fn reserved_slots(rules: &Automation) -> impl Iterator<Item = usize> {
    rules
        .layers
        .iter()
        .flat_map(|book| &book.rules)
        .flat_map(Rule::steps)
        .filter_map(|r| match r.action {
            Action::Saved(i) => Some(i),
            _ => None,
        })
}

pub(super) fn new_slot(lib: &mut Library, rules: &Automation) -> usize {
    let used: std::collections::HashSet<_> = reserved_slots(rules).collect();
    let mut i = 0;
    while used.contains(&i) || lib.profile(i).is_some() {
        i += 1
    }
    while i >= lib.slots.len() {
        lib.slots.extend([None, None, None])
    }
    i
}

pub(super) fn save_new(d: &mut Desk, name: &str, look: Look) -> Result<usize, String> {
    let mut next = d.lib.clone();
    let slot = new_slot(&mut next, &d.rules);
    next.set(slot, name, look)?;
    d.lib.commit(next)?;
    d.collection = slot / 3;
    d.playlist = false;
    Ok(slot)
}

pub fn navigate(d: &mut Desk, page: u8) {
    if matches!(page, 7 | 8 | 10 | 11 | 12 | 19) {
        return;
    }
    if d.page != page {
        if d.history_pages.len() >= 32 {
            d.history_pages.pop_front();
        }
        d.history_pages.push_back(d.page);
    }
    visit(d, page);
}

pub(super) fn back(d: &mut Desk) {
    while let Some(page) = d.history_pages.pop_back() {
        if page != d.page {
            visit(d, page);
            break;
        }
    }
}

fn visit(d: &mut Desk, page: u8) {
    if d.page == 1 && page != 1 {
        cards::release_gallery()
    }
    if page != 3 {
        d.lan.expanded = false;
        d.openrgb.expanded = false;
    }
    if page != 2 {
        if d.studio.tones {
            d.studio.tones = false;
            command(Command::Reference(None));
        }
        d.studio.deselected = false;
        d.studio.sources = false;
        d.studio.plans = None;
        d.studio.group = Default::default()
    }
    if page != 14 {
        d.studio.envelope = None;
        d.studio.knot = None;
    }
    if page != 6 {
        d.rules.reset_editor();
    }
    if page != 4 {
        d.cooler.view.close_time_average();
        d.preferences.signal_view = false;
    }
    if page != 16 {
        d.preferences.leave();
    }
    if page != 9 {
        d.studio.packs = None;
        d.studio.renaming = None;
    }
    d.page = page;
    d.drag = None;
    if page == 1 {
        d.gallery = 0;
    }
    if page == 4 && !d.preferences.signal_view && !d.cooler.busy && d.cooler.data.is_none() {
        d.job(Job::Cooling);
    }
    if page != 13 {
        d.original = false;
    }
}

pub(super) fn stop_playback(d: &mut Desk, pause: bool) {
    d.stop_aux();
    d.playlist = false;
    if d.look.scene.needs_consent() {
        d.look.scene = Scene::Screen;
    }
    command(if pause || d.look.scene.retired() {
        Command::Pause
    } else {
        Command::Preview
    });
}

fn synchronize(hwnd: HWND, d: &mut Desk, v: &View) -> Result<(), String> {
    if d.look.scene.retired() {
        return Ok(());
    }
    reject_if(d.openrgb.holds(v), "Attends le démarrage d’OpenRGB.")?;
    reject_if(
        v.restoration.is_some(),
        "Vérifie l’état de la lampe puis acquitte l’alerte.",
    )?;
    reject_if(v.pending, "Une connexion est déjà en cours.")?;
    let request_epoch = crate::desktop::output_epoch();
    // Carte absente ou hors du profil : son choix par défaut ne vaut pas une sortie.
    d.mode.gpu &= v.gpu;
    d.mode.ram &= v.ram;
    let opts = d.mode;
    reject_if(opts == Mode::default(), "Sélectionne au moins une sortie.")?;
    if opts.sdk
        && let Err(reason) = d.openrgb.ready(opts.usb, v)
    {
        navigate(d, 3);
        d.openrgb.expanded = true;
        return Err(reason);
    }
    // Le moteur écarte la RAM prise par un autre logiciel, et dit pourquoi.
    let mut opts = Mode {
        ram: opts.ram,
        ..opts.available_without_conflict(&crate::hardware::owners()?)?
    };
    let pc = opts.without_lamp();
    if opts.rope.enabled() {
        let binding = v.paired.ok_or("Choisir un appareil")?;
        let question = if pc == Mode::default() {
            "Inclure la Govee dans la synchronisation ?\n\nPrisme allumera la lampe si elle est éteinte et tentera alors de l’éteindre à l’arrêt. Un effet précédent peut devoir être réappliqué dans Govee Home."
        } else {
            "Inclure la Govee dans la synchronisation ?\n\nOui autorise son allumage. Prisme tentera de l’éteindre à l’arrêt s’il a dû l’allumer. Un effet précédent peut devoir être réappliqué dans Govee Home.\n\nNon laisse la lampe tranquille et synchronise uniquement le PC."
        };
        if !ask(
            hwnd,
            "Prisme · Govee",
            &format!("{}\n\n{question}", binding.device.label()),
        ) {
            opts = pc;
            if opts == Mode::default() {
                return Ok(());
            }
        } else if snapshot().paired != Some(binding) {
            return Err("Choisir un appareil".into());
        }
    }
    if request_epoch != crate::desktop::output_epoch() {
        return Err("Bureau indisponible, sorties annulées.".into());
    }
    // Après le dialogue, l’inventaire doit toujours être récent.
    let checked = if opts.sdk {
        Some(d.openrgb.current()?.clone())
    } else {
        None
    };
    if d.mode != opts {
        d.note = "La synchronisation du PC continue sans la Govee.".into();
    }
    d.mode = opts;
    command_at(
        Command::Start(opts, opts.rope.enabled(), d.look.scene, checked),
        request_epoch,
    );
    Ok(())
}

fn scene_action(hwnd: HWND, d: &mut Desk, id: u32) {
    let scene = d.look.scene;
    match (id, scene) {
        (59, _) => navigate(d, if scene.uses_screen() { 2 } else { 9 }),
        (57, Scene::Solid) => {
            std::mem::swap(&mut d.look.first, &mut d.look.second);
            apply(d);
        }
        _ if scene.uses_screen() => {
            if id == 56 {
                navigate(d, 13);
                d.original = true;
            } else {
                d.look.grade.bars = !d.look.grade.bars;
                apply(d);
            }
        }
        _ => {
            let mut colors = d.look.colors();
            let which = (id - 56) as usize;
            if let Some(new) = pick(hwnd, colors[which]) {
                colors[which] = new;
                [d.look.first, d.look.second] = colors;
                if scene == Scene::Audio {
                    d.look.visual %= 6;
                }
                apply(d);
            }
        }
    }
}

pub fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    d.note.clear();
    #[cfg(feature = "studio-lab")]
    reject_if(
        matches!(id, 17 | 98 | 165),
        "Commande désactivée sur le banc d’essai.",
    )?;
    match id {
        10 | 12 | 80..=88 | 936 | 958..=967 => return device(hwnd, d, v, id),
        13 | 14 => {
            let delta = if id == 14 { 5 } else { -5 };
            d.look.level = d.look.level.saturating_add_signed(delta).min(100);
            apply(d);
        }
        15 if v.restoration.is_some() && v.mode == Mode::default() && !d.auxiliary_active() => {
            command(Command::Acknowledge)
        }
        15 | 16 => stop_playback(d, id == 16 && !v.paused || v.restoration.is_some()),
        17 => return synchronize(hwnd, d, v),
        18 => details::show(hwnd, v),
        30 | 31 => choose(
            hwnd,
            d,
            v,
            d.look.with_scene(next_scene(d.look.scene, id == 31)),
            true,
        )?,
        32..=39 => {
            adjust(d, v, id)?;
            apply(d);
        }
        56 | 57 | 59 => scene_action(hwnd, d, id),
        58 => choose(hwnd, d, v, Look::default(), true)?,
        60..=79 => layout(d, v, id)?,
        90..=99 | 101 | 102 => fan(hwnd, id, d)?,
        340..=350 => dashboard::click(d, id)?,
        110..=122 => rule_click(hwnd, d, v, id)?,
        150..=168 => collection(hwnd, d, v, id)?,
        300..=339 => grade_panel::click(hwnd, d, v, id)?,
        _ => {}
    }
    Ok(())
}

pub(super) fn playlist(d: &mut Desk) -> Result<(), String> {
    if !d.playlist && d.ready().next().is_none() {
        return Err("Inclus au moins un profil sans audio dans la lecture.".into());
    }
    d.playlist = !d.playlist;
    d.next = Instant::now();
    d.playhead = None;
    Ok(())
}

fn import_file(hwnd: HWND) -> Result<Option<studio::Saved>, String> {
    let folder = studio::folder(true)?;
    file_dialog::open(
        hwnd,
        "Choisir un profil Prisme",
        "Prisme · *.prisme.json\0*.prisme.json\0",
        Some(&folder),
        "Chemin incomplet.",
    )?
    .map(|path| studio::Saved::import(&path))
    .transpose()
}

fn update_slot(hwnd: HWND, d: &mut Desk, i: usize, save: bool) -> Result<(), String> {
    if save && d.look.scene.retired() {
        return Ok(());
    }
    reject_if(
        d.lib_error,
        "Profils ou macros illisibles. Fichiers conservés.",
    )?;
    let mut next = d.lib.clone();
    let (action, note) = if save {
        next.set(i, &edit(hwnd, 206), d.look.clone())?;
        ("Remplacer", "Profil enregistré sur ce PC.")
    } else {
        next.remove(i).map_err(|_| "Cet emplacement est vide.")?;
        ("Retirer", "Emplacement libéré.")
    };
    let question = match d.lib.profile(i) {
        Some(old) => format!(
            "{action} « {} » dans les profils de Prisme ?\n\nLes macros liées à cet emplacement suivront son nouveau contenu.",
            old.name
        ),
        None if reserved_slots(&d.rules).any(|slot| slot == i) => {
            "Cet emplacement est déjà utilisé par une macro. Associer ce profil à la macro ?".into()
        }
        None => String::new(),
    };
    if !question.is_empty() && !ask(hwnd, "Prisme · Profils", &question) {
        return Ok(());
    }
    d.lib.commit(next)?;
    d.note = note.into();
    d.playlist = false;
    d.rules.playback.stop();
    Ok(())
}

fn collection(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    if !matches!(id, 161..=168) {
        d.studio.renaming = None
    }
    match id {
        150 => d.collection = d.collection.saturating_sub(1),
        151 => {
            if !d.lib.can_advance(d.collection) {
                return Err("Cette page contient déjà trois emplacements libres.".into());
            }
            d.collection += 1;
            if d.collection * 3 == d.lib.slots.len() {
                d.lib.slots.extend([None, None, None]);
            }
        }
        152..=160 => {
            let slot = d.collection * 3 + ((id - 152) / 3) as usize;
            if d.lib.profile(slot).is_some_and(|p| p.look.scene.retired()) {
                return Ok(());
            }
            return match (id - 152) % 3 {
                0 => load_slot(hwnd, d, v, slot),
                op => update_slot(hwnd, d, slot, op == 1),
            };
        }
        161 | 162 => {
            d.interval = (d.interval as i64 + if id == 162 { 5 } else { -5 }).clamp(5, 3600) as u64;
            d.next = Instant::now() + Duration::from_secs(d.interval);
        }
        163 => playlist(d)?,
        164 => d.shuffle = !d.shuffle,
        166 => {
            if let Some(mut item) = import_file(hwnd)?
                && !item.look.scene.retired()
            {
                let info = format!(
                    "Charger « {} » ({}) ?\n\nL’effet s’appliquera aux sorties déjà actives. Enregistre-le dans un emplacement pour le conserver.",
                    item.name,
                    item.look.scene.name()
                );
                if ask(hwnd, "Prisme · Import", &info) && select(hwnd, d, v, &mut item.look, true)?
                {
                    d.studio.renaming = None;
                    set_edit(hwnd, 206, &item.name);
                    d.note = "Profil chargé en mémoire. Enregistre-le pour le conserver.".into();
                }
            }
        }
        167 if !d.look.scene.retired() => {
            let mut name = edit(hwnd, 206);
            if name.is_empty() {
                name = d.look.scene.name().into();
            }
            let data = studio::Saved {
                name,
                look: d.look.clone(),
            };
            let path = data.export(&studio::folder(true)?)?;
            d.note = format!("Profil local créé dans le dossier des profils · {path}");
        }
        168 if !d.look.scene.retired() => {
            reject_if(d.lib_error, "Fichier local invalide. Original conservé.")?;
            if d.look.scene.needs_consent() {
                return Err("Les sources privées restent manuelles.".into());
            }
            let mut lib = d.lib.clone();
            let reset = lib.startup.as_deref() == Some(&d.look);
            lib.startup = (!reset).then(|| d.look.clone().into());
            d.lib.commit(lib)?;
            d.note = state_label(
                reset,
                "Aperçu d’origine rétabli pour le prochain lancement.",
                "Aperçu mémorisé. Aucune sortie ne s’activera au lancement.",
            )
            .into();
        }
        165 => {
            let path = studio::folder(true)?;
            let result = unsafe {
                ShellExecuteW(
                    hwnd,
                    w!("open"),
                    wide(&path.to_string_lossy()).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                )
            };
            reject_if(result as usize <= 32, "Ouverture du dossier impossible.")?;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests;
