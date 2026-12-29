//! Session-only LED streaming. No address, protocol or consent in profiles.
mod session;
pub use session::{Session, Slot};
pub(crate) mod route;
#[cfg(test)]
mod tests;

use crate::engine::{self, Color, HEIGHT, PIXELS, WIDTH};
use std::net::Ipv4Addr;

const INVALID_IP: &str = "Saisis une adresse IPv4 privée.";
const INVALID_COUNT: &str = "Nombre de LED invalide.";
const UNAVAILABLE: &str = "Aucune liaison directe par câble ou Wi-Fi.";
const FAILED: &str = "Envoi UDP interrompu.";
const EXPIRED: &str = "Sortie arrêtée. Vérifie le bureau et l’aperçu.";

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Protocol {
    #[default]
    Wled,
    Ddp,
}
impl Protocol {
    pub fn port(self) -> u16 {
        match self {
            Self::Wled => 21324,
            Self::Ddp => 4048,
        }
    }
    pub fn max(self) -> usize {
        match self {
            Self::Wled => 490,
            Self::Ddp => 480,
        }
    }
    fn packet(self, pixels: &[Color]) -> Option<Vec<u8>> {
        if !(1..=self.max()).contains(&pixels.len()) {
            return None;
        }
        let mut data = Vec::with_capacity(10 + pixels.len() * 3);
        match self {
            // WLED DRGB releases realtime mode after two seconds of silence.
            Self::Wled => data.extend([2, 2]),
            Self::Ddp => {
                // DDP v1, Push, no sequence, RGB24, display 1, byte offset 0.
                data.extend([0x41, 0, 0x0b, 1, 0, 0, 0, 0]);
                data.extend(((pixels.len() * 3) as u16).to_be_bytes());
            }
        }
        data.extend_from_slice(pixels.as_flattened());
        Some(data)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mapping {
    #[default]
    Center,
    Perimeter,
    Solid,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub address: Ipv4Addr,
    pub protocol: Protocol,
    pub leds: usize,
    pub mapping: Mapping,
    pub reverse: bool,
}
impl Target {
    pub fn parse(
        ip: &str,
        protocol: Protocol,
        count: &str,
        mapping: Mapping,
        reverse: bool,
    ) -> Result<Self, &'static str> {
        let address = ip
            .parse::<Ipv4Addr>()
            .ok()
            .filter(Ipv4Addr::is_private)
            .ok_or(INVALID_IP)?;
        let leds = count
            .parse::<usize>()
            .ok()
            .filter(|n| {
                count.bytes().all(|b| b.is_ascii_digit()) && (1..=protocol.max()).contains(n)
            })
            .ok_or(INVALID_COUNT)?;
        Ok(Self {
            address,
            protocol,
            leds,
            mapping,
            reverse,
        })
    }

    fn pixels(&self, image: &[Color], level: u8) -> Option<Vec<Color>> {
        if image.len() != PIXELS || level > 100 || !(1..=self.protocol.max()).contains(&self.leds) {
            return None;
        }
        self.mapping.sample(image, level, self.leds, self.reverse)
    }
}
impl Mapping {
    pub(crate) fn sample(
        self,
        image: &[Color],
        level: u8,
        n: usize,
        reverse: bool,
    ) -> Option<Vec<Color>> {
        if image.len() != PIXELS || level > 100 || !(1..=512).contains(&n) {
            return None;
        }
        if self == Mapping::Solid {
            let avg = engine::average(image.iter())?;
            return Some(vec![engine::dim(avg, level); n]);
        }
        let mut pixels = Vec::with_capacity(n);
        for i in 0..n {
            let i = if reverse { n - i - 1 } else { i };
            pixels.push(engine::dim(image[self.index(i, n)], level));
        }
        Some(pixels)
    }

    pub(crate) fn index(self, i: usize, n: usize) -> usize {
        debug_assert!(i < n && self != Mapping::Solid);
        if self == Mapping::Center {
            WIDTH * (HEIGHT / 2) + (2 * i + 1) * WIDTH / (2 * n)
        } else {
            // Suivre le contour dans le sens horaire en comptant chaque coin une seule fois.
            let (w, h) = (WIDTH - 1, HEIGHT - 1);
            let at = i * (2 * w + 2 * h) / n;
            if at < w {
                at
            } else if at < w + h {
                (at - w) * WIDTH + w
            } else if at < 2 * w + h {
                PIXELS - 1 - (at - w - h)
            } else {
                (2 * w + 2 * h - at) * WIDTH
            }
        }
    }
}
