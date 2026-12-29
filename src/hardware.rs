//! Accès USB : inventaire, ouverture et envoi des rapports, détection des autres logiciels.
//! Pas d'identifiant personnel dans le diagnostic. Une seule collection exacte par rapport.
use crate::usb::{self, Device, Report};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde::Serialize;
use std::{collections::BTreeMap, ptr, thread, time::Duration};
use windows_sys::Win32::{
    Devices::HumanInterfaceDevice::*,
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    Storage::FileSystem::*,
};

pub const MODELS: [(Device, &str); 5] = [
    (Device::Keyboard, "BlackWidow V4 X"),
    (Device::Pad, "Goliathus Extended"),
    (Device::Base, "Base Station Chroma"),
    (Device::Argb, "Chroma ARGB"),
    (Device::Board, "ASRock Z690-C/ac"),
];

pub fn identify(vid: u16, pid: u16) -> Option<Device> {
    Some(match (vid, pid) {
        (0x1532, 0x0293) => Device::Keyboard,
        (0x1532, 0x0c02) => Device::Pad,
        (0x1532, 0x0f08) => Device::Base,
        (0x1532, 0x0f1f) => Device::Argb,
        (0x26ce, 0x01a2) => Device::Board,
        _ => return None,
    })
}

pub fn keys(device: Device) -> &'static [&'static str] {
    match device {
        Device::Keyboard => &["keyboard"],
        Device::Pad => &["pad"],
        Device::Base => &["base"],
        Device::Argb => &["argb1", "argb2", "argb3", "argb4", "argb5", "argb6"],
        Device::Board => &["board1", "board2", "board3", "board12v"],
    }
}

#[derive(Serialize, Debug, Clone)]
pub struct Endpoint {
    pub model: String,
    pub interface: i32,
    pub page: u16,
    pub usage: u16,
    pub feature: u16,
    pub output: u16,
}

fn caps(info: &DeviceInfo) -> Option<Endpoint> {
    let path: Vec<u16> = info
        .path()
        .to_str()
        .ok()?
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: ouverture de métadonnées seulement, tampons locaux et handles libérés ici.
    unsafe {
        let h = CreateFileW(
            path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut raw = 0;
        let ok = HidD_GetPreparsedData(h, &mut raw);
        CloseHandle(h);
        if !ok {
            return None;
        }
        let mut c = HIDP_CAPS::default();
        let status = HidP_GetCaps(raw, &mut c);
        HidD_FreePreparsedData(raw);
        if status != HIDP_STATUS_SUCCESS {
            return None;
        }
        Some(Endpoint {
            model: format!("{:04x}:{:04x}", info.vendor_id(), info.product_id()),
            interface: info.interface_number(),
            page: c.UsagePage,
            usage: c.Usage,
            feature: c.FeatureReportByteLength,
            output: c.OutputReportByteLength,
        })
    }
}

pub fn inventory() -> Result<Vec<Endpoint>, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    Ok(api
        .device_list()
        .filter(|d| identify(d.vendor_id(), d.product_id()).is_some())
        .filter_map(caps)
        .collect())
}

/// Présence d'un contrôleur concurrent. Ne lit ni les titres ni les lignes de commande.
pub fn owners() -> Result<Vec<String>, String> {
    matching(rival)
}

pub(crate) fn rival(name: &str) -> bool {
    synapse(name)
        || matches!(
            name,
            "signalrgb.exe"
                | "signalrgbservice.exe"
                | "goveedesktop.exe"
                | "govee.exe"
                | "openrgb.exe"
                | "icue.exe"
                | "asrpolychromergb.exe"
                | "asrpolychromergb64.exe"
                | "precisionx_x64.exe"
        )
}

pub(crate) fn synapse(name: &str) -> bool {
    matches!(
        name,
        "razerappengine.exe" | "razer synapse 3.exe" | "rzsynapse.exe"
    )
}

pub(crate) fn matching(filter: impl Fn(&str) -> bool) -> Result<Vec<String>, String> {
    let mut found = vec![];
    crate::processes::visit(|entry| {
        let n = entry
            .szExeFile
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(entry.szExeFile.len());
        let value = String::from_utf16_lossy(&entry.szExeFile[..n]).to_ascii_lowercase();
        if filter(&value) {
            found.push(value);
        }
        Some(())
    })?;
    found.sort();
    // Chaque instance OpenRGB compte pour détecter un second propriétaire du bus.
    found.dedup_by(|a, b| a == b && a != "openrgb.exe");
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_unknown_hid() {
        assert_eq!(identify(0x1532, 0x0293), Some(Device::Keyboard));
        assert_eq!(identify(0x1532, 0x052c), None);
        assert_eq!(identify(0x1532, 0x00c5), None);
        assert_eq!(identify(0xbeef, 0x0293), None);
    }
}

fn match_port(device: Device, port: &Endpoint) -> bool {
    let tuple = (
        port.interface,
        port.page,
        port.usage,
        port.feature,
        port.output,
    );
    match device {
        Device::Keyboard => tuple == (2, 1, 2, 91, 0),
        Device::Pad | Device::Base => tuple == (0, 1, 2, 91, 0),
        Device::Argb => matches!(tuple, (0, 12, 1, 91, 0) | (1, 12, 1, 321, 0)),
        Device::Board => tuple == (0, 1, 0, 0, 65),
    }
}

fn model(ep: &Endpoint) -> Option<Device> {
    let (a, b) = ep.model.split_once(':')?;
    identify(
        u16::from_str_radix(a, 16).ok()?,
        u16::from_str_radix(b, 16).ok()?,
    )
}

pub fn eligible(endpoints: &[Endpoint], device: Device) -> bool {
    let exact = |interface| {
        endpoints
            .iter()
            .filter(|ep| {
                model(ep) == Some(device) && match_port(device, ep) && ep.interface == interface
            })
            .count()
            == 1
    };
    match device {
        Device::Keyboard => exact(2),
        Device::Argb => exact(0) && exact(1),
        _ => exact(0),
    }
}

pub struct Output {
    device: Device,
    name: &'static str,
    ports: BTreeMap<i32, HidDevice>,
    previous: Vec<Vec<[u8; 3]>>,
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
    ))]
    connection: std::sync::Arc<()>,
    #[cfg(all(test, feature = "mobile-studio-remote"))]
    capture: Option<CapturedReports>,
}

#[cfg(all(test, feature = "mobile-studio-remote"))]
type CapturedReports = std::sync::Arc<std::sync::Mutex<Vec<Report>>>;

#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
))]
pub(crate) enum ScopedRgbError {
    Refused,
    Driver(String),
}

impl Output {
    #[cfg(all(test, feature = "mobile-studio-remote"))]
    pub(crate) fn capture_initialized(
        device: Device,
        colors: &crate::engine::Frame,
    ) -> (Self, CapturedReports) {
        let capture = CapturedReports::default();
        let output = Self {
            device,
            name: MODELS.iter().find(|(model, _)| *model == device).unwrap().1,
            ports: BTreeMap::new(),
            previous: keys(device)
                .iter()
                .map(|key| colors[*key].clone())
                .collect(),
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(feature = "mobile-trust-router", feature = "mobile-trust-lab")
            ))]
            connection: Default::default(),
            capture: Some(capture.clone()),
        };
        (output, capture)
    }

    pub fn open(
        endpoints: &[Endpoint],
        known: &crate::profile::Profile,
        selected: u8,
    ) -> Result<(Vec<Self>, Vec<String>), String> {
        let api = HidApi::new().map_err(|_| "HID indisponible")?;
        let mut outputs = vec![];
        let mut skipped = vec![];
        for (i, (device, name)) in MODELS.into_iter().enumerate() {
            if selected & (1 << i) == 0 {
                continue;
            }
            if !eligible(endpoints, device)
                || !keys(device)
                    .iter()
                    .all(|k| known.zones.get(*k).is_some_and(|z| z.enabled))
            {
                skipped.push(name.to_string());
                continue;
            }
            if device == Device::Board {
                let board = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
                    .open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")
                    .ok()
                    .and_then(|k| k.get_value::<String, _>("BaseBoardProduct").ok());
                if board.as_deref() != Some("Z690-C/ac") {
                    skipped.push(name.into());
                    continue;
                }
            }
            let mut ports = BTreeMap::new();
            let mut error = false;
            for d in api
                .device_list()
                .filter(|i| identify(i.vendor_id(), i.product_id()) == Some(device))
            {
                if let Some(ep) = caps(d).filter(|ep| match_port(device, ep)) {
                    match d.open_device(&api) {
                        Ok(h) => {
                            if ports.insert(ep.interface, h).is_some() {
                                error = true;
                            }
                        }
                        Err(_) => error = true,
                    }
                }
            }
            if error || ports.len() != if device == Device::Argb { 2 } else { 1 } {
                skipped.push(name.into());
                continue;
            }
            outputs.push(Self {
                device,
                name,
                ports,
                previous: vec![],
                #[cfg(any(
                    feature = "mobile-trust-rgb-owner",
                    all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
                ))]
                connection: Default::default(),
                #[cfg(all(test, feature = "mobile-studio-remote"))]
                capture: None,
            });
        }
        Ok((outputs, skipped))
    }

    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
    ))]
    pub(crate) fn single_report_target(&self, zone: &str) -> Option<&std::sync::Arc<()>> {
        // Only these exact geometries have one logical zone and one update report.
        let ready = self.ports.len() == 1 && self.ports.contains_key(&0);
        #[cfg(test)]
        let ready = ready || self.capture.is_some();
        (matches!(self.device, Device::Pad | Device::Base)
            && keys(self.device) == [zone]
            && !self.previous.is_empty()
            && ready)
            .then_some(&self.connection)
    }

    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
    ))]
    pub(crate) fn targeted_handoff(
        &mut self,
        zone: &str,
        connection: &std::sync::Arc<()>,
        frame: &crate::engine::Frame,
        allowed: impl Fn() -> bool,
    ) -> Result<bool, ScopedRgbError> {
        use std::{cell::Cell, sync::Arc};
        if !self
            .single_report_target(zone)
            .is_some_and(|current| Arc::ptr_eq(current, connection))
        {
            return Err(ScopedRgbError::Refused);
        }
        let refused = Cell::new(false);
        self.dispatch(frame, false, || {
            if allowed() {
                Ok(())
            } else {
                refused.set(true);
                Err("Autorisation RGB terminée".into())
            }
        })
        .map_err(|error| {
            if refused.get() {
                ScopedRgbError::Refused
            } else {
                ScopedRgbError::Driver(error)
            }
        })
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    fn send(ports: &BTreeMap<i32, HidDevice>, name: &str, report: Report) -> Result<(), String> {
        let port = ports
            .get(&report.interface)
            .ok_or("Interface HID absente")?;
        if report.feature {
            port.send_feature_report(&report.data)
                .map_err(|_| format!("Écriture USB impossible ({name}, HID)."))?;
        } else {
            let n = port
                .write(&report.data)
                .map_err(|_| format!("Écriture USB impossible ({name})."))?;
            // Le backend Windows natif renvoie zéro pour un WriteFile synchrone réussi.
            if n != 0 && n != report.data.len() {
                return Err(format!("Écriture USB impossible ({name}, {n} B)."));
            }
        }
        if report.pause_ms > 0 {
            thread::sleep(Duration::from_millis(report.pause_ms));
        }
        Ok(())
    }
    #[cfg(not(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
    )))]
    pub fn update(&mut self, colors: &crate::engine::Frame) -> Result<bool, String> {
        self.dispatch(colors, true, || Ok(()))
    }

    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-router", feature = "mobile-trust-lab")
    ))]
    pub(crate) fn update_guarded(
        &mut self,
        colors: &crate::engine::Frame,
        check: impl Fn() -> Result<(), String>,
    ) -> Result<bool, String> {
        self.dispatch(colors, true, check)
    }

    fn dispatch(
        &mut self,
        colors: &crate::engine::Frame,
        initialize: bool,
        check: impl Fn() -> Result<(), String>,
    ) -> Result<bool, String> {
        #[cfg(all(test, feature = "mobile-studio-remote"))]
        if let Some(capture) = &self.capture {
            return write_frame(self.device, &mut self.previous, colors, false, |report| {
                let mut sink = capture.lock().map_err(|_| "Collecteur indisponible")?;
                check()?;
                sink.push(report);
                Ok(())
            });
        }
        write_frame(
            self.device,
            &mut self.previous,
            colors,
            initialize,
            |report| {
                check()?;
                Self::send(&self.ports, self.name, report)
            },
        )
    }
}

fn write_frame(
    device: Device,
    previous: &mut Vec<Vec<[u8; 3]>>,
    colors: &crate::engine::Frame,
    may_initialize: bool,
    mut send: impl FnMut(Report) -> Result<(), String>,
) -> Result<bool, String> {
    let first = previous.is_empty();
    if first && !may_initialize {
        return Err("Écriture USB impossible (not ready).".into());
    }
    let frame = keys(device)
        .iter()
        .map(|k| {
            colors
                .get(*k)
                .cloned()
                .ok_or_else(|| format!("Écriture USB impossible ({k})."))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if frame == *previous {
        return Ok(false);
    }
    let reports = usb::frame(device, &frame)?;
    if first {
        for report in usb::init(device) {
            send(report)?;
        }
    }
    for report in reports {
        send(report)?;
    }
    *previous = frame;
    Ok(true)
}

#[test]
fn usb_handoff_updates_one_initialized_output_without_reinitializing() {
    let mut previous = vec![];
    let mut frame = crate::engine::Frame::from([
        ("base".into(), vec![[1, 2, 3]; 15]),
        ("pad".into(), vec![[90, 91, 92]]),
    ]);
    let reports = std::cell::RefCell::new(vec![]);
    let record = |report: Report| {
        reports.borrow_mut().push(report);
        Ok(())
    };
    assert!(write_frame(Device::Base, &mut previous, &frame, false, record).is_err());
    assert!(previous.is_empty() && reports.borrow().is_empty());

    assert!(write_frame(Device::Base, &mut previous, &frame, true, record).unwrap());
    assert_eq!(reports.borrow().len(), 2); // Local startup uses init + the first frame.
    reports.borrow_mut().clear();
    frame.get_mut("base").unwrap().fill([21, 22, 23]);
    assert!(
        write_frame(Device::Base, &mut previous, &frame, false, |_| Err(
            "io".into()
        ))
        .is_err()
    );
    assert_eq!(previous, vec![vec![[1, 2, 3]; 15]]);
    assert!(write_frame(Device::Base, &mut previous, &frame, false, record).unwrap());
    assert!(!write_frame(Device::Base, &mut previous, &frame, false, record).unwrap());
    let reports = reports.into_inner();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].data.windows(3).any(|rgb| rgb == [21, 22, 23]));
    assert!(!reports[0].data.windows(3).any(|rgb| rgb == [90, 91, 92]));
}

#[test]
fn refuses_wrong_collection_or_multiple_boards() {
    let mut list = vec![Endpoint {
        model: "26ce:01a2".into(),
        interface: 0,
        page: 1,
        usage: 0,
        feature: 0,
        output: 65,
    }];
    assert!(eligible(&list, Device::Board));
    list.push(list[0].clone());
    assert!(!eligible(&list, Device::Board));
    list.pop();
    list[0].output = 64;
    assert!(!eligible(&list, Device::Board));
}
