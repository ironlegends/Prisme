//! HWiNFO SM2. Aucun démarrage ou chargement de DLL.
use super::*;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::{
    Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0},
    System::{
        Memory::{FILE_MAP_READ, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile},
        Threading::{
            MUTEX_MODIFY_STATE, OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE,
            WaitForSingleObject,
        },
    },
};

const HEADER: usize = 44;
const MAX_BYTES: usize = 4 * 1024 * 1024;

fn word(buf: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        buf.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

struct Layout {
    utf8: bool,
    time: u64,
    sensors: usize,
    sensor_size: usize,
    sensor_count: usize,
    readings: usize,
    reading_size: usize,
    end: usize,
}

// Le préfixe SM2 est compact, sans alignement. La v2 ajoute les libellés UTF-8.
// Borner les sections AVANT de demander à Windows de mapper leur contenu.
fn layout(header: &[u8], now: u64) -> Option<Layout> {
    if header.get(..4)? != b"HWiS" {
        return None;
    }
    let version = word(header, 4)?;
    let (sensor_min, reading_min) = match version {
        1 => (264, 316),
        2 => (392, 460),
        _ => return None,
    };
    let time = u64::from_le_bytes(header.get(12..20)?.try_into().ok()?);
    let sensors = word(header, 20)? as usize;
    let sensor_size = word(header, 24)? as usize;
    let sensor_count = word(header, 28)? as usize;
    let readings = word(header, 32)? as usize;
    let reading_size = word(header, 36)? as usize;
    let count = word(header, 40)? as usize;
    if !fresh(time, now)
        || sensors < HEADER
        || sensor_size < sensor_min
        || reading_size < reading_min
        || !(1..=1024).contains(&sensor_count)
        || !(1..=8192).contains(&count)
        || sensors.checked_add(sensor_size.checked_mul(sensor_count)?)? > readings
    {
        return None;
    }
    let end = readings.checked_add(reading_size.checked_mul(count)?)?;
    (end <= MAX_BYTES).then_some(Layout {
        utf8: version == 2,
        time,
        sensors,
        sensor_size,
        sensor_count,
        readings,
        reading_size,
        end,
    })
}

fn string(raw: &[u8]) -> &[u8] {
    raw.split(|&b| b == 0).next().unwrap_or_default()
}
fn label(raw: &[u8]) -> String {
    crate::cooling::display_label(&String::from_utf8_lossy(string(raw)))
}
fn user_label(original: &str, user: &[u8], utf8: Option<&[u8]>) -> String {
    if let Some(name) = utf8.and_then(|v| std::str::from_utf8(string(v)).ok())
        && !name.trim().is_empty()
    {
        return crate::cooling::display_label(name);
    }
    let name = label(user);
    if name.trim().is_empty() {
        original.to_owned()
    } else {
        name
    }
}
fn role(name: &str) -> Option<Role> {
    let name = name.to_ascii_lowercase();
    let stripped = name
        .trim_end_matches(" fan")
        .trim_end_matches(|ch: char| ch.is_ascii_digit() || " #".contains(ch));
    match stripped {
        "cpu" | "cpu fan" => Some(Role::Cpu),
        "chassis" | "chassis fan" | "system" | "system fan" | "case" | "case fan" | "sys fan" => {
            Some(Role::Case)
        }
        "pump" | "aio pump" | "water pump" => Some(Role::Pump),
        _ => None,
    }
}

fn parse(buf: &[u8], now: u64) -> Option<Board> {
    let l = layout(buf, now)?;
    let mut board = Board {
        unix_s: l.time,
        cpu_temp_c: None,
        fans: vec![],
        source: "HWiNFO",
    };
    let mut temperatures = 0;
    let mut ids = BTreeSet::new();
    for entry in buf.get(l.readings..l.end)?.chunks_exact(l.reading_size) {
        let kind = word(entry, 0)?;
        if !matches!(kind, 1 | 3) {
            continue;
        }
        let index = word(entry, 4)? as usize;
        if index >= l.sensor_count {
            return None;
        }
        let offset = l.sensors + l.sensor_size * index;
        let sensor = &buf[offset..offset + l.sensor_size];
        let name = label(&entry[12..140]);
        let unit = string(&entry[268..284]);
        let value = f64::from_le_bytes(entry[284..292].try_into().ok()?);
        if kind == 1
            && matches!(name.as_str(), "CPU Package" | "CPU (Tctl/Tdie)")
            && matches!(unit, b"\xb0C" | b"\xc2\xb0C" | b"C")
            && (0.0..=f64::from(MAX_TEMP)).contains(&value)
        {
            temperatures += 1;
            board.cpu_temp_c = (temperatures == 1).then_some(value.round() as u32);
        }
        if kind != 3
            || !unit.eq_ignore_ascii_case(b"RPM")
            || !(0.0..=f64::from(MAX_RPM)).contains(&value)
        {
            continue;
        }
        let id = [word(sensor, 0)?, word(sensor, 4)?, word(entry, 8)?];
        if !ids.insert(id) || ids.len() > MAX_FANS {
            return None;
        }
        let group = user_label(
            &label(&sensor[8..136]),
            &sensor[136..264],
            l.utf8.then(|| &sensor[264..392]),
        );
        let shown = user_label(&name, &entry[140..268], l.utf8.then(|| &entry[316..444]));
        board.fans.push(Fan {
            id: Some(id),
            label: format!("{shown} · {group}"),
            rpm: value.round() as u32,
            role: role(&name),
        });
    }
    (board.cpu_temp_c.is_some() || !board.fans.is_empty()).then_some(board)
}

// Pas de référence Rust vers une page partagée. Garder seulement une copie bornée.
fn copy_view(mapping: &OwnedHandle, size: usize) -> Option<Vec<u8>> {
    if !(HEADER..=MAX_BYTES).contains(&size) {
        return None;
    }
    let mut bytes = vec![0; size];
    // SAFETY: Windows refuse une vue excédant la section. La destination est
    // un Vec distinct de taille exacte, le mappage est libéré dès la copie.
    unsafe {
        let view = MapViewOfFile(mapping.as_raw_handle(), FILE_MAP_READ, 0, 0, size);
        if view.Value.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(view.Value.cast::<u8>(), bytes.as_mut_ptr(), size);
        UnmapViewOfFile(view);
    }
    Some(bytes)
}

pub(super) fn sample(now: u64) -> Option<Board> {
    read_named(now, r"Global\HWiNFO_SENS_SM2", r"Global\HWiNFO_SM2_MUTEX")
}

fn read_named(now: u64, name: &str, mutex_name: &str) -> Option<Board> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    // SAFETY: noms terminés par NUL. Les deux objets doivent déjà
    // exister. Les handles non nuls deviennent immédiatement des OwnedHandle.
    let (mapping, mutex) = unsafe {
        let handle = OpenFileMappingW(FILE_MAP_READ, 0, wide(name).as_ptr());
        if handle.is_null() {
            return None;
        }
        let mapping = OwnedHandle::from_raw_handle(handle);
        let lock = OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE,
            0,
            wide(mutex_name).as_ptr(),
        );
        if lock.is_null() {
            return None;
        }
        (mapping, OwnedHandle::from_raw_handle(lock))
    };
    // Un mutex occupé ou abandonné ne produit pas d’échantillon. Il n’y a
    // aucune attente et la lecture des valeurs se fait hors verrou.
    let lock = mutex.as_raw_handle();
    let status = unsafe { WaitForSingleObject(lock, 0) };
    if !matches!(status, WAIT_OBJECT_0 | WAIT_ABANDONED) {
        return None;
    }
    let snapshot = (|| {
        if status != WAIT_OBJECT_0 {
            return None;
        }
        let header = copy_view(&mapping, HEADER)?;
        let size = layout(&header, now)?.end;
        let bytes = copy_view(&mapping, size)?;
        (bytes[..HEADER] == header).then_some(bytes)
    })();
    // SAFETY: le thread possède ce mutex pour les deux statuts acceptés.
    unsafe { ReleaseMutex(lock) };
    parse(&snapshot?, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_private_windows_mapping_without_pinning_its_lifetime() {
        use windows_sys::Win32::{
            Foundation::INVALID_HANDLE_VALUE,
            System::{
                Memory::{CreateFileMappingW, FILE_MAP_WRITE, PAGE_READWRITE},
                Threading::CreateMutexW,
            },
        };
        let suffix = format!(
            "{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let name = format!(r"Local\PrismeTestSM2-{suffix}");
        let lock = format!(r"Local\PrismeTestMutex-{suffix}");
        let bytes = sample_buffer(2);
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        assert!(read_named(99, &name, &lock).is_none());
        // SAFETY: objets temporaires réservés au test. Aucune publication dans le
        // nom global de HWiNFO. Les deux handles appartiennent au seul test.
        let (_mutex, mapping) = unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, wide(&lock).as_ptr());
            assert!(!handle.is_null());
            let mutex = OwnedHandle::from_raw_handle(handle);
            let h = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                bytes.len() as u32,
                wide(&name).as_ptr(),
            );
            assert!(!h.is_null());
            let mapping = OwnedHandle::from_raw_handle(h);
            let view = MapViewOfFile(h, FILE_MAP_WRITE, 0, 0, bytes.len());
            assert!(!view.Value.is_null());
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), view.Value.cast(), bytes.len());
            assert_ne!(UnmapViewOfFile(view), 0);
            (mutex, mapping)
        };
        assert_eq!(
            read_named(99, &name, &lock).unwrap().rpm(Role::Pump),
            Some(1443)
        );
        assert!(read_named(103, &name, &lock).is_none());
        drop(mapping);
        assert!(read_named(100, &name, &lock).is_none());
    }

    #[test]
    #[ignore = "count existing HWiNFO readings without launching the app"]
    fn available_host_readings() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let board = sample(now);
        eprintln!(
            "HWiNFO SM2, valid data {}, tachometers {}, CPU temperature {}.",
            board.is_some(),
            board.as_ref().map_or(0, |b| b.fans.len()),
            board.and_then(|b| b.cpu_temp_c).is_some()
        );
    }

    fn sample_buffer(version: u32) -> Vec<u8> {
        let (sensor, reading) = if version == 1 { (264, 316) } else { (392, 460) };
        let base = 48 + sensor;
        let mut buf = vec![0; base + 3 * reading];
        buf[..4].copy_from_slice(b"HWiS");
        for (index, value) in [
            version,
            1,
            99,
            0,
            48,
            sensor as u32,
            1,
            base as u32,
            reading as u32,
            3,
        ]
        .into_iter()
        .enumerate()
        {
            buf[4 + 4 * index..8 + 4 * index].copy_from_slice(&value.to_le_bytes());
        }
        buf[56..61].copy_from_slice(b"Board");
        for (n, (name, unit, value)) in [
            ("CPU Fan", b"RPM".as_slice(), 0.0f64),
            ("AIO Pump", b"RPM", 1442.6),
            ("CPU Package", b"\xb0C", 47.4),
        ]
        .into_iter()
        .enumerate()
        {
            let start = base + n * reading;
            buf[start] = if n == 2 { 1 } else { 3 };
            buf[start + 8] = n as u8;
            buf[start + 12..start + 12 + name.len()].copy_from_slice(name.as_bytes());
            buf[start + 268..start + 268 + unit.len()].copy_from_slice(unit);
            buf[start + 284..start + 292].copy_from_slice(&value.to_le_bytes());
        }
        buf
    }
    #[test]
    fn parses_both_layouts_preserving_zero_and_original_labels() {
        for version in [1, 2] {
            let buf = sample_buffer(version);
            let board = parse(&buf, 100).unwrap();
            assert_eq!(board.rpm(Role::Cpu), Some(0));
            assert_eq!(board.rpm(Role::Pump), Some(1443));
            assert_eq!(board.rpm(Role::Case), None);
            assert_eq!(board.cpu_temp_c, Some(47));
            assert_eq!(board.fans[1].id, Some([0, 0, 1]));
            assert!(parse(&buf, 103).is_none());
            assert!(parse(&buf, 98).is_none());
            assert!(parse(&buf[..buf.len() - 1], 100).is_none());
        }
    }
    #[test]
    fn user_labels_are_preserved_without_changing_roles_or_matching_keys() {
        for (version, sensor_size) in [(1, 264), (2, 392)] {
            let mut buf = sample_buffer(version);
            let start = 48 + sensor_size;
            buf[start + 140..start + 144].copy_from_slice(b"Pump");
            let label = if version == 1 { "Pump" } else { "Entrée" };
            if version == 2 {
                buf[start + 316..start + 316 + label.len()].copy_from_slice(label.as_bytes());
            }
            let board = parse(&buf, 100).unwrap();
            assert_eq!(board.fans[0].label, format!("{label} · Board"));
            assert_eq!(board.fans[0].id, Some([0, 0, 0]));
            assert_eq!(
                board.rpm_summary(),
                serde_json::json!({"cpu_fan":0, "case_max":null, "pump":1443})
            );
        }
    }

    #[test]
    fn ignores_inactive_overlapping_oversized_or_inconsistent_tables() {
        let original = sample_buffer(1);
        for (offset, n) in [
            (0, 0),
            (4, 3),
            (20, 0),
            (24, 16),
            (28, u32::MAX),
            (32, 100),
            (36, 4),
            (40, u32::MAX),
            (48 + 264 + 4, 1),
            (48 + 264 + 316 + 8, 0),
        ] {
            let mut buf = original.clone();
            buf[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
            assert!(parse(&buf, 100).is_none(), "{offset}");
        }
        let mut buf = original;
        let rpm = 48 + 264 + 284;
        buf[rpm..rpm + 8].copy_from_slice(&f64::NAN.to_le_bytes());
        let board = parse(&buf, 100).unwrap();
        assert_eq!(board.rpm(Role::Cpu), None);
        assert_eq!(board.rpm(Role::Pump), Some(1443));
    }
}
