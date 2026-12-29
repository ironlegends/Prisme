//! Accès PawnIO limité aux modes et consignes des sorties retenues. Température Intel en lecture seule.
use super::HEADERS;
use std::{
    ffi::{CStr, c_char},
    ptr,
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0},
        System::{LibraryLoader::*, Threading::*},
    },
    core::w,
};
type Result<T> = std::result::Result<T, &'static str>;
pub(super) type WriteResult = std::result::Result<(), WriteError>;

#[derive(Clone, Copy)]
pub(super) enum WriteError {
    Refused(&'static str),
    Unconfirmed(&'static str),
}
impl WriteError {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::Refused(e) | Self::Unconfirmed(e) => e,
        }
    }
}

type Open = unsafe extern "system" fn(*mut HANDLE) -> i32;
type Load = unsafe extern "system" fn(HANDLE, *const u8, usize) -> i32;
type Execute = unsafe extern "system" fn(
    HANDLE,
    *const c_char,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> i32;
type Close = unsafe extern "system" fn(HANDLE) -> i32;

struct Module(HANDLE);
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::FreeLibrary(self.0);
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Monitor {
    Nct6796dr,
    #[cfg(prisme_live)]
    Nct6798d,
}
impl Monitor {
    fn ports(self) -> (u64, u64) {
        match self {
            Self::Nct6796dr => (0xd42a, 0x2a0),
            #[cfg(prisme_live)]
            Self::Nct6798d => (0xd42b, 0x290),
        }
    }
}
struct Device {
    handle: HANDLE,
    run: Execute,
    close: Close,
    monitor: Monitor,
}
impl Device {
    fn open(api: &Module, bytes: &[u8]) -> Result<Self> {
        // SAFETY: the .dll is resolved by absolute path and outlives both
        // handles. The signatures are from the installed PawnIOLib.h.
        unsafe {
            macro_rules! import {
                ($name:literal,$ty:ty) => {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(
                        GetProcAddress(api.0, $name.as_ptr().cast()).ok_or("PawnIO export")?,
                    )
                };
            }
            let open = import!(c"pawnio_open", Open);
            let load = import!(c"pawnio_load", Load);
            let run = import!(c"pawnio_execute", Execute);
            let close = import!(c"pawnio_close", Close);
            let mut handle = ptr::null_mut();
            if open(&mut handle) != 0 || handle.is_null() {
                return Err("PawnIO access");
            }
            let dev = Self {
                handle,
                run,
                close,
                monitor: Monitor::Nct6796dr,
            };
            if load(handle, bytes.as_ptr(), bytes.len()) != 0 {
                return Err("PawnIO module");
            }
            Ok(dev)
        }
    }
    fn exec(&self, name: &CStr, values: &[u64], count: usize) -> Result<u64> {
        let (mut value, mut n) = (0, 0);
        // SAFETY: only fixed input arrays and zero or one output cell.
        if count > 1
            || unsafe {
                (self.run)(
                    self.handle,
                    name.as_ptr(),
                    values.as_ptr(),
                    values.len(),
                    &mut value,
                    count,
                    &mut n,
                )
            } != 0
            || n != count
        {
            return Err("PawnIO transfer");
        }
        Ok(value)
    }
    fn out(&self, name: &CStr, values: &[u64]) -> Result<()> {
        self.exec(name, values, 0).map(drop)
    }
    fn read(&self, name: &CStr, index: u64) -> Result<u8> {
        u8::try_from(self.exec(name, &[index], 1)?).map_err(|_| "Invalid byte")
    }
    fn select(&self, ldn: u8) -> Result<()> {
        self.out(c"ioctl_superio_outb", &[7, ldn.into()])?;
        check(self.read(c"ioctl_superio_inb", 7)? == ldn, "Logical device")
    }
    fn identify(&self) -> Result<()> {
        let (id, base) = self.monitor.ports();
        self.out(c"ioctl_select_slot", &[0])?;
        let config = || {
            for _ in 0..2 {
                self.out(c"ioctl_pio_outb", &[0x2e, 0x87])?;
            }
            check(
                self.exec(c"ioctl_superio_inw", &[0x20], 1)? == id,
                "Unexpected Super I/O",
            )?;
            let saved = self.read(c"ioctl_superio_inb", 7)?;
            let inspect = || {
                self.select(11)?;
                check(
                    self.read(c"ioctl_superio_inb", 0x30)? & 1 != 0
                        && self.read(c"ioctl_superio_inb", 0x28)? & 16 == 0,
                    "Monitor locked",
                )?;
                check(
                    self.exec(c"ioctl_superio_inw", &[0x60], 1)? == base,
                    "Monitor base",
                )?;
                self.out(c"ioctl_find_bars", &[])?;
                self.select(11)?;
                check(
                    self.exec(c"ioctl_superio_inw", &[0x60], 1)? == base,
                    "Monitor changed",
                )
            };
            inspect().and(self.select(saved))
        };
        config().and(self.out(c"ioctl_pio_outb", &[0x2e, 0xaa]))
    }
    fn reg(&self, n: u8) -> Result<u8> {
        let base = self.monitor.ports().1;
        self.out(c"ioctl_pio_outb", &[base + 5, n.into()])?;
        self.read(c"ioctl_pio_inb", base + 6)
    }
    fn bank(&self, b: u8) -> Result<()> {
        let base = self.monitor.ports().1;
        self.out(c"ioctl_pio_outb", &[base + 5, 0x4e])?;
        self.out(c"ioctl_pio_outb", &[base + 6, b.into()])?;
        check(self.reg(0x4e)? == b, "Monitor bank")
    }
    fn vendor(&self) -> Result<()> {
        self.bank(0x80)?;
        check(self.reg(0x4f)? == 0x5c, "Vendor high")?;
        self.bank(0)?;
        check(self.reg(0x4f)? == 0xa3, "Vendor low")
    }
    fn rpm(&self, index: usize) -> Result<u16> {
        let addr = 0xb0 + 2 * index as u8;
        let count = (u32::from(self.reg(addr)?) << 5) | u32::from(self.reg(addr + 1)? & 31);
        match count {
            8191 => Ok(0),
            90..8191 => Ok(((1_350_000 + count / 2) / count) as u16),
            _ => Err("Tachometer"),
        }
    }
    fn sample(&self) -> Result<[Reading; 4]> {
        let mut data = [Reading::default(); 4];
        self.vendor()?;
        for (r, index) in data.iter_mut().zip(HEADERS) {
            r.duty = self.reg([1, 3, 0x11, 0x13][index])?;
        }
        self.bank(4)?;
        for (r, index) in data.iter_mut().zip(HEADERS) {
            r.rpm = self.rpm(index)?;
        }
        for (r, bank) in data.iter_mut().zip(BANKS) {
            self.bank(bank)?;
            r.mode = self.reg(2)? & 0x70;
            r.command = self.reg(9)?;
        }
        Ok(data)
    }
    fn write(&self, bank: u8, address: u8, value: u8, attempted: &mut bool) -> Result<()> {
        check(self.reg(0x4e)? == bank, "Control bank")?;
        let base = self.monitor.ports().1;
        self.out(c"ioctl_pio_outb", &[base + 5, address.into()])?;
        // Seul le transfert de la valeur peut modifier la consigne ou le mode.
        *attempted = true;
        self.out(c"ioctl_pio_outb", &[base + 6, value.into()])?;
        check(self.reg(address)? == value, "Control readback")
    }
    fn set(
        &self,
        i: usize,
        expected: Reading,
        next: u8,
        probing: bool,
        attempted: &mut bool,
    ) -> Result<()> {
        let &bank = BANKS.get(i).ok_or("Unknown header")?;
        // Only the independently stoppable group can be probed below its normal floor.
        check(
            allowed(i, next) || (cfg!(prisme_live) && probing && i == 1),
            "Unsafe duty",
        )?;
        self.bank(bank)?;
        set_pwm(
            expected,
            next,
            |reg| self.reg(reg),
            |reg, v| self.write(bank, reg, v, attempted),
        )
    }
    #[cfg(not(prisme_cooling_trial))]
    fn release(&self, i: usize, previous: (u8, u8), pct: u8) -> Result<()> {
        let bank = BANKS[i];
        self.bank(bank)?;
        restore(
            previous,
            pct,
            |reg| self.reg(reg),
            |reg, value| self.write(bank, reg, value, &mut false),
        )
    }
}
pub(super) fn set_pwm(
    expected: Reading,
    next: u8,
    read: impl Fn(u8) -> Result<u8>,
    mut write: impl FnMut(u8, u8) -> Result<()>,
) -> Result<()> {
    let mode = read(2)?;
    check(
        mode & 0x70 == expected.mode && read(9)? == expected.command,
        "Control changed",
    )?;
    check(valid_mode(expected.mode), "Unknown fan mode")?;
    // Only volatile hardware monitor registers. Preload a safe output before
    // engaging manual mode, keeping the unrelated bits of the mode byte.
    if next != expected.command {
        write(9, next)?;
    }
    if expected.mode != 0 {
        write(2, mode & !0x70)?;
    }
    check(read(2)? & 0x70 == 0 && read(9)? == next, "Duty readback")
}
#[cfg(prisme_live)]
pub(super) fn restore(
    previous: (u8, u8),
    pct: u8,
    read: impl Fn(u8) -> Result<u8>,
    write: impl Fn(u8, u8) -> Result<()>,
) -> Result<()> {
    let mode = read(2)?;
    let command = read(9)?;
    if (mode & 0x70, command) == previous {
        return Ok(());
    }
    check(
        mode & 0x70 == 0 && command == raw_duty(pct),
        "Unconfirmed board hand-back",
    )?;
    if previous.0 != 0 {
        write(2, mode | previous.0)?;
    }
    if command != previous.1 {
        write(9, previous.1)?;
    }
    check(
        (read(2)? & 0x70, read(9)?) == previous,
        "Board restore readback",
    )
}
pub(super) fn raw_duty(percent: u8) -> u8 {
    (u16::from(percent) * 255 / 100) as u8
}
fn valid_mode(mode: u8) -> bool {
    mode == 0 || (!cfg!(prisme_cooling_trial) && matches!(mode, 0x10 | 0x20 | 0x30 | 0x40))
}
impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.handle);
        }
    }
}
fn check(ok: bool, msg: &'static str) -> Result<()> {
    ok.then_some(()).ok_or(msg)
}
const BANKS: [u8; 4] = [1, 8, 2, 3];
fn allowed(i: usize, n: u8) -> bool {
    match i {
        0 => n >= 89,
        1 => n == 0 || n >= 91,
        2 | 3 => n >= 76,
        _ => false,
    }
}
#[derive(Default, Clone, Copy, serde::Serialize)]
pub(crate) struct Reading {
    pub mode: u8,
    pub duty: u8,
    pub command: u8,
    pub rpm: u16,
}

#[cfg(prisme_live)]
impl Reading {
    pub(super) fn restorable(self, i: usize) -> bool {
        valid_mode(self.mode) && (self.mode != 0 || allowed(i, self.command))
    }
}
pub(super) const ABANDONED: &str = "Abandoned mutex";
pub(crate) struct Lock(HANDLE);
impl Lock {
    pub fn create(name: *const u16) -> Result<Self> {
        let m = unsafe { CreateMutexW(ptr::null(), 0, name) };
        if m.is_null() {
            return Err("Controller mutex");
        }
        Ok(Self(m))
    }
    pub fn with<T>(&self, ms: u32, run: impl FnOnce() -> Result<T>) -> Result<T> {
        // The ISA mutex is held only over the selected bank operations.
        match unsafe { WaitForSingleObject(self.0, ms) } {
            WAIT_OBJECT_0 => {
                let result = run();
                check(unsafe { ReleaseMutex(self.0) } != 0, "Mutex release")?;
                result
            }
            WAIT_ABANDONED => {
                unsafe {
                    ReleaseMutex(self.0);
                };
                Err(ABANDONED)
            }
            _ => Err("Controller busy"),
        }
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub(crate) struct Board {
    lpc: Device,
    cpu: Device,
    isa: Lock,
    tj: u8,
    _api: Module,
}
impl Board {
    pub fn open() -> Result<Self> {
        Self::open_bound(None)
    }
    pub(super) fn open_bound(binding: Option<(&str, &str, Monitor)>) -> Result<Self> {
        use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
        let h = RegKey::predef(HKEY_LOCAL_MACHINE);
        let bios = h
            .open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")
            .map_err(|_| "Motherboard")?;
        let eq = |k: &str, v: &str| bios.get_value::<String, _>(k).ok().as_deref() == Some(v);
        let expected = match binding {
            #[cfg(prisme_live)]
            Some((model, version, _)) => {
                crate::cooling::compatibility::board_identity().as_deref() == Some(model)
                    && eq("BIOSVersion", version)
            }
            #[cfg(not(prisme_live))]
            Some(_) => false,
            None => {
                eq("BaseBoardManufacturer", "ASRock")
                    && eq("BaseBoardProduct", "Z690-C/ac")
                    && eq("BIOSVersion", "19.01")
            }
        };
        check(expected, "Unexpected motherboard")?;
        let cpu = h
            .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
            .map_err(|_| "CPU")?;
        check(
            cpu.get_value::<String, _>("ProcessorNameString")
                .is_ok_and(|s| s.trim() == "Intel(R) Core(TM) i5-14600K"),
            "Unexpected CPU",
        )?;
        let module = unsafe {
            LoadLibraryExW(
                w!("C:\\Program Files\\PawnIO\\PawnIOLib.dll"),
                ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        check(!module.is_null(), "PawnIO missing")?;
        let api = Module(module);
        let cpu = Device::open(
            &api,
            include_bytes!(concat!(env!("PRISME_COOLING_DIR"), "/IntelMSR.bin")),
        )?;
        let tj = (cpu.exec(c"ioctl_read_msr", &[0x1a2], 1)? >> 16) as u8;
        check((90..=115).contains(&tj), "CPU target")?;
        let mut lpc = Device::open(
            &api,
            include_bytes!(concat!(env!("PRISME_COOLING_DIR"), "/LpcIO.bin")),
        )?;
        if let Some((_, _, monitor)) = binding {
            lpc.monitor = monitor;
        }
        let isa = Lock::create(w!("Global\\Access_ISABUS.HTP.Method"))?;
        isa.with(250, || lpc.identify())?;
        Ok(Self {
            lpc,
            cpu,
            isa,
            tj,
            _api: api,
        })
    }
    pub fn temperature(&self) -> Result<u8> {
        let x = self.cpu.exec(c"ioctl_read_msr", &[0x1b1], 1)?;
        check(x & (1 << 31) != 0, "Invalid package sensor")?;
        self.tj
            .checked_sub(((x >> 16) & 127) as u8)
            .filter(|t| *t >= 5)
            .ok_or("CPU reading")
    }
    fn access<T>(&self, f: impl FnOnce(&Device) -> Result<T>) -> Result<T> {
        self.isa.with(150, || {
            let bank = self.lpc.reg(0x4e)?;
            let r = f(&self.lpc);
            self.lpc.bank(bank)?;
            r
        })
    }
    #[cfg(not(prisme_cooling_trial))]
    pub fn release(
        &self,
        initial: &[Option<(u8, u8)>; 6],
        held: &mut [Option<u8>; 6],
    ) -> Result<()> {
        self.access(|dev| {
            let mut success = Ok(());
            for (i, r) in initial[..4].iter().enumerate() {
                if let Some(pct) = held[i] {
                    match r
                        .ok_or("Missing starting mode")
                        .and_then(|before| dev.release(i, before, pct))
                    {
                        Ok(()) => held[i] = None,
                        Err(e) => success = Err(e),
                    }
                }
            }
            success
        })
    }
    #[cfg(prisme_live)]
    pub fn feedback(&self, i: usize) -> Result<(u8, u16)> {
        let t = self.temperature()?;
        self.access(|dev| {
            dev.vendor()?;
            dev.bank(4)?;
            Ok((t, dev.rpm(HEADERS[i])?))
        })
    }
    #[cfg(prisme_live)]
    pub fn command(&self, i: usize) -> Result<(u8, u8)> {
        self.access(|dev| {
            dev.bank(BANKS[i])?;
            Ok((dev.reg(2)? & 0x70, dev.reg(9)?))
        })
    }
    #[cfg(prisme_live)]
    pub(super) fn recheck(&self) -> Result<()> {
        self.isa.with(250, || self.lpc.identify())
    }
    #[cfg(prisme_live)]
    pub(super) fn restore_one(&self, i: usize, original: (u8, u8), held: u8) -> Result<()> {
        self.access(|dev| dev.release(i, original, held))
    }
    pub fn read(&self) -> Result<[Reading; 4]> {
        self.access(Device::sample)
    }
    pub fn set(&self, i: usize, expected: Reading, next: u8, probing: bool) -> WriteResult {
        let mut attempted = false;
        self.access(|dev| dev.set(i, expected, next, probing, &mut attempted))
            .map_err(|e| {
                if attempted {
                    WriteError::Unconfirmed(e)
                } else {
                    WriteError::Refused(e)
                }
            })
    }
}

#[cfg(all(test, prisme_live))]
#[test]
fn nct6798d_loss_after_each_transfer_preserves_automatic_control_or_restores() {
    use std::cell::Cell;
    assert_eq!(Monitor::Nct6798d.ports(), (0xd42b, 0x290));
    assert_eq!(Monitor::Nct6796dr.ports(), (0xd42a, 0x2a0));
    for (i, base) in [(0, 0x100), (1, 0x800)] {
        assert_eq!(HEADERS[i], if i == 0 { 0 } else { 3 });
        let bank = usize::from(BANKS[i]) << 8;
        for (mode, fail) in [(0x40, 9), (0x40, 2), (0, 9)] {
            let regs = [const { Cell::new(0u8) }; 0x810];
            regs[base + 2].set(0x83 | mode);
            regs[base + 9].set(153);
            let read = |r: u8| Ok(regs[bank + usize::from(r)].get());
            let write = |r: u8, v| {
                regs[bank + usize::from(r)].set(v);
                Ok(())
            };
            let initial = Reading {
                mode,
                command: 153,
                ..Default::default()
            };
            let err = set_pwm(initial, raw_duty(81), read, |r, v| {
                write(r, v)?;
                if r == fail { Err("Lost reply") } else { Ok(()) }
            });
            assert_eq!(err, Err("Lost reply"));
            if mode != 0 && fail == 9 {
                // Préchargement seul. Le mode BIOS est intact, la consigne partielle reste non attribuée.
                assert_eq!(read(2), Ok(0xc3));
                assert!(restore((mode, 153), 81, read, write).is_err());
            } else {
                restore((mode, 153), 81, read, write).unwrap();
                assert_eq!((read(2), read(9)), (Ok(0x83 | mode), Ok(153)));
            }
        }
    }
}

#[cfg(all(test, prisme_live))]
#[test]
fn board_handback_preserves_raw_duty_and_rechecks_both_registers() {
    use std::cell::Cell;
    let regs = [const { Cell::new(0u8) }; 10];
    let read = |n: u8| Ok(regs[n as usize].get());
    let write = |n: u8, v| {
        regs[n as usize].set(v);
        Ok(())
    };
    for before in [(0, 133), (0x40, 25)] {
        regs[2].set(0x83);
        regs[9].set(raw_duty(64));
        assert!(restore(before, 64, read, |_, _| Ok(())).is_err());
        restore(before, 64, read, write).unwrap();
        assert_eq!(
            (read(2).unwrap(), read(9).unwrap()),
            (0x83 | before.0, before.1)
        );
        restore(before, 64, read, |_, _| unreachable!()).unwrap();
        regs[9].set(129);
        assert!(restore(before, 64, read, |_, _| unreachable!()).is_err());
    }
}
