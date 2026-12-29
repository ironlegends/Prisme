//! Dispositions LAN limitées à la session. Le nombre de zones à l’écran ne prouve rien sur la lampe.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoneMap {
    #[default]
    Auto,
    Blend(u8),
    Mask(u8),
    Raw(u8),
}

impl Device {
    pub fn warm_white(self) -> bool {
        matches!(self.sku, "H7012" | "H7013")
    }
    // Sources et limites par référence dans docs/COMPATIBILITY.md.
    fn masks(self) -> Option<u8> {
        Some(match self.sku {
            "H612F" => 5,
            "H7062" | "H805A" => 6,
            "H6076" => 7,
            "H7056" => 8,
            "H705D" | "H805C" => 9,
            "H612C" | "H70C4" | "H70C5" | "H70C7" | "H70D1" | "H70D2" | "H80C5" => 10,
            "H3A53" | "H6087" | "H610A" | "H6167" => 12,
            "H60A1" => 13,
            "H6671" | "H80A1" => 14,
            "H616D" | "H618A" | "H618C" | "H618E" | "H618F" | "H7039" | "H705F" | "H802A" => 15,
            "H706B" => 16,
            "H612D" => 20,
            "H705E" => 21,
            _ => return None,
        })
    }
}

impl Binding {
    pub fn layouts(self) -> Vec<ZoneMap> {
        use ZoneMap::*;
        let mut menu = vec![Auto];
        if self.device.on_lan_list() {
            if let Some(n) = self.device.masks() {
                menu.push(Mask(n));
            }
            if self.device.sku == "H70C4" {
                menu.push(Raw(200));
            }
            menu.extend([1, 2, 3, 4, 6, 8, 10, 12].map(Blend));
        }
        menu
    }
    fn count(self) -> Result<usize, String> {
        match self.layout {
            ZoneMap::Blend(n) | ZoneMap::Mask(n) | ZoneMap::Raw(n)
                if self.layouts().contains(&self.layout) =>
            {
                Ok(usize::from(n))
            }
            _ => Err("Découpage Govee invalide".into()),
        }
    }
    pub(super) fn local_config(self) -> Result<Config, String> {
        let n = self.count()?;
        // Bandes modifiables, du bas vers le haut sur la H6076. Au-delà de 108
        // points, plusieurs LED peuvent partager une même cellule de l’écran.
        let areas = (0..n)
            .map(|i| {
                if self.device.sku == "H6076" && matches!(self.layout, ZoneMap::Mask(_)) {
                    let y = (n - 1 - i) * 9 / n;
                    return [0, y, 12, (n - i) * 9 / n - y];
                }
                let cells = n.min(108);
                let cell = i * cells / n;
                let rows = cells.div_ceil(12);
                let row = cell * rows / cells;
                let start = (row * cells).div_ceil(rows);
                let cols = ((row + 1) * cells).div_ceil(rows) - start;
                let x = (cell - start) * 12 / cols;
                let y = row * 9 / rows;
                [
                    x,
                    y,
                    (cell - start + 1) * 12 / cols - x,
                    (row + 1) * 9 / rows - y,
                ]
            })
            .collect();
        Ok(Config {
            fingerprint: self.device.id,
            sku: self.device.sku.into(),
            areas,
            brightness: 100,
        })
    }
    pub(crate) fn segments(self, cfg: Option<&Config>) -> Result<usize, String> {
        if self.layout == ZoneMap::Auto {
            return self.device.segments(cfg);
        }
        let n = self.count()?;
        if !cfg.is_some_and(|c| {
            c.sku == self.device.sku && c.fingerprint == self.device.id && c.areas.len() == n
        }) {
            return Err("Découpage Govee absent.".into());
        }
        Ok(if matches!(self.layout, ZoneMap::Blend(_)) {
            0
        } else {
            n
        })
    }
}

impl Light {
    pub(super) fn supports_zones(&self) -> bool {
        match self.layout {
            ZoneMap::Auto => accepts(self.device.sku, self.segments),
            ZoneMap::Mask(n) => self.device.masks() == Some(n) && usize::from(n) == self.segments,
            ZoneMap::Raw(200) => self.device.sku == "H70C4" && self.segments == 200,
            _ => false,
        }
    }

    pub(super) fn separate_masks(&self) -> bool {
        matches!(self.device.sku, "H70C4" | "H6076")
    }

    // Un paquet par cycle, au plus douze masques. Le cache ne compte que
    // les segments déjà envoyés et le prochain cycle reprend à cet indice.
    pub(super) fn masked_frame(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let start = self
            .last_frame
            .as_ref()
            .map_or(0, |(v, _)| v.len() % colors.len());
        let end = colors
            .len()
            .min(start + if self.separate_masks() { 1 } else { 12 });
        let mut frames = Vec::with_capacity(end - start);
        for (i, color) in colors.iter().enumerate().take(end).skip(start) {
            let mut raw = [0u8; 20];
            raw[..4].copy_from_slice(&[0x33, 5, 0x15, 1]);
            raw[4..7].copy_from_slice(color);
            raw[12 + i / 8] = 1 << (i % 8);
            raw[19] = raw[..19].iter().fold(0, |a, b| a ^ b);
            frames.push(STANDARD.encode(raw));
        }
        self.send("ptReal", json!({"command":frames}))?;
        let (sent, time) = self
            .last_frame
            .get_or_insert_with(|| (Vec::with_capacity(colors.len()), Instant::now()));
        sent.truncate(start);
        sent.extend_from_slice(&colors[start..end]);
        *time = Instant::now();
        Ok(())
    }
}
