//! Contraintes des sorties Direct. Les bus sensibles gardent leurs identités qualifiées.
use super::Descriptor;

const LOCAL: u32 = 1;
const PER_LED: u32 = 1 << 5;

pub(super) struct Zone<'a> {
    pub name: &'a [u8],
    pub kind: u32,
    pub min: usize,
    pub max: usize,
    pub leds: usize,
    pub matrix: &'a [u8],
    pub custom: bool,
}

impl Zone<'_> {
    fn fixed(&self, n: usize) -> bool {
        !self.custom
            && self.matrix.is_empty()
            && (self.min, self.max, self.leds) == (n, n, n)
            && self.kind == u32::from(n > 1)
    }

    fn fan(&self) -> bool {
        match self.name {
            b"iCUE LINK LX RGB" => self.fixed(18),
            b"iCUE LINK QX RGB" => self.fixed(34),
            b"iCUE LINK RX RGB" | b"iCUE LINK RX RGB MAX" => self.fixed(8),
            _ => false,
        }
    }
}

fn address(location: &[u8]) -> Option<&str> {
    let bus = location.strip_prefix(b"I2C: ")?;
    let (bus, address) = bus.split_at_checked(bus.len().checked_sub(4)?)?;
    bus.strip_suffix(b", address ").filter(|s| !s.is_empty())?;
    std::str::from_utf8(address).ok()
}

fn profile(table: &'static str, name: &str) -> Option<(&'static str, &'static str)> {
    let row = table
        .lines()
        .skip(1)
        .find_map(|row| row.strip_prefix(name)?.strip_prefix('\t'))?;
    let mut fields = row.split('\t');
    Some((fields.next()?, fields.next()?))
}

fn corsair(d: &Descriptor, family: &str, layout: &str) -> bool {
    if d.vendor != b"Corsair" || d.caps.active != 0 {
        return false;
    }
    match (d.caps.kind, family, d.description, d.zones.as_slice()) {
        (1, "dram", b"Corsair DRAM RGB Device", [z]) => {
            layout.parse::<usize>() == Ok(d.caps.leds)
                && matches!(d.caps.leds, 10 | 12)
                && z.name == b"Corsair DRAM"
                && z.fixed(d.caps.leds)
                && matches!(
                    address(d.location).map(str::as_bytes),
                    Some([b'0', b'x', b'1' | b'5', b'8'..=b'9' | b'A'..=b'F'])
                )
        }
        (3, "link", b"iCUE Link Device", zones) => {
            layout == "fans" && hid(d) && zones.iter().all(Zone::fan)
        }
        _ => false,
    }
}

fn hid(d: &Descriptor) -> bool {
    d.location
        .strip_prefix(b"HID: ")
        .is_some_and(|s| !s.is_empty())
}

// La disposition du studio exige la même position pour chaque LED, trous compris.
pub(super) fn studio_key(d: &Descriptor) -> Option<&'static str> {
    let [z] = d.zones.as_slice() else { return None };
    if d.vendor != b"Razer" || !hid(d) || d.flags & LOCAL == 0 || d.mode & PER_LED == 0 || z.custom
    {
        return None;
    }
    match (d.caps.kind, d.name, d.caps.leds) {
        (7, "Razer Goliathus Extended", 1) if z.fixed(1) => Some("pad"),
        (9, "Razer Base Station Chroma", 15) if z.fixed(15) => Some("base"),
        (5, "Razer Blackwidow V4 X", 132) if z.kind == 2 && z.leds == 132 => {
            let slots = crate::usb::keyboard_slots()
                .into_iter()
                .enumerate()
                .map(|(i, key)| if key { i as u32 } else { u32::MAX });
            z.matrix
                .iter()
                .copied()
                .eq([6u32, 22]
                    .into_iter()
                    .chain(slots)
                    .flat_map(u32::to_le_bytes))
                .then_some("keyboard")
        }
        _ => None,
    }
}

fn graphics(d: &Descriptor, family: &str, addr: &str) -> bool {
    if d.caps.kind != 2 || address(d.location) != Some(addr) {
        return false;
    }
    match (
        family,
        d.vendor,
        d.description,
        d.caps.active,
        d.zones.as_slice(),
    ) {
        ("fusion", b"Gigabyte", b"RGB Fusion GPU Device", 0, [z]) => {
            z.name == b"GPU Zone" && z.fixed(1)
        }
        ("fusion2", b"Gigabyte", b"Gigabyte RGB Fusion 2 GPU Device", 0, zones) => {
            zones.len() == 5
                && zones.iter().enumerate().all(|(i, z)| {
                    z.fixed(1) && z.name.strip_prefix(b"GPU zone ") == Some(&[b'1' + i as u8][..])
                })
        }
        ("msi2", b"MSI", b"MSI GPU V2 Device", 1, [z]) => z.name == b"GPU" && z.fixed(1),
        (key, b"ASUS", b"ENE SMBus Device", 0, [z]) => {
            (1..=10).contains(&d.caps.leds)
                && z.fixed(d.caps.leds)
                && key.strip_prefix("ene").is_some_and(|suffix| {
                    d.version.strip_prefix(b"AUMA0-E6K5-") == Some(suffix.as_bytes())
                })
        }
        _ => false,
    }
}

pub(super) fn admitted(d: &Descriptor) -> bool {
    let local = d.flags & LOCAL != 0
        && d.mode & PER_LED != 0
        && d.zones.iter().map(|z| z.leds).sum::<usize>() == d.caps.leds;
    // Une catégorie annoncée à tort ne doit jamais contourner les restrictions du bus.
    if let Some((family, addr)) = profile(include_str!("graphics.tsv"), d.name) {
        return local && graphics(d, family, addr);
    }
    if let Some((family, layout)) = profile(include_str!("components.tsv"), d.name) {
        return local && corsair(d, family, layout);
    }
    if matches!(
        d.name,
        "SteelSeries Rival 5" | "Razer Chroma Addressable RGB Controller"
    ) || matches!(
        d.description,
        b"Razer Addressable Device" | b"iCUE Link Device" | b"Corsair DRAM RGB Device"
    ) || d.location.starts_with(b"I2C: ")
    {
        return false;
    }
    match d.caps.kind {
        // Les périphériques déjà utilisables depuis la 0.7 peuvent omettre les drapeaux.
        4..=10 | 18 => true,
        // Lampes, enceintes, boîtiers, micros, accessoires et écrans USB locaux.
        11 | 12 | 15..=17 | 20 => {
            local
                && hid(d)
                && d.vendor != b"Govee"
                && d.zones
                    .iter()
                    .all(|z| !z.custom && (z.min..=z.max).contains(&z.leds) && z.kind <= 2)
        }
        _ => false,
    }
}
