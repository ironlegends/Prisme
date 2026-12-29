//! Lecture unique des capacités SDK 6. Seuls les compteurs et les indices sortent du processus.
use super::{Cursor, GPU, GPU_LEDS, INVALID, RAM, catalog::Zone};
use std::{
    hash::{BuildHasher, RandomState},
    sync::LazyLock,
};

const AUTO_SAVE: u32 = 1 << 9;
const REMOTE_VIRTUAL_HIDDEN: u32 = 2 | 4 | 8;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Capabilities {
    pub id: u32,
    pub kind: u32,
    pub modes: usize,
    pub active: usize,
    pub direct: Option<usize>,
    pub zones: usize,
    pub leds: usize,
    #[serde(skip)]
    pub(super) identity: u64,
    #[serde(skip)]
    pub(crate) govee: bool,
}

pub(super) struct Descriptor<'a> {
    pub caps: Capabilities,
    pub name: &'a str,
    pub vendor: &'a [u8],
    pub description: &'a [u8],
    pub version: &'a [u8],
    pub location: &'a [u8],
    pub flags: u32,
    pub mode: u32,
    pub zones: Vec<Zone<'a>>,
    labels: &'a [u8],
}

impl<'a> Descriptor<'a> {
    pub fn parse(id: u32, bytes: &'a [u8]) -> Result<Self, String> {
        let mut c = Cursor(bytes);
        if c.u32()? as usize != bytes.len() {
            return Err(INVALID.into());
        }
        Self::read(id, c)
    }

    pub fn read(id: u32, mut c: Cursor<'a>) -> Result<Self, String> {
        let start = c.0;
        let kind = c.u32()?;
        let name = c.string()?;
        let vendor = c.opaque_string()?.to_bytes();
        let description = c.opaque_string()?.to_bytes();
        let version = c.opaque_string()?.to_bytes();
        c.opaque_string()?; // Numéro de série, jamais conservé.
        let location = c.opaque_string()?.to_bytes();
        let modes = c.count()?;
        let header = &start[..start.len() - c.0.len()];
        let active = c.u32()? as usize;
        let layout = c.0;
        let mode = c.direct_mode(modes, Some(active))?;
        let zones = c.zones()?;
        let leds = c.count()?;
        let labels = c.0;
        for _ in 0..leds {
            c.opaque_string()?;
        }
        // SetCustomMode change l’indice actif, comparé séparément. Les couleurs varient par image.
        // Le secret aléatoire reste local au processus.
        static SEED: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        let layout = &layout[..layout.len() - c.0.len()];
        let (flags, metadata) = c.tail(leds)?;
        let identity = SEED.hash_one((header, layout, metadata));
        let direct = mode.filter(|(_, f)| flags & REMOTE_VIRTUAL_HIDDEN == 0 && f & AUTO_SAVE == 0);
        Ok(Self {
            caps: Capabilities {
                id,
                kind,
                modes,
                active,
                direct: direct.map(|m| m.0),
                zones: zones.len(),
                leds,
                identity,
                govee: vendor == b"Govee" || name.starts_with("Govee "),
            },
            name,
            vendor,
            description,
            version,
            location,
            flags,
            mode: direct.map_or(0, |m| m.1),
            zones,
            labels,
        })
    }

    pub fn active_direct(&self) -> bool {
        self.caps.direct == Some(self.caps.active)
    }

    // Seules ces deux intégrations historiques ont un contrat SetCustomMode et un profil Prisme.
    pub fn dedicated(
        &self,
        require_active: bool,
    ) -> Result<Option<(&'static str, Vec<usize>)>, String> {
        let key = match (self.caps.kind, self.name) {
            (2, GPU) => "gpu",
            (1, RAM) if self.location.ends_with(b", address 0x59") => "ram89",
            (1, RAM) if self.location.ends_with(b", address 0x5B") => "ram91",
            _ => return Ok(None),
        };
        if self.caps.direct.is_none() || require_active && !self.active_direct() {
            return Err(format!("Mode Direct par LED absent ({key})."));
        }
        let count = self.caps.leds;
        if (self.name == GPU && !(1..=4).contains(&count)) || (self.name == RAM && count != 10) {
            return Err(format!("Échange OpenRGB interrompu ({key}, {count} LED)."));
        }
        let mut c = Cursor(self.labels);
        let mut order = Vec::with_capacity(count);
        for i in 0..count {
            let label = c.string()?;
            let index = if self.name == GPU {
                GPU_LEDS
                    .iter()
                    .position(|s| *s == label)
                    .ok_or("Échange OpenRGB interrompu (EVGA zone).")?
            } else {
                i
            };
            if order.contains(&index) {
                return Err("Échange OpenRGB interrompu (EVGA zone).".into());
            }
            order.push(index);
        }
        Ok(Some((key, order)))
    }
}
