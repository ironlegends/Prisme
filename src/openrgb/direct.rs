//! Optional external SDK peripherals.
use super::*;
use crate::{
    engine::{Color, Frame, Picture},
    lan::Mapping,
};

pub(super) const BYTES: usize = 6 + 512 * 4;
pub const LIMIT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Map {
    Strip(Mapping, bool),
    Layout(bool),
    Studio,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub id: u32,
    pub name: String,
    pub leds: usize,
    kind: u32,
    razer: bool,
    identity: u64,
    pub studio: Option<&'static str>,
    layout: Option<layout::Layout>,
    pub mapping: Option<Map>,
}

impl Peer {
    pub fn layout_name(&self) -> Option<&'static str> {
        self.layout.as_ref()?;
        Some(if matches!(self.kind, 5 | 18) {
            "Grille"
        } else {
            "Zones"
        })
    }
    /// Mode Direct déjà actif. Aucun accès au bus ni changement de mode.
    pub(super) fn from_device(device: &Descriptor) -> Option<Self> {
        let Capabilities {
            id,
            kind,
            leds,
            identity,
            ..
        } = device.caps;
        let name = device.name;
        if !device.active_direct()
            || !(1..=512).contains(&leds)
            || name.is_empty()
            || name.len() > 120
            || name.chars().any(|ch| {
                ch.is_control() || matches!(ch,'\u{202A}'..='\u{202E}'|'\u{2066}'..='\u{2069}')
            })
            || !catalog::admitted(device)
        {
            return None;
        }
        Some(Self {
            id,
            name: name.to_owned(),
            razer: device.vendor == b"Razer" || name.starts_with("Razer "),
            leds,
            kind,
            identity,
            studio: catalog::studio_key(device),
            layout: layout::positions(kind, &device.zones, leds),
            mapping: None,
        })
    }
}

#[cfg(test)]
pub(super) fn candidate(id: u32, bytes: &[u8]) -> Result<Option<Peer>, String> {
    Ok(Peer::from_device(&Descriptor::parse(id, bytes)?))
}

#[cfg(test)]
pub(crate) fn fake(id: u32) -> Peer {
    Peer {
        id,
        name: "Strip".into(),
        leds: 200,
        kind: 4,
        razer: false,
        identity: 0,
        studio: None,
        layout: None,
        mapping: None,
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Claims {
    pub memory: bool,
    pub razer: bool,
    pub evga: bool,
}
impl Claims {
    pub fn check(self, owners: &[String]) -> Result<(), String> {
        if self.memory {
            crate::runtime::check_memory_bus(owners)?;
        }
        if let Some(owner) = owners.iter().find(|item| {
            self.razer && crate::hardware::synapse(item)
                || self.evga && item.as_str() == "precisionx_x64.exe"
        }) {
            return Err(format!("Ferme {owner} avant d’activer ces sorties."));
        }
        Ok(())
    }
}
impl Inventory {
    pub(crate) fn claims(&self) -> Claims {
        Claims {
            memory: self.targets.iter().any(|s| s.starts_with("ram"))
                || self
                    .direct
                    .iter()
                    .any(|p| p.kind == 1 && p.mapping.is_some()),
            razer: self.direct.iter().any(|p| p.mapping.is_some() && p.razer),
            evga: self.targets.iter().any(|s| s == "gpu"),
        }
    }

    pub fn direct_selected(&self) -> usize {
        self.direct.iter().filter(|p| p.mapping.is_some()).count()
    }
    pub fn active_targets(&self) -> usize {
        self.targets.len() + self.direct_selected()
    }
    pub fn active_points(&self) -> usize {
        self.points
            + self
                .direct
                .iter()
                .filter(|p| p.mapping.is_some())
                .map(|p| p.leds)
                .sum::<usize>()
    }
    pub(super) fn confirm(&mut self, checked: Option<&Self>) -> Result<(), String> {
        let mut fresh = self.clone();
        if let Some(previous) = checked {
            for (a, b) in fresh.direct.iter_mut().zip(&previous.direct) {
                a.mapping = b.mapping;
            }
        }
        fresh.matches_probe(checked)?;
        self.direct = fresh.direct;
        Ok(())
    }
}
impl Server {
    pub fn confirm(
        &mut self,
        checked: Option<&Inventory>,
        usb: u8,
        known: impl Fn(&str) -> bool,
    ) -> Result<(), String> {
        let mut fresh = self.inventory();
        fresh.confirm(checked)?;
        fresh.validate(usb, known)?;
        self.direct = fresh.direct;
        Ok(())
    }
    pub(super) fn send_direct(
        &mut self,
        samples: &[(u32, Vec<Color>)],
        closed: impl Fn() -> bool,
    ) -> Result<(), String> {
        let mut out = Sender(&mut self.socket, &self.controllers, &closed);
        for (id, colors) in samples {
            let peer = self
                .direct
                .iter()
                .find(|d| d.id == *id && d.mapping.is_some())
                .ok_or(INVALID)?;
            if colors.len() != peer.leds || !(1..=512).contains(&peer.leds) {
                return Err(INVALID.into());
            }
            let size = 6 + 4 * peer.leds;
            let mut data = [0; BYTES];
            data[..4].copy_from_slice(&(size as u32).to_le_bytes());
            data[4..6].copy_from_slice(&(peer.leds as u16).to_le_bytes());
            for (pixel, rgb) in data[6..size].as_chunks_mut::<4>().0.iter_mut().zip(colors) {
                pixel[..3].copy_from_slice(rgb);
            }
            if !out.send(peer.id, 1050, &data[..size])? {
                break;
            }
            self.stats.direct_frames += 1;
        }
        Ok(())
    }
}

// Only final LED colors cross the worker boundary, never a desktop image.
pub(super) struct Binding {
    id: u32,
    mapping: Map,
    leds: usize,
    studio: Option<&'static str>,
    layout: Option<layout::Layout>,
    previous: Option<(Instant, Vec<Color>)>,
}
impl Binding {
    pub(super) fn selected(peer: &Peer) -> Option<Self> {
        Some(Self {
            id: peer.id,
            mapping: peer.mapping?,
            leds: peer.leds,
            studio: peer.studio,
            layout: peer.layout.clone(),
            previous: None,
        })
    }
    pub(super) fn clear(&mut self) {
        self.previous = None;
    }
}
pub(super) fn select(
    bindings: &mut [Binding],
    frame: &Frame,
    pic: &Picture,
    level: u8,
    now: Instant,
) -> Result<Vec<(u32, Vec<Color>)>, String> {
    if bindings.is_empty() {
        return Ok(Vec::new());
    }
    let preview;
    let image = if pic.pixels().len() == crate::engine::PIXELS
        || bindings.iter().all(|b| b.mapping == Map::Studio)
    {
        pic.pixels()
    } else {
        preview = crate::engine::preview(pic.pixels());
        &preview
    };
    let mut selected = Vec::new();
    for b in bindings {
        let colors = match b.mapping {
            Map::Studio => {
                let key = b.studio.ok_or(INVALID)?;
                let Some(colors) = frame.get(key) else {
                    continue;
                };
                if key == "keyboard" {
                    crate::usb::keyboard_grid(colors).ok_or(INVALID)?.to_vec()
                } else if colors.len() == b.leds {
                    colors.clone()
                } else {
                    return Err(INVALID.into());
                }
            }
            Map::Strip(path, reverse) => {
                path.sample(image, level, b.leds, reverse).ok_or(INVALID)?
            }
            Map::Layout(reverse) if level <= 100 => b
                .layout
                .as_ref()
                .ok_or(INVALID)?
                .iter()
                .map(|p| crate::engine::dim(image[p[usize::from(reverse)]], level))
                .collect(),
            _ => return Err(INVALID.into()),
        };
        if b.previous.as_ref().is_some_and(|(last, prev)| {
            *prev == colors && now.saturating_duration_since(*last) < stream::REFRESH
        }) {
            continue;
        }
        b.previous = Some((now, colors.clone()));
        selected.push((b.id, colors));
    }
    Ok(selected)
}
