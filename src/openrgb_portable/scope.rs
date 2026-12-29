//! Seuls les détecteurs choisis du catalogue authentifié peuvent être activés.
use super::{Check, INVALID, verify_preset};
use crate::openrgb::direct::Claims;

const COMPONENTS: u8 = 1;
const STUDIO: u8 = 2;
const USB: u8 = 4;
const GPU: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope(pub(super) u8);
impl Default for Scope {
    fn default() -> Self {
        Self(COMPONENTS)
    }
}
impl Scope {
    pub const GROUPS: [&str; 4] = [
        "Corsair DRAM · EVGA RTX 3080 FTW3 Ultra LHR",
        "Razer · BlackWidow V4 X, Goliathus Extended, Base Station Chroma",
        "USB · ASUS, Corsair, Logitech, Nollie, Razer, SteelSeries",
        "GPU · ASUS, Gigabyte, MSI",
    ];
    pub fn selected(self, i: usize) -> bool {
        self.0 & (1 << i) != 0
    }
    pub fn toggle(&mut self, i: usize) {
        self.0 ^= 1 << i;
    }
    pub fn check(self) -> Check<()> {
        (1..=15)
            .contains(&self.0)
            .then_some(())
            .ok_or_else(|| "Choisir un appareil".into())
    }
    pub(super) fn claims(self) -> Claims {
        Claims {
            memory: self.0 & COMPONENTS != 0,
            evga: self.0 & COMPONENTS != 0,
            razer: self.0 & (STUDIO | USB) != 0,
        }
    }
    pub(super) fn allows_native(self, usb: u8) -> bool {
        self.0 & USB == 0 && (self.0 & STUDIO == 0 || usb & 0b111 == 0)
    }

    pub(super) fn preset(self, input: Vec<u8>) -> Check<Vec<u8>> {
        self.check()?;
        verify_preset(&input)?;
        if self == Self::default() {
            return Ok(input);
        }
        let mut settings: serde_json::Value =
            serde_json::from_slice(&input).map_err(|_| INVALID)?;
        let names = settings["Detectors"]["detectors"]
            .as_object_mut()
            .ok_or(INVALID)?;
        if self.0 & COMPONENTS == 0 {
            names.values_mut().for_each(|v| *v = false.into());
        }
        let mut enable = |name: &str| -> Check<()> {
            *names.get_mut(name).ok_or(INVALID)? = true.into();
            Ok(())
        };
        if self.0 & STUDIO != 0 {
            enable("Razer Blackwidow V4 X")?;
            enable("Razer Goliathus Extended")?;
            enable("Razer Base Station Chroma")?;
        }
        // Les noms bornent la détection du kit. Le routage utilise les capacités du SDK.
        for (flag, table) in [
            (
                USB,
                include_str!("../../tools/tests/fixtures/openrgb/peripherals.tsv"),
            ),
            (GPU, include_str!("../openrgb/graphics.tsv")),
        ] {
            if self.0 & flag != 0 {
                for row in table.lines().skip(1) {
                    let name = row.split_once('\t').ok_or(INVALID)?.0;
                    // Ces Apex et le hub iCUE LINK nécessitent une libération par
                    // le destructeur du pilote, que l’arrêt du serveur CLI ne garantit pas.
                    if matches!(
                        name.strip_prefix("SteelSeries Apex ")
                            .and_then(|s| s.split_whitespace().next()),
                        Some("5" | "7" | "9" | "Pro")
                    ) {
                        continue;
                    }
                    enable(name)?;
                }
            }
        }
        serde_json::to_vec(&settings).map_err(|_| INVALID.into())
    }
}
