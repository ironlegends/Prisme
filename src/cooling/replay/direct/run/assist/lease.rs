//! Restitution d’une seule sortie après la perte du contrôleur.
pub type Result<T> = std::result::Result<T, &'static str>;
pub type Setting = [u8; 3];
pub trait Device<const N: usize = 3> {
    fn read(&self) -> Result<[u8; N]>;
    fn recheck(&self) -> Result<()> {
        Ok(())
    }
    fn write(&self, expected: [u8; N], target: [u8; N], attempted: &mut bool) -> Result<()>;
    fn manual(&self, pct: u8) -> [u8; N];
}
const COMMIT: u8 = 1;
const CANCEL: u8 = 2;

pub struct Lease<'a, D, const N: usize = 3> {
    device: &'a D,
    pub original: [u8; N],
    held: [u8; N],
    pending: Option<[u8; N]>,
}
impl<'a, D: Device<N>, const N: usize> Lease<'a, D, N> {
    pub fn new(device: &'a D) -> Result<Self> {
        let original = device.read()?;
        Ok(Self {
            device,
            original,
            held: original,
            pending: None,
        })
    }
    // Le secours mémorise les deux issues possibles AVANT le transfert.
    pub fn receive(&mut self, msg: u8) -> Result<()> {
        match msg {
            CANCEL if self.pending.is_some() => self.pending = None,
            COMMIT => self.held = self.pending.take().ok_or("Unexpected commit")?,
            50..=100 if self.pending.is_none() => self.pending = Some(self.device.manual(msg)),
            _ => return Err("Invalid transition"),
        }
        Ok(())
    }
    pub fn set(&mut self, pct: u8, mut sync: impl FnMut(u8) -> Result<()>) -> Result<()> {
        if !(50..=100).contains(&pct) || self.pending.is_some() || self.device.read()? != self.held
        {
            return Err("Control changed");
        }
        if self.device.manual(pct) == self.held {
            return Ok(());
        }
        sync(pct)?;
        self.receive(pct)?;
        let target = self.device.manual(pct);
        let mut attempted = false;
        if let Err(e) = self.device.write(self.held, target, &mut attempted) {
            if !attempted {
                self.receive(CANCEL)?;
                sync(CANCEL)?;
            }
            return Err(e);
        }
        if self.device.read()? != target {
            return Err("Unconfirmed command");
        }
        self.receive(COMMIT)?;
        sync(COMMIT)
    }
    pub fn recheck(&self) -> Result<()> {
        self.device.recheck()
    }
    pub fn device_restored(&self) -> Result<bool> {
        Ok(self.device.read()? == self.original)
    }
    pub fn restore(&self) -> Result<()> {
        let now = self.device.read()?;
        if now == self.original {
            return Ok(());
        }
        if now != self.held && Some(now) != self.pending {
            return Err("External control");
        }
        self.device.write(now, self.original, &mut false)?;
        if !self.device_restored()? {
            return Err("Unconfirmed recovery");
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "lease/tests.rs"]
mod tests;
