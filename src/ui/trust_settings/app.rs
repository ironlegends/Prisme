//! Actions de l’app du téléphone. Elles suivent le même chemin que les boutons du bureau.
use super::{lights::Only, *};
use crate::{
    balance::{Patch, Pattern},
    desktop::Away,
    i18n::text,
    mobile_trust::router::{
        app::{Do, Knob, Output, Step},
        lights::Change,
    },
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

mod usage;

pub(super) const ACTION: &str = actions::PAUSED;
pub(super) const INVALID: &str = "Valeur invalide.";
const NOT_LIT: &str = "Allume d’abord cet appareil.";
/// Écart entre deux images d’une vignette. Le téléphone les fond l’une dans l’autre.
const STEP: f32 = 0.2;

/// Un refus sans motif demande seulement au téléphone de relire l’état.
pub(super) fn run(
    hwnd: HWND,
    d: &mut Desk,
    v: &View,
    action: Do,
    writable: bool,
    chosen: bool,
) -> Option<Value> {
    let done = match action {
        Do::Catalogue {} => return Some(catalogue(d)),
        Do::Frames {
            scenes,
            slots,
            from,
            w,
            h,
            count,
        } => return frames(d, [&scenes, &slots], from, [w, h, count]),
        Do::Profiles {} => return Some(profiles::list(d)),
        Do::System {} => return Some(system(d)),
        Do::Apps {
            sort,
            group,
            at,
            all,
        } => return Some(usage::list(d, sort, group, at, all)),
        Do::App { id, process, at } => return Some(usage::detail(d, id, process, at)),
        Do::Icons { apps } => return usage::icons(d, &apps),
        Do::Rules {} => return Some(rules::list(d)),
        action => edit(hwnd, d, v, action),
    };
    let refused = match done {
        Ok(()) => None,
        Err(reason) if reason.is_empty() => return None,
        Err(reason) => Some(text(reason)),
    };
    let v = snapshot();
    let now = lights::apply(d, &v, Change::Read, false)?;
    Some(json!({"state":lights::show(d, &v, now, writable, chosen),"refused":refused}))
}

fn edit(hwnd: HWND, d: &mut Desk, v: &View, action: Do) -> Result<(), String> {
    // Arrêter reste possible à tout moment.
    let stop = matches!(
        action,
        Do::Halt {}
            | Do::Sync {
                to: Output::Pause | Output::Stop
            }
    );
    let busy = v.busy() || d.drag.is_some() || d.studio.undo.gesture.is_some();
    reject_if(busy && !stop, "")?;
    match action {
        Do::Effect { scene } => {
            let scene = *SCENES.get(scene).ok_or("Scène absente")?;
            play(hwnd, d, v, d.look.with_scene(scene))
        }
        Do::Navigate { to } => {
            let scene = match to {
                Step::Next => actions::next_scene(d.look.scene, true),
                Step::Previous => actions::next_scene(d.look.scene, false),
                Step::Shuffle => {
                    let choices: Vec<_> = SCENES
                        .into_iter()
                        .filter(|s| s.animates() && *s != d.look.scene)
                        .collect();
                    choices[uuid::Uuid::new_v4().as_u128() as usize % choices.len()]
                }
            };
            play(hwnd, d, v, d.look.with_scene(scene))
        }
        Do::Freeze { on } => {
            reject_if(v.paused, ACTION)?;
            command(Command::Freeze(on));
            Ok(())
        }
        Do::Tune { name, value } => {
            let displays = fields::sources().len();
            retouch(d, |look| match name {
                Knob::Speed => look.speed = value,
                Knob::Display if usize::from(value) >= displays => look.display = Some(u32::MAX),
                Knob::Display => look.display = Some(value.into()),
                Knob::Smoothing => look.smoothing = Some(value),
                Knob::Blur => look.blur = Some(value),
                Knob::Cold => look.cold = value,
                Knob::Hot => look.hot = value,
                Knob::Visual => look.visual = value,
            })
        }
        Do::Color { slot, value } => {
            let color = color(&value).filter(|_| slot < 2).ok_or(INVALID)?;
            retouch(d, |look| {
                let mut pair = look.colors();
                pair[slot] = color;
                paint(look, pair);
            })
        }
        Do::Palette { value } => {
            let (_, pair) = *studio::PALETTES.get(value).ok_or(INVALID)?;
            retouch(d, |look| paint(look, pair))
        }
        Do::Orientation { vertical } => retouch(d, |look| look.vertical = vertical),
        Do::Favorite { scene, on } => {
            reject_if(SCENES.get(scene).is_none_or(|s| s.retired()), INVALID)?;
            if d.studio.favorites.contains(scene) != on {
                d.studio.favorites.toggle(scene)?;
            }
            Ok(())
        }
        Do::Profile { slot } => {
            let saved = d
                .lib
                .profile(slot)
                .filter(|p| !p.look.scene.retired())
                .ok_or("Cet emplacement est vide.")?;
            play(hwnd, d, v, saved.look.clone())?;
            d.collection = slot / 3;
            Ok(())
        }
        Do::Library { of, edit } => profiles::edit(hwnd, d, v, of, edit),
        Do::Macros { of, edit } => rules::edit(hwnd, d, of, edit),
        Do::Identify { device } => identify(d, v, device.as_deref()),
        Do::Only { device } => only(d, v, device.as_deref()),
        Do::Sync { to } => sync(hwnd, d, v, to),
        #[cfg(prisme_live)]
        Do::Cooling { base, change } => {
            d.cooler.phone_edit(&base, change)?;
            announce(hwnd, d, "Ventilation réglée depuis le téléphone.");
            Ok(())
        }
        #[cfg(not(prisme_live))]
        Do::Cooling { .. } => Err("Contrôle indisponible.".into()),
        Do::Session { on } => {
            reject_if(
                d.rules.draft.recording().is_some(),
                "Contrôle indisponible.",
            )?;
            let notice = if on {
                actions::enable_rules(hwnd, d)?;
                "Automatismes activés depuis le téléphone."
            } else {
                actions::disable_rules(hwnd, d);
                "Automatismes désactivés depuis le téléphone."
            };
            announce(hwnd, d, notice);
            Ok(())
        }
        Do::Test { rule } => {
            let armed = d.rules.active && d.rules.book().rules.get(rule).is_some_and(|r| r.enabled);
            reject_if(!armed, "Active la règle et la couche pour la tester.")?;
            actions::try_rule(hwnd, d, v, rule)
        }
        Do::Halt {} => {
            d.rules.playback.stop();
            Ok(())
        }
        // Lectures et téléphones : déjà traités avant ce point.
        _ => Err(String::new()),
    }
}

/// Le son du PC et la mire de repérage demandent un bureau ouvert.
fn awake() -> Result<(), String> {
    match crate::desktop::away() {
        Some(Away::Locked) => Err("Le PC est verrouillé. Déverrouille-le, puis réessaie.".into()),
        Some(Away::Dark) => Err("L’écran du PC est éteint. Rallume-le, puis réessaie.".into()),
        None => reject_if(
            crate::desktop::mobile_epoch().is_none(),
            "Bureau indisponible. Activation refusée.",
        ),
    }
}

// Les sources sont celles du PC. Le choix fait sur le téléphone vaut l’accord demandé au bureau.
pub(super) fn play(hwnd: HWND, d: &mut Desk, v: &View, look: Look) -> Result<(), String> {
    let scene = look.scene;
    reject_if(scene.retired() || !look.valid(), "Réglages invalides")?;
    let consent = scene.needs_consent() && scene != v.scene;
    if scene.needs_consent() {
        reject_if(
            v.paused,
            "Reprends l’aperçu avant de sélectionner cette source.",
        )?;
        awake()?;
    }
    let before = std::mem::replace(&mut d.look, look);
    d.studio.undo.push(before, &d.look);
    d.playlist = false;
    workbench::settle(d);
    command(Command::Select(actions::for_runtime(d), consent));
    if consent {
        announce(hwnd, d, "Source audio activée depuis le téléphone.");
    }
    Ok(())
}

fn retouch(d: &mut Desk, edit: impl FnOnce(&mut Look)) -> Result<(), String> {
    let mut look = d.look.clone();
    edit(&mut look);
    reject_if(look.scene.retired() || !look.valid(), INVALID)?;
    let before = std::mem::replace(&mut d.look, look);
    let now = Instant::now();
    let last = d.preferences.trust.memory.edited.replace(now);
    if last.is_none_or(|t| now.duration_since(t) > Duration::from_millis(1500)) {
        d.studio.undo.push(before, &d.look);
    }
    actions::apply(d);
    Ok(())
}

fn paint(look: &mut Look, pair: [Color; 2]) {
    [look.first, look.second] = pair;
    if look.scene == Scene::Audio {
        // Seuls les six premiers rendus suivent les couleurs choisies.
        look.visual %= 6;
    }
}

fn color(value: &str) -> Option<Color> {
    let hex = value
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub(super) fn hex([r, g, b]: Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn identify(d: &mut Desk, v: &View, device: Option<&str>) -> Result<(), String> {
    reject_if(v.paused, ACTION)?;
    awake()?;
    // La Govee réglée à part ne reçoit pas les images du moteur : elle cligne.
    let apart = !v.mode.rope.enabled();
    let on = v.govee.is_some_and(|(on, _)| on);
    let targets: Vec<_> = lights::zones(d, v)
        .into_iter()
        .filter(|z| z.active && device.is_none_or(|key| z.answers(key)))
        .map(|z| z.key)
        .collect();
    reject_if(targets.is_empty(), NOT_LIT)?;
    let memory = &mut d.preferences.trust.memory;
    memory.marks.clear();
    memory.mark = None;
    for key in targets {
        if key == "govee" && apart {
            memory.marks.extend([(key, Some(!on)), (key, Some(on))]);
        } else {
            memory.marks.push_back((key, None));
        }
    }
    advance(d);
    Ok(())
}

/// Passer à l’appareil suivant du repérage. Appelé à chaque battement de la fenêtre.
pub(super) fn advance(d: &mut Desk) {
    let memory = &mut d.preferences.trust.memory;
    let now = Instant::now();
    if memory.mark.is_some_and(|(_, until)| now < until) {
        return;
    }
    memory.mark = memory.marks.pop_front().map(|(key, lamp)| {
        if let Some(on) = lamp {
            command(Command::GoveeLight(on, None));
            (key, now + Duration::from_millis(1500))
        } else {
            command(Command::Reference(Some(Patch::new(
                key,
                Pattern::White,
                now,
            ))));
            (key, now + Duration::from_secs(4))
        }
    });
}

fn only(d: &mut Desk, v: &View, device: Option<&str>) -> Result<(), String> {
    let active: Vec<_> = lights::zones(d, v)
        .into_iter()
        .filter(|z| z.active)
        .collect();
    let memory = &mut d.preferences.trust.memory;
    // Un réglage fait entre-temps rend caduc l’état retenu.
    let kept = memory.only.take().filter(|o| o.mix == v.lights);
    let Some(device) = device else {
        let kept = kept.ok_or("")?;
        command(Command::LightMask(kept.before));
        if kept.lamp {
            command(Command::GoveeLight(true, None));
        }
        return Ok(());
    };
    let target = active.iter().find(|z| z.answers(device)).ok_or(NOT_LIT)?;
    let before = kept.as_ref().map_or(v.lights, |o| o.before);
    let mut mix = before;
    for zone in &active {
        if zone.answers(device) {
            mix.muted &= !zone.bit;
        } else {
            mix.muted |= zone.bit;
        }
    }
    let apart = !v.mode.rope.enabled() && v.govee.is_some_and(|(on, _)| on);
    let lamp = apart || kept.is_some_and(|o| o.lamp);
    if target.key == "govee" {
        if lamp && !apart {
            command(Command::GoveeLight(true, None));
        }
    } else if apart {
        command(Command::GoveeLight(false, None));
    }
    command(Command::LightMask(mix));
    memory.only = Some(Only {
        key: if target.key == device {
            target.key
        } else {
            target.device()
        },
        before,
        mix,
        lamp,
    });
    Ok(())
}

fn sync(hwnd: HWND, d: &mut Desk, v: &View, to: Output) -> Result<(), String> {
    let on = v.mode != crate::runtime::Mode::default();
    let notice = match to {
        Output::Start | Output::Resume => {
            reject_if(on || matches!(to, Output::Resume) && !v.paused, "")?;
            if matches!(to, Output::Resume) && !lights::paused_outputs(d, v) {
                // Rien n’était allumé : ne reprendre que l’aperçu.
                actions::stop_playback(d, false);
            } else {
                reject_if(d.openrgb.holds(v), "Attends le démarrage d’OpenRGB.")?;
                reject_if(
                    v.restoration.is_some(),
                    "Vérifie l’état de la lampe puis acquitte l’alerte.",
                )?;
                lights::apply(d, v, Change::Power(true, None), true)
                    .ok_or("Aucun appareil disponible sur le PC.")?;
            }
            if matches!(to, Output::Start) {
                "Synchronisation démarrée depuis le téléphone."
            } else {
                "Synchronisation reprise depuis le téléphone."
            }
        }
        Output::Pause => {
            reject_if(v.paused, "")?;
            lights::remember_lit(d, v);
            actions::stop_playback(d, true);
            "Synchronisation en pause depuis le téléphone."
        }
        Output::Stop => {
            reject_if(!on && !v.paused, "")?;
            lights::remember_lit(d, v);
            actions::stop_playback(d, false);
            "Synchronisation arrêtée depuis le téléphone."
        }
    };
    announce(hwnd, d, notice);
    Ok(())
}

const PARAMS: [&[&str]; 7] = [
    &["speed", "a", "b", "palette", "orientation"],
    &["display", "smoothing", "blur"],
    &["cold", "hot", "a", "b", "palette"],
    &["visual", "speed", "a", "b", "palette", "orientation"],
    &["a"],
    &["speed", "a", "b", "palette"],
    &["a", "b", "palette", "orientation"],
];
fn params(scene: Scene) -> usize {
    match scene {
        Scene::Screen => 1,
        Scene::Heat => 2,
        Scene::Audio => 3,
        Scene::Solid => 4,
        Scene::Breathe => 5,
        Scene::Gradient => 6,
        _ => 0,
    }
}

fn catalogue(d: &Desk) -> Value {
    let effects: Vec<_> = SCENES
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.retired())
        .map(|(i, s)| {
            json!({"i":i,"n":text(s.name()),"s":workbench::series(i),"a":s.animates(),
                "p":params(*s),"f":d.studio.favorites.contains(i)})
        })
        .collect();
    let palettes: Vec<_> = studio::PALETTES
        .iter()
        .map(|(name, pair)| json!({"name":text(*name),"colors":pair.map(hex)}))
        .collect();
    json!({"effects":effects,"palettes":palettes,"params":PARAMS,
        "series":workbench::SERIES.map(text),"visuals":(0..24).map(sound::name).collect::<Vec<_>>()})
}

// Illustration calculée par le moteur. Jamais l’image de l’écran ni le son du PC.
// Sans effet ni profil demandé, c’est le rendu en cours. `from` donne la suite d’une séquence.
fn frames(
    d: &Desk,
    [scenes, slots]: [&[usize]; 2],
    from: f32,
    [w, h, count]: [usize; 3],
) -> Option<Value> {
    let size = w.checked_mul(h)?.checked_mul(count)?;
    let n = scenes.len() + slots.len();
    if n > 10 || size == 0 || size.checked_mul(n.max(1))? > 40_000 {
        return None;
    }
    if !(0.0..=3600.0).contains(&from) {
        return None;
    }
    let looks = if n == 0 {
        vec![d.look.clone()]
    } else {
        let covers = scenes
            .iter()
            .map(|&i| SCENES.get(i).copied().map(Look::default_cover));
        let saved = slots
            .iter()
            .map(|&i| d.lib.profile(i).map(|p| p.look.clone()));
        covers
            .chain(saved)
            .map(|look| look.filter(|l| !l.scene.retired()))
            .collect::<Option<Vec<_>>>()?
    };
    let frames: Vec<_> = looks
        .iter()
        .map(|look| {
            let mut pixels = Vec::with_capacity(size * 3);
            for i in 0..count {
                look.illustrate(1.7 + from + i as f32 * STEP, w, h, &mut pixels);
            }
            STANDARD.encode(pixels)
        })
        .collect();
    Some(json!({"w":w,"h":h,"count":count,"step":STEP,"frames":frames}))
}

pub(super) fn look(d: &Desk, v: &View) -> Value {
    let look = &d.look;
    let scene = look.scene;
    let capture = d.capture(v);
    let pair = [look.first, look.second];
    let saved = d.lib.profiles().filter(|(_, p)| p.look == *look);
    json!({"scene":scene.index(),"saved":saved.map(|(slot, _)| slot).collect::<Vec<_>>(),
        "animated":scene.animates(),"speed":look.speed,
        "colors":look.colors().map(hex),"vertical":look.vertical,
        "palette":studio::PALETTES.iter().position(|p| p.1 == pair),
        "params":PARAMS[params(scene)],"frozen":v.frozen(),
        "fps":v.fps_ready.then(|| v.actual_fps.round() as u32),
        "source":match scene {
            Scene::Screen => Some("screen"),
            Scene::Audio => Some("audio"),
            Scene::Heat => Some("gpu"),
            _ => None,
        },
        "favorite":d.studio.favorites.contains(scene.index()),
        "display":capture.map(|c| c.display),
        "displays":scene.uses_screen().then(|| fields::sources().len()),
        "smoothing":capture.map(|c| c.smoothing),"blur":capture.map(|c| c.blur),
        "cold":look.cold,"hot":look.hot,"visual":look.visual})
}

pub(super) fn computer(chosen: bool) -> Value {
    json!({"name":host(),"lang":crate::i18n::LANGUAGES[crate::i18n::current()].0,
        "chosen":chosen,"version":env!("CARGO_PKG_VERSION")})
}

fn host() -> String {
    use windows_sys::Win32::System::SystemInformation::{
        ComputerNamePhysicalDnsHostname, GetComputerNameExW,
    };
    let mut name = [0u16; 64];
    let mut n = name.len() as u32;
    // SAFETY: tampon local et taille exacte, sans écriture au-delà.
    let ok = unsafe {
        GetComputerNameExW(ComputerNamePhysicalDnsHostname, name.as_mut_ptr(), &mut n) != 0
    };
    if ok {
        String::from_utf16_lossy(&name[..n as usize])
    } else {
        "PC".into()
    }
}

pub(super) fn summary(d: &Desk) -> Value {
    let r = &d.rules;
    json!({"active":r.active,"running":r.playback.running(),
        "name":rules::title(r.layer, &r.book().name),
        "count":r.visible_rules(&d.lib).count()})
}

fn system(d: &mut Desk) -> Value {
    let now = dashboard::now();
    let age = d.last_sample.map(|t| now.saturating_sub(t));
    let last = d.history.back().filter(|_| age.is_some_and(|n| n <= 5));
    let read = |value: fn(&crate::monitor::Metrics) -> Option<u32>| last.and_then(value);
    let cfg = &d.look.dashboard;
    // Seuil réglé sur le tableau du PC, sinon la limite commune du moteur de ventilation.
    let limit = cfg
        .items
        .iter()
        .position(|m| *m == crate::history::Metric::Temperature)
        .map(|i| cfg.limits[i])
        .filter(|n| *n > 0)
        .unwrap_or(80);
    let heat = read(|m| m.gpu_temp_c);
    let data = json!({"age":age,"limit":limit,"over":heat.is_some_and(|n| n >= limit),
        "kpis":{"cpu":read(|m| m.cpu_pct),"ram":read(|m| m.ram_pct),"gpu":read(|m| m.gpu_pct),
            "gpuTemp":heat,"gpuPower":read(|m| m.gpu_power_w),"vram":read(|m| m.vram_pct)},
        "prisme":{"cpuTenths":read(|m| m.prisme_cpu_tenths),"ramMib":read(|m| m.prisme_ram_mib)},
        "history":d.history.iter().map(|m| m.gpu_temp_c).collect::<Vec<_>>(),
        "top":usage::top(last)});
    #[cfg(prisme_live)]
    let data = {
        let mut data = data;
        data["cooling"] = d.cooler.deck.phone();
        data
    };
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(d: &mut Desk, action: &str) -> Option<Value> {
        let action = serde_json::from_str(action).unwrap();
        run(null_mut(), d, &View::default(), action, true, true)
    }

    #[test]
    fn a_phone_edit_changes_the_desktop_look_with_one_undo_per_gesture() {
        let mut d = Desk::new();
        d.look = Look::default_cover(Scene::Aurora);
        let before = d.look.clone();
        let depth = d.studio.undo.back.len();
        act(&mut d, r##"{"kind":"color","slot":1,"value":"#ff8000"}"##).unwrap();
        act(&mut d, r#"{"kind":"tune","name":"speed","value":80}"#).unwrap();
        // La couleur A garde le vert natif de l’aurore au lieu de la palette générale.
        assert_eq!(d.look.colors(), [[23, 244, 183], [255, 128, 0]]);
        assert_eq!(d.look.speed, 80);
        assert_eq!(d.studio.undo.back.len(), depth + 1);
        assert_eq!(d.studio.undo.back.back(), Some(&before));
        for refused in [
            r#"{"kind":"tune","name":"speed","value":101}"#,
            r#"{"kind":"tune","name":"cold","value":90}"#,
            r#"{"kind":"tune","name":"display","value":200}"#,
            r##"{"kind":"color","slot":2,"value":"#ffffff"}"##,
            r##"{"kind":"color","slot":0,"value":"#+f00ff"}"##,
        ] {
            assert!(
                act(&mut d, refused).unwrap()["refused"].is_string(),
                "{refused}"
            );
        }
        assert_eq!(d.look.speed, 80);
    }

    #[test]
    fn effects_keep_the_private_source_guard_and_never_expose_retired_scenes() {
        let mut d = Desk::new();
        d.look = Look::default_cover(Scene::Aurora);
        assert!(act(&mut d, r#"{"kind":"effect","scene":13}"#).unwrap()["refused"].is_string());
        assert!(act(&mut d, r#"{"kind":"effect","scene":9999}"#).unwrap()["refused"].is_string());
        assert_eq!(d.look.scene, Scene::Aurora);
        act(&mut d, r#"{"kind":"effect","scene":14}"#).unwrap();
        assert_eq!(d.look.scene, Scene::Heat);
        let list = catalogue(&d);
        let effects = list["effects"].as_array().unwrap();
        assert_eq!(effects.len(), SCENES.len() - 3);
        assert!(
            effects
                .iter()
                .all(|e| !(13..=16).contains(&e["i"].as_u64().unwrap()) || e["i"] == 14)
        );
        let mut paused = View::default();
        paused.paused = true;
        assert!(
            play(
                null_mut(),
                &mut d,
                &paused,
                Look::default_cover(Scene::Audio)
            )
            .is_err()
        );
        assert_eq!(d.look.scene, Scene::Heat);
    }

    #[test]
    fn a_locked_pc_and_a_dark_screen_are_told_apart() {
        let mut d = Desk::new();
        let v = View::default();
        for (away, locked, dark, reason) in [
            (Some(Away::Locked), true, false, "Le PC est verrouillé."),
            (Some(Away::Dark), false, true, "L’écran du PC est éteint."),
        ] {
            crate::desktop::simulate(away, || {
                let now = lights::apply(&mut d, &v, Change::Read, false).unwrap();
                let state = lights::show(&d, &v, now, true, true);
                assert_eq!(
                    (&state["locked"], &state["dark"]),
                    (&json!(locked), &json!(dark))
                );
                assert!(identify(&mut d, &v, None).unwrap_err().starts_with(reason));
            });
        }
    }

    #[test]
    fn previews_are_bounded_illustrations() {
        let d = Desk::new();
        let run = |scenes: &[usize], slots: &[usize], from, size| {
            let data = frames(&d, [scenes, slots], from, size)?;
            let raw = |v: &Value| STANDARD.decode(v.as_str().unwrap()).unwrap();
            Some(
                data["frames"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(raw)
                    .collect::<Vec<_>>(),
            )
        };
        let one = run(&[0, 1], &[], 0.0, [6, 4, 3]).unwrap();
        for raw in &one {
            assert_eq!(raw.len(), 6 * 4 * 3 * 3);
            assert!(raw.iter().any(|v| *v != raw[0]));
        }
        // La suite reprend exactement sur la dernière image reçue.
        let next = run(&[1], &[], 2.0 * STEP, [6, 4, 2]).unwrap();
        assert_eq!(next[0][..72], one[1][144..]);
        assert!(run(&[13], &[], 0.0, [6, 4, 1]).is_none());
        assert!(run(&[], &[usize::MAX], 0.0, [6, 4, 1]).is_none());
        assert!(run(&[1; 11], &[], 0.0, [2, 2, 1]).is_none());
        for size in [[400, 400, 1], [0, 4, 1], [usize::MAX, 4, 1]] {
            assert!(run(&[], &[], 0.0, size).is_none());
        }
        for from in [-1.0, f32::NAN, f32::INFINITY] {
            assert!(run(&[], &[], from, [6, 4, 1]).is_none());
        }
    }

    #[test]
    fn the_govee_follows_the_effect_while_a_sync_runs() {
        let mut d = Desk::new();
        let mut v = View::default();
        v.rope_profile = true;
        v.paired = Some(crate::govee::tests::binding());
        v.brightness = 100;
        v.mode.usb = 1;
        v.mode.rope = LampMode::Zones;
        d.look.scene = v.scene;
        let key = || Some("govee".to_owned());
        let now = lights::apply(&mut d, &v, Change::Brightness(40, key()), false).unwrap();
        let lamp = lights::show(&d, &v, now, true, true)["devices"][0].take();
        assert_eq!(
            (&lamp["id"], &lamp["brightness"]),
            (&json!("govee"), &json!(40))
        );
        // Sortie de l’effet, elle y revient quand on la rallume.
        v.mode.rope = LampMode::Off;
        v.govee = Some((false, 81));
        lights::apply(&mut d, &v, Change::Power(true, key()), false).unwrap();
        assert_eq!(d.mode.rope, LampMode::Zones);
        // Sans synchro, elle s’allume seule.
        v.mode = Default::default();
        d.mode = v.mode;
        lights::apply(&mut d, &v, Change::Power(true, key()), false).unwrap();
        assert_eq!(d.mode, v.mode);
    }

    #[test]
    fn a_controller_is_one_device_whose_zones_stay_reachable() {
        let mut d = Desk::new();
        let mut v = View::default();
        v.active = vec!["Chroma ARGB".into()];
        v.brightness = 100;
        d.look.scene = v.scene;
        let mut send = |change| {
            let now = lights::apply(&mut d, &v, change, false)?;
            let mut rows = lights::show(&d, &v, now, true, true)["devices"].take();
            Some(rows[0].take())
        };
        let count = |row: &Value, on| {
            let zones = row["zones"].as_array().unwrap();
            zones.iter().filter(|z| z["on"] == on).count()
        };
        let row = send(Change::Read).unwrap();
        assert_eq!(
            (&row["id"], &row["name"]),
            (&json!("argb"), &json!("Chroma ARGB"))
        );
        assert_eq!((count(&row, true), &row["on"]), (6, &json!(true)));
        let row = send(Change::Power(false, Some("argb".into()))).unwrap();
        assert_eq!((count(&row, false), &row["on"]), (6, &json!(false)));
        let row = send(Change::Power(false, Some("argb2".into()))).unwrap();
        assert_eq!((count(&row, false), &row["on"]), (1, &json!(true)));
        let row = send(Change::Brightness(40, Some("argb2".into()))).unwrap();
        assert_eq!(
            (&row["zones"][1]["brightness"], &row["brightness"]),
            (&json!(40), &json!(90))
        );
        let row = send(Change::Brightness(40, Some("argb".into()))).unwrap();
        assert_eq!(row["brightness"], 40);
        assert!(send(Change::Power(true, Some("ram".into()))).is_none());
    }

    #[test]
    fn a_closed_output_is_neither_isolated_nor_located() {
        let mut d = Desk::new();
        let v = View::default();
        assert!(only(&mut d, &v, Some("keyboard")).is_err());
        assert!(only(&mut d, &v, None).is_err());
        assert!(identify(&mut d, &v, None).is_err());
        assert!(d.preferences.trust.memory.only.is_none());
    }
}
