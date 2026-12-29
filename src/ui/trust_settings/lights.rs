//! Lumières demandées par le téléphone : zones, lampe, synchro et ce que chacune affiche.
use super::*;
use crate::{
    desktop::Away, hardware, mobile_trust::router::lights::Change, runtime::LightMix,
    vengeance::STICKS,
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

// Un appareil USB peut exposer plusieurs zones indépendantes sur le même contrôleur.
pub(super) struct Zone {
    pub key: &'static str,
    name: &'static str,
    pub bit: u32,
    index: usize,
    available: bool,
    usb: u8,
    /// Carte graphique pilotée par Prisme.
    card: bool,
    /// Barrette pilotée par Prisme.
    ram: bool,
    pub active: bool,
}

impl Zone {
    /// Les zones d’un même matériel forment un seul appareil sur le téléphone.
    pub fn device(&self) -> &'static str {
        match self.key {
            key if key.starts_with("argb") => "argb",
            key if key.starts_with("board") => "board",
            key if key.starts_with("ram") => "ram",
            key => key,
        }
    }
    /// Le téléphone vise une zone ou tout son appareil.
    pub fn answers(&self, key: &str) -> bool {
        self.key == key || self.device() == key
    }
    /// Dessin de l’appareil sur le téléphone.
    fn kind(&self) -> &'static str {
        match self.key {
            "keyboard" | "pad" | "base" | "gpu" => self.key,
            "ram89" | "ram91" => "ram",
            "govee" => "rope",
            key if key.starts_with("argb") => "fan",
            _ => "board",
        }
    }
    fn source(&self) -> &'static str {
        match self.key {
            "govee" => "Wi-Fi",
            _ if self.usb != 0 => "USB",
            _ if self.card => "NVIDIA",
            _ if self.ram => "SMBus",
            _ => "OpenRGB",
        }
    }
}

pub(super) fn zones(d: &Desk, v: &View) -> Vec<Zone> {
    let free = |mode| crate::runtime::allowed(mode, &v.owners).is_ok();
    let mut devices: Vec<_> = ZONES
        .into_iter()
        .enumerate()
        .filter_map(|(index, (key, name))| {
            let enabled = v
                .original
                .as_ref()
                .is_some_and(|p| p.zones.get(key).is_some_and(|z| z.enabled));
            let (usb, active, available) = if key == "govee" {
                v.paired?;
                let active =
                    v.mode.rope.enabled() && !v.reconnecting || v.govee.is_some_and(|(on, _)| on);
                (
                    0,
                    active,
                    free(crate::runtime::Mode {
                        rope: LampMode::Zones,
                        ..Default::default()
                    }),
                )
            } else if v.sdk_active(key) {
                (0, true, true)
            } else if let Some((n, (_, model))) = hardware::MODELS
                .iter()
                .enumerate()
                .find(|(_, (device, _))| hardware::keys(*device).contains(&key))
            {
                let active = v.active.iter().any(|s| s == model);
                let present = active || v.usb.iter().any(|s| s == model);
                if !present && !enabled {
                    return None;
                }
                (1 << n, active, present)
            } else if key == "gpu" && v.gpu {
                (0, v.gpu_active(), true)
            } else if let Some(stick) = STICKS.iter().find(|s| v.ram && s.key == key) {
                // Windows ne demande son accord que sur le PC.
                let active = v.stick_active(stick);
                let waiting = !v.mode.ram
                    && crate::vengeance::ready()
                    && crate::runtime::memory_conflict(&v.owners).is_none();
                (0, active, active || waiting)
            } else {
                if !v.sdk_profile.iter().any(|s| s == key) {
                    return None;
                }
                (0, false, d.openrgb.ready(v.mode.usb, v).is_ok())
            };
            Some(Zone {
                key,
                name: if key == "govee" {
                    v.paired.map_or("Govee", |b| b.device.sku)
                } else {
                    name
                },
                index,
                bit: 1 << index,
                usb,
                card: key == "gpu" && v.gpu,
                ram: v.ram && key.starts_with("ram"),
                active,
                available,
            })
        })
        .collect();
    devices.sort_by_key(|z| (z.key != "govee", !z.available));
    devices
}

/// Un seul appareil allumé, avec de quoi rendre l’état d’avant.
pub(super) struct Only {
    pub key: &'static str,
    pub before: LightMix,
    pub mix: LightMix,
    /// La Govee réglée à part était allumée.
    pub lamp: bool,
}

pub(super) struct Memory {
    previous: Option<u32>,
    level: u8,
    pub only: Option<Only>,
    /// Repérage : appareils restants, celui en cours, puis l’heure du suivant.
    /// La Govee réglée à part cligne au lieu de recevoir la mire.
    pub marks: VecDeque<(&'static str, Option<bool>)>,
    pub mark: Option<(&'static str, Instant)>,
    /// Dernière retouche du téléphone : un glissement ne compte que pour une annulation.
    pub edited: Option<Instant>,
    /// Fin des mesures, repoussée tant que l’app reste ouverte : la courbe est déjà là en arrivant.
    pub system: Option<Instant>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            previous: None,
            level: 100,
            only: None,
            marks: VecDeque::new(),
            mark: None,
            edited: None,
            system: None,
        }
    }
}

#[test]
fn a_new_lamp_cannot_inherit_a_paused_selection() {
    let lamp = 1 << ZONES.iter().position(|(key, _)| *key == "govee").unwrap();
    for other in [0, 1] {
        let mut memory = Memory {
            previous: Some(lamp | other),
            ..Default::default()
        };
        memory.forget_lamp();
        assert_eq!(memory.previous, (other != 0).then_some(other));
    }
}

impl Memory {
    pub(super) fn forget_lamp(&mut self) {
        let lamp = 1 << ZONES.iter().position(|(key, _)| *key == "govee").unwrap();
        self.previous = self
            .previous
            .map(|mask| mask & !lamp)
            .filter(|&mask| mask != 0);
        self.mark = self.mark.filter(|(key, _)| *key != "govee");
        self.marks.retain(|(key, _)| *key != "govee");
        self.only = None;
    }
    pub fn reads_system(&self) -> bool {
        self.system.is_some_and(|until| Instant::now() < until)
    }
}

pub(super) fn poll(hwnd: HWND, d: &mut Desk) {
    let Some(route) = d
        .preferences
        .trust
        .open
        .as_ref()
        .and_then(|p| p.store.lights())
        .cloned()
    else {
        return;
    };
    app::advance(d);
    route.poll_lights(|change, writable, lang| {
        d.preferences.trust.memory.system = Some(Instant::now() + Duration::from_secs(8));
        crate::i18n::with_language(lang, |chosen| {
            let v = snapshot();
            d.look.scene = v.reconcile(d.look.scene);
            match change {
                Change::App(action) => app::run(hwnd, d, &v, action, writable, chosen),
                change => apply(d, &v, change, false).map(|now| show(d, &v, now, writable, chosen)),
            }
        })
    });
}

/// Valeurs déjà demandées au moteur, montrées sans attendre sa prochaine image.
pub(super) struct Shown {
    mix: LightMix,
    level: u8,
    pending: bool,
}

/// `resume` : la demande vient d’un bouton qui relance les sorties en connaissance de cause.
pub(super) fn apply(d: &mut Desk, v: &View, change: Change, resume: bool) -> Option<Shown> {
    let devices = zones(d, v);
    let mut mix = v.lights;
    let mut level = v.brightness;
    let mut mode = v.mode;
    let mut pending = v.pending || v.in_queue;
    let locked = crate::desktop::mobile_epoch().is_none();
    let mut manual = None;
    let mut remember = d.preferences.trust.memory.previous;
    let active = devices
        .iter()
        .filter(|z| z.active)
        .fold(0, |m, z| m | z.bit);
    let all = devices
        .iter()
        .filter(|z| z.available)
        .fold(0, |m, z| m | z.bit);
    let lamp = devices.iter().find(|z| z.key == "govee");
    // La Govee suit l’effet avec les autres tant qu’une synchro tourne, sinon elle se règle seule.
    let follows = v.mode.rope.enabled();
    let apart = |on: bool| !follows && !(on && v.mode != crate::runtime::Mode::default());
    if !matches!(change, Change::Read) {
        if pending {
            return None;
        }
        let find = |key: &str| {
            let mut found = devices.iter().filter(|z| z.available && z.answers(key));
            let first = found.next()?;
            Some((
                found.fold(first.bit, |m, z| m | z.bit),
                first.key == "govee",
            ))
        };
        // `target` : les zones visées, puis si c’est la Govee. Rien pour tout l’éclairage.
        let (power, target) = match change {
            Change::Brightness(value, None) => {
                level = value;
                (None, None)
            }
            Change::Brightness(value, Some(key)) => {
                let target = find(&key)?;
                if target.1 && apart(value > 0) {
                    manual = Some((value > 0, (value > 0).then_some(value)));
                } else if value > 0 {
                    for z in devices.iter().filter(|z| target.0 & z.bit != 0) {
                        mix.levels[z.index] = Some(value);
                    }
                }
                (Some(value > 0), Some(target))
            }
            Change::Power(on, key) => {
                let target = match key {
                    Some(key) => Some(find(&key)?),
                    None => None,
                };
                if target.is_some_and(|t| t.1) && apart(on) {
                    manual = Some((on, None));
                }
                (Some(on), target)
            }
            Change::Read | Change::App(_) => unreachable!(),
        };
        if let Some(on) = power {
            let selected = if let Some((bits, _)) = target {
                bits
            } else if on {
                // Après une pause du bureau, reprendre les sorties qu’il a retenues.
                let held = devices
                    .iter()
                    .filter(|z| {
                        v.held.usb & z.usb != 0
                            || z.card && v.held.gpu
                            || z.ram && v.held.ram
                            || z.key == "govee" && v.held.rope.enabled()
                    })
                    .fold(0, |m, z| m | z.bit)
                    & !mix.muted;
                // Une sélection mémorisée devenue indisponible ne signifie jamais « tout ».
                remember.unwrap_or(if v.held == crate::runtime::Mode::default() {
                    all
                } else {
                    held
                }) & all
            } else {
                let lit = active & !mix.muted;
                if lit != 0 {
                    remember = Some(lit);
                }
                if lamp.is_some_and(|z| z.active && z.available) {
                    manual = Some((false, None));
                }
                active
            };
            if selected == 0 {
                return None;
            }
            if on {
                remember = None;
                if manual.is_none() {
                    if level == 0 {
                        level = d.preferences.trust.memory.level.max(1);
                    }
                    for zone in &devices {
                        if selected & zone.bit == 0 || zone.active && zone.key != "govee" {
                            continue;
                        }
                        if zone.usb != 0 {
                            mode.usb |= zone.usb;
                        } else if zone.card {
                            mode.gpu = true;
                        } else if zone.ram {
                            mode.ram = true;
                        } else if zone.key == "govee" {
                            if !follows {
                                mode.rope = if v.rope_profile {
                                    LampMode::Zones
                                } else {
                                    LampMode::Solid
                                };
                            }
                        } else {
                            mode.sdk = true;
                        }
                    }
                    // Ne pas rallumer les sorties voisines d’un contrôleur nouvellement ouvert.
                    mix.muted |= all & !active;
                }
                mix.muted &= !selected;
            } else {
                mix.muted |= selected;
            }
        }
        let direct_only = target.is_some() && manual.is_some();
        if !direct_only
            && (!resume && (v.paused && !locked || v.held != crate::runtime::Mode::default())
                || v.restoration.is_some()
                || d.look.scene != v.scene)
        {
            return None;
        }
        let checked = if mode != v.mode && mode.sdk {
            d.openrgb.ready(mode.usb, v).ok()?;
            Some(d.openrgb.current().ok()?.clone())
        } else {
            None
        };
        if mode != v.mode
            && (d.openrgb.holds(v) || crate::runtime::allowed(mode, &v.owners).is_err())
        {
            return None;
        }
        d.preferences.trust.memory.previous = remember;
        if v.brightness > 0 {
            d.preferences.trust.memory.level = v.brightness;
        }
        if level != v.brightness {
            d.look.level = level;
        }
        if mode != v.mode {
            d.mode = mode;
            command(Command::StartLights(mode, v.scene, checked, mix, level));
        } else {
            if level != v.brightness {
                actions::apply(d);
            }
            if mix != v.lights {
                command(Command::LightMask(mix));
            }
        }
        if let Some((on, brightness)) = manual {
            command(Command::GoveeLight(on, brightness));
        }
        pending = mode != v.mode || mix != v.lights || level != v.brightness || manual.is_some();
    }
    Some(Shown {
        mix,
        level,
        pending,
    })
}

/// Avant une pause demandée par le téléphone, retenir ce qui était allumé.
pub(super) fn remember_lit(d: &mut Desk, v: &View) {
    let lit = zones(d, v)
        .iter()
        .filter(|z| z.active)
        .fold(0, |m, z| m | z.bit)
        & !v.lights.muted;
    d.preferences.trust.memory.previous = (lit != 0).then_some(lit);
}

pub(super) fn paused_outputs(d: &Desk, v: &View) -> bool {
    d.preferences.trust.memory.previous.is_some() || v.held != crate::runtime::Mode::default()
}

// Au plus seize couleurs réellement envoyées, réparties sur l’appareil.
fn emitted(pixels: &[Color]) -> String {
    use std::fmt::Write;
    let n = pixels.len().min(16);
    let mut text = String::with_capacity(n * 6);
    for i in 0..n {
        let [r, g, b] = pixels[i * pixels.len() / n];
        let _ = write!(text, "{r:02x}{g:02x}{b:02x}");
    }
    text
}

pub(super) fn show(d: &Desk, v: &View, now: Shown, writable: bool, chosen: bool) -> Value {
    let Shown {
        mix,
        level,
        pending,
    } = now;
    let devices = zones(d, v);
    let lit = |z: &Zone| {
        if z.key == "govee"
            && let Some((on, _)) = v.govee
        {
            return on;
        }
        z.active && mix.muted & z.bit == 0 && level > 0
    };
    let brightness = |z: &Zone| {
        let lamp = v.govee.filter(|_| z.key == "govee").map(|(_, n)| n);
        usize::from(lamp.or(mix.levels[z.index]).unwrap_or(100))
    };
    let pixels = |z: &Zone| {
        let stream = z.active && (z.key != "govee" || v.mode.rope.enabled());
        v.samples.get(z.key).filter(|_| stream)
    };
    // Une zone, ou toutes celles d’un appareil : couleurs bout à bout, luminosité moyenne.
    let row = |id: &str, name: &str, zones: &[&Zone]| {
        let on = zones.iter().any(|z| lit(z));
        let mut colors = Vec::new();
        for z in zones {
            let shown = lit(z);
            let part = pixels(z).into_iter().flatten();
            colors.extend(part.map(|c| if shown { *c } else { [0; 3] }));
        }
        let leds = Some(colors.len()).filter(|n| *n > 0);
        json!({"id":id,"name":name,"on":on,
            "brightness":zones.iter().map(|z| brightness(z)).sum::<usize>() / zones.len(),
            "available":zones.iter().any(|z| z.available),"active":zones.iter().any(|z| z.active),
            "kind":zones[0].kind(),"source":zones[0].source(),"leds":leds,
            "colors":leds.filter(|_| on).map(|_| emitted(&colors))})
    };
    let mut rows: Vec<Value> = Vec::new();
    for first in &devices {
        let id = first.device();
        if rows.iter().any(|r| r["id"] == id) {
            continue;
        }
        let zones: Vec<_> = devices.iter().filter(|z| z.device() == id).collect();
        let several = zones.len() > 1;
        let name = first.name.rsplit_once(" · ").filter(|_| several);
        let mut device = row(id, name.map_or(first.name, |n| n.0), &zones);
        let parts = zones.iter().filter(|_| several);
        device["zones"] = parts.map(|z| row(z.key, z.name, &[z])).collect();
        rows.push(device);
    }
    let leds: usize = devices.iter().filter_map(pixels).map(Vec::len).sum();
    let memory = &d.preferences.trust.memory;
    let state = if v.mode != crate::runtime::Mode::default() {
        "on"
    } else if v.paused {
        "paused"
    } else {
        "off"
    };
    let outputs = v.active.len() + v.sdk.len() + usize::from(v.mode.rope.enabled());
    let away = crate::desktop::away();
    json!({"scene":crate::i18n::text(d.look.scene.name()),"brightness":level,"on":devices.iter().any(lit),
        "devices":rows,"writable":writable,"pending":pending,
        "locked":away == Some(Away::Locked),"dark":away == Some(Away::Dark),
        "failed":v.alert.is_some() || v.lamp_issue.is_some(),
        "only":memory.only.as_ref().filter(|o| o.mix == v.lights || v.busy()).map(|o| o.key),
        "identify":memory.mark.map(|(key, _)| key),
        "sync":{"state":state,"since":v.since,"outputs":outputs,
            "zones":devices.iter().filter(|z| z.active).count(),"leds":leds},
        "look":app::look(d, v),"rules":app::summary(d),"pc":app::computer(chosen)})
}
