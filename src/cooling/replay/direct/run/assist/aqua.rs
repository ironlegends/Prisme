//! Rapport de configuration OCTO et QUADRO, sans commande de sauvegarde en mémoire flash.
// Format public de liquidctl, docs/developer/protocol/aquacomputer.md (292dc561).
use super::lease::{Device, Result, Setting};
use hidapi::{HidApi, HidDevice};

pub struct Aqua {
    io: HidDevice,
    pid: u16,
    index: usize,
}

fn crc(bytes: &[u8]) -> [u8; 2] {
    let mut c = 0xffffu16;
    for &b in bytes {
        c ^= u16::from(b);
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 == 0 { 0 } else { 0xa001 };
        }
    }
    (!c).to_be_bytes()
}
fn fields(pid: u16, index: usize, data: &[u8]) -> Result<usize> {
    let (len, base) = match pid {
        0xf011 if index < 8 => (0x65f, 0x5a),
        0xf00d if index < 4 => (0x3c1, 0x36),
        _ => return Err("Unknown USB channel"),
    };
    let i = base + index * 0x55;
    if data.len() != len
        || data[0] != 3
        || data[len - 2..] != crc(&data[1..len - 2])
        || data[i] > 2
        || u16::from_be_bytes([data[i + 1], data[i + 2]]) > 10000
    {
        return Err("Invalid fan report");
    }
    Ok(i)
}
impl Aqua {
    pub fn open(pid: u16, unit: &str, index: usize) -> Option<Self> {
        let api = HidApi::new().ok()?;
        let mut devices = api.device_list().filter(|d| {
            d.vendor_id() == 0x0c70 && d.product_id() == pid && d.serial_number() == Some(unit)
        });
        let info = devices.next()?;
        if devices.next().is_some() {
            return None;
        }
        let io = info.open_device(&api).ok()?;
        let found = io.get_device_info().ok()?;
        if found.vendor_id() != 0x0c70
            || found.product_id() != pid
            || found.serial_number() != Some(unit)
        {
            return None;
        }
        Some(Self { io, pid, index })
    }
    fn report(&self, data: &mut [u8]) -> Result<usize> {
        data[0] = 3;
        let n = self
            .io
            .get_feature_report(data)
            .map_err(|_| "USB read failed")?;
        if n != data.len() {
            return Err("Short fan report");
        }
        fields(self.pid, self.index, data)
    }
    fn len(&self) -> usize {
        if self.pid == 0xf011 { 0x65f } else { 0x3c1 }
    }
    pub fn feedback(&self) -> Result<(u8, u16)> {
        let (len, temp, base) = if self.pid == 0xf011 {
            (0x147, 0x3d, 0x7d)
        } else {
            (0xdc, 0x34, 0x70)
        };
        let mut data = [0u8; 0x147];
        // Vider les anciens rapports avant d’attendre la prochaine mesure.
        for _ in 0..32 {
            match self.io.read_timeout(&mut data, 0) {
                Ok(0) => {
                    if self.io.read_timeout(&mut data, 1500).ok() != Some(len) || data[0] != 1 {
                        return Err("USB feedback missing");
                    }
                    let word = |i: usize| u16::from_be_bytes([data[i], data[i + 1]]);
                    let t = word(temp);
                    let rpm = word(base + 13 * self.index + 8);
                    if !(500..=12500).contains(&t) || rpm > 30000 {
                        return Err("Invalid USB feedback");
                    }
                    return Ok((t.div_ceil(100) as u8, rpm));
                }
                Ok(_) => (),
                Err(_) => return Err("USB read failed"),
            }
        }
        Err("Stale USB feedback")
    }
}
impl Device for Aqua {
    fn manual(&self, pct: u8) -> Setting {
        super::channel::Driver::Aqua(self.pid).manual(pct)
    }
    fn read(&self) -> Result<Setting> {
        let mut data = [0; 0x65f];
        let i = self.report(&mut data[..self.len()])?;
        Ok([data[i], data[i + 1], data[i + 2]])
    }
    fn write(&self, expected: Setting, target: Setting, attempted: &mut bool) -> Result<()> {
        let mut data = [0; 0x65f];
        let data = &mut data[..self.len()];
        prepare(
            data,
            expected,
            target,
            || {
                std::thread::sleep(std::time::Duration::from_millis(200));
                super::allowed()
            },
            |data| self.report(data),
        )?;
        *attempted = true;
        self.io
            .send_feature_report(data)
            .map_err(|_| "USB write failed")?;
        let mut after = [0; 0x65f];
        self.report(&mut after[..self.len()])?;
        if after[..self.len()] != *data {
            return Err("Unconfirmed USB write");
        }
        Ok(())
    }
}

fn prepare(
    data: &mut [u8],
    expected: Setting,
    target: Setting,
    wait: impl FnOnce() -> bool,
    read: impl FnOnce(&mut [u8]) -> Result<usize>,
) -> Result<()> {
    // Relire le rapport entier APRÈS la temporisation pour préserver les autres canaux.
    if !wait() {
        return Err("USB control unavailable");
    }
    let i = read(data)?;
    if data[i..i + 3] != expected {
        return Err("USB control changed");
    }
    data[i..i + 3].copy_from_slice(&target);
    let end = data.len() - 2;
    let sum = crc(&data[1..end]);
    data[end..].copy_from_slice(&sum);
    Ok(())
}
#[test]
fn check_frame_and_last_fan_of_each_controller() {
    assert_eq!(crc(b"123456789"), [0xb4, 0xc8]);
    for (pid, len, last, offset) in [(0xf011, 0x65f, 7, 0x2ad), (0xf00d, 0x3c1, 3, 0x135)] {
        let mut data = vec![0u8; len];
        data[0] = 3;
        data[offset..offset + 3].copy_from_slice(&[2, 0x16, 0x29]);
        let sum = crc(&data[1..len - 2]);
        data[len - 2..].copy_from_slice(&sum);
        assert_eq!(fields(pid, last, &data), Ok(offset));
        assert!(fields(pid, last + 1, &data).is_err());
        let before = data.clone();
        let changed = std::cell::Cell::new(false);
        let wait = || {
            changed.set(true);
            true
        };
        let read = |buf: &mut [u8]| {
            assert!(changed.get());
            buf[10] = 42;
            Ok(offset)
        };
        let manual = super::channel::Driver::Aqua(pid).manual(71);
        let prior = [2, 0x16, 0x29];
        assert!(prepare(&mut data, manual, prior, wait, read).is_err());
        prepare(&mut data, prior, manual, wait, read).unwrap();
        assert_eq!(&data[offset..offset + 3], &[0, 0x1b, 0xbc]);
        assert_eq!(fields(pid, last, &data), Ok(offset));
        prepare(&mut data, manual, prior, wait, read).unwrap();
        let mut expected = before;
        expected[10] = 42;
        let sum = crc(&expected[1..len - 2]);
        expected[len - 2..].copy_from_slice(&sum);
        assert_eq!(data, expected);
        assert!(prepare(&mut data, prior, manual, || false, |_| unreachable!()).is_err());
        data[offset] ^= 1;
        assert!(fields(pid, last, &data).is_err());
    }
}
