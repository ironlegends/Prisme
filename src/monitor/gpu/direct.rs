//! The GPU stays in its factory policy when the user's curve requests fan stop.
//! The selected RTX 3080 reports a minimum manual setting of 30 percent.
use super::*;

pub(crate) struct Card(Gpu);
#[derive(serde::Serialize, Clone, Copy)]
pub(crate) struct Fans {
    pub temp: u8,
    pub policy: [u8; 2],
    pub target: [u8; 2],
    pub duty: [u8; 2],
    pub rpm: [u16; 2],
}
impl Card {
    pub fn open() -> Option<Self> {
        Self::checked(Gpu::open()?)
    }
    #[cfg(prisme_live)]
    pub fn bound(model: &str, uuid: &str) -> Option<Self> {
        let g = Gpu::open_model(model)?;
        let mut id = [0u8; 96];
        // Sécurité : la taille de sortie est celle du tampon et le handle reste lié à NVML.
        unsafe {
            let get = g.api.symbol::<ReadName>(c"nvmlDeviceGetUUID")?;
            if get(g.device, id.as_mut_ptr().cast(), id.len() as u32) != 0
                || std::ffi::CStr::from_bytes_until_nul(&id).ok()?.to_bytes() != uuid.as_bytes()
            {
                return None;
            }
        }
        Self::checked(g)
    }
    fn checked(g: Gpu) -> Option<Self> {
        let mut lo = 0;
        let mut hi = 0;
        // SAFETY: all signatures match the named NVML functions. The loaded
        // module and the single checked device outlive these calls.
        unsafe {
            let range = g.api.symbol::<Range>(c"nvmlDeviceGetMinMaxFanSpeed")?;
            if range(g.device, &mut lo, &mut hi) != 0 || lo != 30 || hi != 100 {
                return None;
            }
            g.api.symbol::<Set>(c"nvmlDeviceSetFanSpeed_v2")?;
            g.api
                .symbol::<DefaultFan>(c"nvmlDeviceSetDefaultFanSpeed_v2")?;
        }
        Some(Self(g))
    }
    #[cfg(prisme_live)]
    pub fn feedback(&self, index: usize) -> Option<(u8, u16)> {
        let temp = self
            .0
            .sample()
            .temperature_c
            .filter(|t| (5..=125).contains(t))?;
        let rpm = self.0.api.pair_rpm(self.0.device, 2)?;
        Some((temp as u8, rpm[index] as u16))
    }
    pub fn sample(&self) -> Option<Fans> {
        let r = self.0.sample();
        let checked = |x: Option<u32>| x.filter(|v| *v <= 100).map(|v| v as u8);
        let pair = |v: [Option<u32>; 2]| Some([checked(v[0])?, checked(v[1])?]);
        let [a, b] = self.0.api.rtx_rpm(self.0.device, 2)?;
        Some(Fans {
            temp: r.temperature_c.filter(|x| (5..=125).contains(x))? as u8,
            policy: pair(r.policy)?,
            target: pair(r.target_pct)?,
            duty: pair(r.indicated_pct)?,
            rpm: [u16::try_from(a).ok()?, u16::try_from(b).ok()?],
        })
    }
    #[cfg(prisme_live)]
    pub fn channel_command(&self, index: usize) -> Option<u8> {
        channel_command(&self.0.sample(), index)
    }
    pub fn command(&self, index: usize) -> Option<u8> {
        let r = self.0.sample();
        fan_command(&r, index)
    }
    pub fn release(&self, index: usize, held: u8, previous: u8) -> Option<()> {
        restore(
            held,
            previous,
            || self.command(index),
            |pct| self.request(index, pct, true),
        )
    }
    // None avant l'appel, sinon le code de retour NVML, même en cas d'erreur.
    pub fn request(&self, index: usize, pct: u8, probing: bool) -> Option<i32> {
        if index >= 2 {
            return None;
        }
        let g = &self.0;
        // SAFETY: same validated device. Only the two known channel indexes.
        let result = unsafe {
            match pct {
                0 => g
                    .api
                    .symbol::<DefaultFan>(c"nvmlDeviceSetDefaultFanSpeed_v2")?(
                    g.device,
                    index as u32,
                ),
                30..=100 if pct >= 36 || (cfg!(prisme_live) && probing) => {
                    g.api.symbol::<Set>(c"nvmlDeviceSetFanSpeed_v2")?(
                        g.device,
                        index as u32,
                        pct.into(),
                    )
                }
                _ => return None,
            }
        };
        Some(result)
    }
}
type Set = unsafe extern "C" fn(Handle, u32, u32) -> i32;
type DefaultFan = unsafe extern "C" fn(Handle, u32) -> i32;

fn restore(
    held: u8,
    previous: u8,
    read: impl Fn() -> Option<u8>,
    write: impl FnOnce(u8) -> Option<i32>,
) -> Option<()> {
    let now = read()?;
    if now == previous {
        return Some(());
    }
    if now != held || write(previous)? != 0 {
        return None;
    }
    (read()? == previous).then_some(())
}

#[test]
fn gpu_handback_restores_manual_or_auto_only_after_readback() {
    use std::cell::Cell;
    for (held, before) in [(60, 0), (65, 31), (0, 51)] {
        let state = Cell::new(Some(held));
        let read = || state.get();
        assert!(restore(held, before, read, |_| Some(0)).is_none());
        restore(held, before, read, |v| {
            state.set(Some(v));
            Some(0)
        })
        .unwrap();
        assert_eq!(read(), Some(before));
        restore(held, before, read, |_| unreachable!()).unwrap();
        for drift in [Some(72), None] {
            state.set(drift);
            assert!(restore(held, before, read, |_| unreachable!()).is_none());
        }
    }
}

fn fan_command(r: &Reading, index: usize) -> Option<u8> {
    match r.policy[index]? {
        0 => Some(0),
        1 => u8::try_from(r.target_pct[index]?)
            .ok()
            .filter(|v| (30..=100).contains(v)),
        _ => None,
    }
}
#[cfg(prisme_live)]
fn channel_command(r: &Reading, index: usize) -> Option<u8> {
    // Sans cible lisible, même un départ en automatique ne garantit pas le retour.
    r.target_pct[index].filter(|v| *v <= 100)?;
    fan_command(r, index)
}
#[cfg(all(test, prisme_live))]
#[test]
fn automatic_requires_a_readable_target_before_the_first_transfer() {
    let mut r = Reading {
        policy: [Some(0), Some(1)],
        ..Default::default()
    };
    assert_eq!(fan_command(&r, 0), Some(0));
    assert_eq!(channel_command(&r, 0), None);
    r.target_pct = [Some(101), Some(65)];
    assert_eq!(channel_command(&r, 0), None);
    assert_eq!(channel_command(&r, 1), Some(65));
    r.target_pct[0] = Some(0);
    assert_eq!(channel_command(&r, 0), Some(0));
}
