//! Lecture d’un écran : capture, reprise après une coupure et repli.
use super::*;

/// Sur les bureaux statiques, la duplication peut attendre le premier changement.
/// GDI amorce le moniteur choisi et vérifie sa progression si DXGI tarde à
/// répondre. La perte DXGI provoque une recréation après un court délai.
pub(super) struct Screen {
    pub(super) dx: Option<Capture>,
    pub(super) index: u32,
    pub(super) next: Instant,
    pub(super) seeded: bool,
    pub(super) check: Instant,
    pub(super) previous: Vec<Color>,
    pub(super) pixels: Vec<Color>,
    pub(super) name: String,
    pub(super) dimensions: [u32; 2],
    pub(super) bounds: Option<[i32; 4]>,
    pub(super) quality: (bool, bool),
}

impl Screen {
    pub(super) fn new(index: u32) -> Self {
        Self {
            dx: None,
            index,
            next: Instant::now(),
            seeded: false,
            check: Instant::now(),
            previous: Vec::new(),
            pixels: vec![[0; 3]; PIXELS],
            name: String::new(),
            dimensions: [0; 2],
            bounds: None,
            quality: (false, false),
        }
    }

    pub(super) fn configure(&mut self, fine: bool, hdr: bool) {
        if self.quality != (fine, hdr) {
            *self = Self::new(self.index);
            self.quality = (fine, hdr);
            if fine {
                self.pixels.resize(crate::engine::FINE_PIXELS, [0; 3]);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn read(&mut self) -> Result<bool, String> {
        self.poll(10)
    }

    pub(super) fn using_fp16(&self) -> bool {
        self.dx.as_ref().is_some_and(Capture::hdr) && self.name.starts_with("DXGI")
    }

    pub(super) fn poll(&mut self, timeout: u32) -> Result<bool, String> {
        if self.dx.is_none() && Instant::now() >= self.next {
            self.next = Instant::now() + Duration::from_secs(5);
            self.bounds = None;
            if let Ok(c) = Capture::with_options(self.index, self.quality.0, self.quality.1) {
                self.dimensions = c.dimensions();
                self.bounds = Some(c.bounds());
                self.dx = Some(c);
                self.seeded = false;
            } else if self.index != 0 {
                self.bounds = crate::capture::display_bounds()?
                    .get(self.index as usize)
                    .copied();
            }
        }
        if let Some(dx) = &mut self.dx {
            match dx.read(&mut self.pixels, timeout) {
                Ok(true) => {
                    self.name = if dx.hdr() { "DXGI · HDR" } else { "DXGI" }.into();
                    self.seeded = true;
                    return Ok(true);
                }
                Ok(false)
                    if self.seeded
                        && (self.name.starts_with("DXGI") || Instant::now() < self.check) =>
                {
                    return Ok(false);
                }
                Ok(false) => {}
                Err(_) => {
                    self.dx = None;
                    self.next = Instant::now() + Duration::from_secs(2);
                    self.bounds = None;
                    self.seeded = false;
                }
            }
        }
        if self.index != 0 && self.bounds.is_none() {
            return Err("En attente du moniteur sélectionné".into());
        }
        if self.seeded {
            self.previous.clone_from(&self.pixels);
        }
        self.dimensions = if self.index == 0 && !self.quality.0 {
            desktop::primary(&mut self.pixels)?
        } else {
            desktop::region(&mut self.pixels, self.bounds)?
        };
        let changed = !self.seeded || self.previous != self.pixels;
        self.check =
            Instant::now() + Duration::from_millis(if self.seeded && changed { 0 } else { 400 });
        self.seeded = true;
        self.name = if self.dx.is_some() {
            "GDI + DXGI en attente"
        } else {
            "GDI"
        }
        .into();
        Ok(changed)
    }
}
