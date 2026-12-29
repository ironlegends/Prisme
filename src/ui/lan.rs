//! Manual LAN destinations. Addresses and lengths live in session-only edit controls.
use super::*;
use crate::govee::{self, Binding, ZoneMap};
use crate::lan::{Mapping, Protocol, Session, Slot, Target};
#[cfg(test)]
mod tests;

const PAIR: &str = "Associer cette lampe à Prisme pour cette session ?";
const SELECT: &str = "Choisir un appareil";
#[derive(Default)]
pub(super) struct Search {
    job: Option<std::thread::JoinHandle<Result<Vec<Binding>, String>>>,
    found: Vec<Binding>,
    epoch: u64,
}

impl Drop for Search {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            let _ = job.join();
        }
    }
}

const READ_ONLY: &str = "Banc d’essai en lecture seule.";
const HELP: &str = "Utilise une IPv4 privée du même réseau Ethernet ou Wi-Fi.";
const QUESTION: &str = "Envoyer les couleurs de la scène à ce contrôleur pour cette session ?";
const PRIVACY: &str =
    "Les couleurs peuvent refléter l’écran. Les paquets UDP ne sont pas chiffrés.";
const POWER: &str = "Les LED peuvent s’allumer ou rester allumées après l’arrêt.";
const BACKGROUND: &str = "L’envoi continue en arrière-plan. Utilise Pause pour tout arrêter.";
const SENT: &str = "UDP envoyé, réception non confirmée";
const BUSY: &str = "En attente de l’image";

const PROTOCOLS: [Protocol; 2] = [Protocol::Wled, Protocol::Ddp];
const MAPS: [Mapping; 3] = [Mapping::Center, Mapping::Perimeter, Mapping::Solid];
const BASE: u32 = 5810;

fn name(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::Wled => "WLED",
        Protocol::Ddp => "DDP",
    }
}
fn layout_name(mapping: Mapping) -> &'static str {
    match mapping {
        Mapping::Center => "Centre",
        Mapping::Perimeter => "Contour",
        Mapping::Solid => "Unie",
    }
}

fn zone_name(b: Binding, layout: ZoneMap) -> String {
    use crate::i18n::tr;
    match layout {
        ZoneMap::Auto => tr("Auto").into_owned(),
        ZoneMap::Blend(n) if b.device.warm_white() => {
            format!("{n} · {} · {}", tr("Moyenne"), tr("Luminosité"))
        }
        ZoneMap::Blend(n) => format!("{n} · {}", tr("Moyenne")),
        ZoneMap::Mask(n) | ZoneMap::Raw(n) => format!("{n} · {}", tr("Zones")),
    }
}

fn ready_to_pair(v: &View, search: &Search) -> bool {
    !v.mode.rope.enabled() && !v.busy() && v.restoration.is_none() && search.job.is_none()
}

fn row(s: &mut Sheet, [x, y, w, h]: Area, index: usize, slot: &Slot, v: &View) {
    let id = BASE + index as u32 * 10;
    let busy = slot.active();
    let status = if let Some(issue) = slot.issue {
        (issue, DANGER)
    } else if slot.sent() {
        (SENT, SKY)
    } else if busy {
        ("Connexion…", GOLD)
    } else {
        ("Inactif", SOFT)
    };
    s.panel([x, y, w, h]);
    s.bg = PANEL;
    let extra = w - 854;
    let widths = [
        112 + extra / 6,
        166 + extra / 4,
        96 + extra / 8,
        127 + extra / 6,
        159 + extra / 6,
    ];
    let mut left = x + 14;
    let mut controls = [[0; 4]; 6];
    let top = y + (h - 70) / 2;
    for (i, area) in controls.iter_mut().enumerate() {
        let width = widths.get(i).copied().unwrap_or(x + w - left - 14);
        *area = [left, top + 30, width, 38];
        left += width + 10;
    }
    let [protocol, address, count, map, reverse, action] = controls;
    s.text(
        [protocol[0], top, protocol[2], 23],
        format!("LAN   0{}", index + 1),
        14,
        600,
        INK,
    );
    s.meta([address[0], top, address[2], 23], "IPv4");
    s.meta(
        [count[0], top, count[2] + 7, 23],
        format!("LED  1–{}", slot.protocol.max()),
    );
    s.text(
        [map[0], top, x + w - 14 - map[0], 23],
        format!("UDP {}   ·   {}", slot.protocol.port(), status.0),
        13,
        500,
        status.1,
    );
    s.combo(id, protocol, "Contrôleur", name(slot.protocol))
        .when(!busy, "Arrêter");
    s.field(id + 1, address, "IPv4").when(!busy, "Arrêter");
    s.field(id + 2, count, "LED").when(!busy, "Arrêter");
    s.combo(id + 3, map, "Disposition", layout_name(slot.mapping))
        .when(!busy, "Arrêter");
    s.toggle(id + 4, reverse, "Inverser le sens", slot.reverse)
        .when(
            !busy && slot.mapping != Mapping::Solid,
            "Paramètre inactif dans ce mode.",
        );
    if busy {
        s.danger(id + 5, action, "Arrêter");
    } else {
        s.btn(id + 5, action, "Activer")
            .explain(QUESTION)
            .when(!v.paused, "En pause")
            .when(!v.pending, BUSY)
            .when(!cfg!(any(test, feature = "studio-lab")), READ_ONLY);
    }
    s.bg = BG;
}

fn draw(s: &mut Sheet, session: &Session, search: &Search, v: &View, [x, y, w, h]: Area) -> bool {
    if !session.expanded {
        s.link(
            5800,
            [x + w - 450, y, 113, 35],
            if session.active() {
                format!("LAN  ·  {}", session.count())
            } else {
                "LAN".to_string()
            },
            "\u{E968}",
        )
        .explain("Éclairage réseau");
        return false;
    }
    let busy = search.job.is_some();
    let ready = ready_to_pair(v, search);
    s.btn(
        5802,
        [x, y, 172, 36],
        if busy {
            "Vérification…"
        } else {
            "Govee · Actualiser"
        },
    )
    .when(ready, "Arrêter")
    .when(!cfg!(any(test, feature = "studio-lab")), READ_ONLY);
    let label = v.paired.map_or_else(
        || format!("{}  ·  {}", crate::i18n::tr(SELECT), search.found.len()),
        |b| b.device.label(),
    );
    let mut help_width = w;
    if let Some(b) = v.paired.filter(|b| b.device.on_lan_list()) {
        help_width -= 288;
        s.combo(
            5804,
            [x + w - 280, y + 39, 280, 30],
            "Disposition",
            zone_name(b, b.layout),
        )
        .when(ready, "Arrêter")
        .when(!cfg!(any(test, feature = "studio-lab")), READ_ONLY);
    }
    s.combo(5803, [x + 180, y, w - 514, 36], "Govee", label)
        .when(
            ready && (!search.found.is_empty() || v.paired.is_some()),
            "Actualiser",
        )
        .when(!cfg!(any(test, feature = "studio-lab")), READ_ONLY);
    s.link(5800, [x + w - 326, y, 154, 36], "Appareils", "\u{E72B}");
    s.danger(5801, [x + w - 162, y, 162, 36], "LAN  ·  Arrêter")
        .when(session.active(), "Inactif");
    s.meta([x, y + 39, help_width, 26], HELP);
    let height = ((h - 102) / 4).min(128);
    for (index, slot) in session.slots.iter().enumerate() {
        row(
            s,
            [x, y + 72 + (height + 10) * index as i32, w, height],
            index,
            slot,
            v,
        );
    }
    true
}

pub(super) fn panel(s: &mut Sheet, d: &Desk, v: &View, a: Area) -> bool {
    draw(s, &d.lan, &d.govee, v, a)
}

fn consent(t: Target) -> String {
    format!(
        "{QUESTION}\n\n{}   ·   {}:{}   ·   {} LED   ·   {}\n\n{PRIVACY}\n{POWER}\n{BACKGROUND}",
        name(t.protocol),
        t.address,
        t.protocol.port(),
        t.leds,
        layout_name(t.mapping)
    )
}

pub(super) fn tick(d: &mut Desk, v: &View) {
    devices::settle(d, v);
    let search = &mut d.govee;
    if search.job.as_ref().is_some_and(|j| j.is_finished()) {
        let job = search.job.take().unwrap();
        match job.join() {
            Ok(Ok(found)) if !found.is_empty() => search.found = found,
            Ok(Err(e)) => d.note = e,
            _ => d.note = "Govee introuvable sur le LAN".into(),
        }
    }
    if !search.found.is_empty() && search.epoch != crate::desktop::output_epoch() {
        search.found.clear();
    }
    if d.lan.active()
        && let Some(issue) = d.lan.tick(&v.preview, v.brightness, v.preview_at, v.paused)
    {
        d.note = issue.into();
    }
}

pub(super) fn click(hwnd: HWND, d: &mut Desk, v: &View, id: u32) -> Result<(), String> {
    if d.page != 3 {
        return Ok(());
    }
    if id == 5800 {
        d.lan.expanded = !d.lan.expanded;
        return Ok(());
    }
    if !d.lan.expanded {
        return Ok(());
    }
    if id == 5801 {
        d.lan.stop();
        return Ok(());
    }
    if matches!(id, 5802..=5804) {
        let search = &mut d.govee;
        if cfg!(any(test, feature = "studio-lab")) {
            return Err(READ_ONLY.into());
        }
        if !ready_to_pair(v, search) {
            return Err("Arrêter".into());
        }
        let epoch = crate::desktop::output_epoch();
        if id == 5802 {
            crate::runtime::allowed(
                Mode {
                    rope: LampMode::Solid,
                    ..Default::default()
                },
                &crate::hardware::owners()?,
            )?;
            search.epoch = epoch;
            search.found.clear();
            search.job = Some(
                std::thread::Builder::new()
                    .name("Prisme Govee".into())
                    .spawn(move || govee::discover(epoch))
                    .map_err(|e| e.to_string())?,
            );
            return Ok(());
        }
        let binding = if id == 5804 {
            let Some(mut b) = v.paired else { return Ok(()) };
            let choices = b.layouts();
            if choices.len() < 2 {
                return Ok(());
            }
            let Some(layout) =
                native::choose(hwnd, id, &choices, b.layout, |layout| zone_name(b, layout))
            else {
                return Ok(());
            };
            if layout == b.layout {
                return Ok(());
            }
            b.layout = layout;
            Some(b)
        } else {
            let mut labels = search
                .found
                .iter()
                .map(|b| b.device.label())
                .collect::<Vec<_>>();
            if v.paired.is_some() {
                labels.push("Retirer".into());
            }
            if labels.is_empty() {
                return Ok(());
            }
            let Some(i) = native::menu(hwnd, id, &labels, None) else {
                return Ok(());
            };
            search.found.get(i).copied()
        };
        if let Some(b) = binding {
            if id == 5803 && search.epoch != epoch {
                return Err("Actualiser".into());
            }
            if d.lan.uses(b.device.addr) {
                return Err("Cette adresse est déjà utilisée.".into());
            }
            let mut label = b.device.label();
            if id == 5804 {
                label.push_str(&format!("  ·  {}", zone_name(b, b.layout)));
            }
            if !actions::ask(
                hwnd,
                "Prisme · Govee",
                &format!("{PAIR}\n\n{label}\n\n{PRIVACY}"),
            ) {
                return Ok(());
            }
        }
        let now = snapshot();
        if crate::desktop::output_epoch() == epoch
            && now.paired == v.paired
            && ready_to_pair(&now, search)
        {
            #[cfg(feature = "mobile-trust-rgb-owner")]
            trust_settings::forget_lamp(d);
            d.mode.rope = LampMode::Off;
            command_at(Command::Pair(binding), epoch);
        }
        return Ok(());
    }
    let Some(offset) = id.checked_sub(BASE) else {
        return Ok(());
    };
    let index = (offset / 10) as usize;
    let Some(slot) = d.lan.slots.get_mut(index) else {
        return Ok(());
    };
    match offset % 10 {
        5 if slot.active() => slot.stop(),
        _ if slot.active() => {}
        0 => {
            if let Some(protocol) = native::choose(hwnd, id, &PROTOCOLS, slot.protocol, name) {
                slot.protocol = protocol;
                slot.issue = None;
            }
        }
        3 => {
            if let Some(mapping) = native::choose(hwnd, id, &MAPS, slot.mapping, layout_name) {
                slot.mapping = mapping;
                if slot.mapping == Mapping::Solid {
                    slot.reverse = false;
                }
            }
        }
        4 if slot.mapping != Mapping::Solid => slot.reverse = !slot.reverse,
        5 => {
            if cfg!(any(test, feature = "studio-lab")) {
                return Err(READ_ONLY.into());
            }
            if !v.playing() {
                return Err(BUSY.into());
            }
            let ip = actions::edit(hwnd, id as i32 - 4);
            let count = actions::edit(hwnd, id as i32 - 3);
            let target = Target::parse(&ip, slot.protocol, &count, slot.mapping, slot.reverse)?;
            if v.paired.is_some_and(|b| b.device.addr == target.address) {
                return Err("Cette adresse est déjà utilisée.".into());
            }
            let epoch = crate::desktop::output_epoch();
            if actions::ask(hwnd, "Prisme · LAN", &consent(target)) {
                let now = snapshot();
                if !now.playing() || now.scene != v.scene {
                    return Err(BUSY.into());
                }
                d.lan.start(index, target, epoch)?;
            }
        }
        _ => {}
    }
    Ok(())
}
