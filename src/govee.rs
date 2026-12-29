//! Éclairage Govee local. Seule la lampe associée peut recevoir des commandes.
mod pairing;
mod zones;
use crate::lan::route;
use pairing::Device;
pub use pairing::{Binding, discover};
pub use zones::ZoneMap;
const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const LOST: &str = "Identité Govee perdue. Vérifie l’état dans Govee Home.";
const CANCELLED: &str = "Recherche Govee annulée.";
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    path::PathBuf,
    time::{Duration, Instant},
};

const DISCOVER: &[u8] = br#"{"msg":{"cmd":"scan","data":{"account_topic":"reserve"}}}"#;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub enum LampMode {
    #[default]
    Off,
    Zones,
    Solid,
}

impl LampMode {
    pub fn next(self, mapped: bool) -> Self {
        match self {
            Self::Off if mapped => Self::Zones,
            Self::Off => Self::Solid,
            Self::Zones => Self::Solid,
            Self::Solid => Self::Off,
        }
    }
    pub fn enabled(self) -> bool {
        self != Self::Off
    }
}

// B0 code le nombre de segments sur un octet. Un seul datagramme suffit.
pub const MAX_SEGMENTS: usize = u8::MAX as usize;

fn accepts(sku: &str, count: usize) -> bool {
    // Bornes observées, jamais utilisées pour créer une géométrie.
    let max = match sku {
        "H61D3" => return count == 10,
        "H7057" => 4,
        "H6056" => 12,
        "H61F2" => 20,
        "H61A0" => 42,
        "H6022" => 132,
        _ => MAX_SEGMENTS,
    };
    (2..=max).contains(&count) && pairing::dreamview().any(|s| s == sku)
}

struct Original {
    color: [u8; 3],
    kelvin: u16,
}

impl Original {
    fn parse(d: &Value) -> Option<Self> {
        let channel = |k: &str| u8::try_from(d["color"][k].as_u64()?).ok();
        let color = [channel("r")?, channel("g")?, channel("b")?];
        let kelvin = u16::try_from(d["colorTemInKelvin"].as_u64()?).ok()?;
        (kelvin == 0 || (1000..=10000).contains(&kelvin)).then_some(Self { color, kelvin })
    }
    fn data(&self) -> Value {
        let [r, g, b] = self.color;
        json!({"color":{"r":r,"g":g,"b":b},"colorTemInKelvin":self.kelvin})
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Question {
    Identity,
    Status,
}

struct Probe {
    kind: Question,
    attempt: u8,
    deadline: Instant,
}

fn fingerprint(value: &str) -> Option<[u8; 32]> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    if value.is_empty() || value.len() > 256 {
        return None;
    }
    let normalized = value.to_ascii_uppercase();
    let mut hash = [0u8; 32];
    // SAFETY: Windows 11 dispose du pseudo-handle SHA-256. L'entrée UTF-8
    // et les 32 octets de sortie sont valides pendant l'appel synchrone.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            normalized.as_ptr(),
            normalized.len() as u32,
            hash.as_mut_ptr(),
            32,
        )
    };
    (status == 0).then_some(hash)
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    fingerprint: [u8; 32],
    #[serde(default = "legacy_sku")]
    sku: String,
    pub areas: Vec<[usize; 4]>,
    pub brightness: u8,
}

// Avant la sélection par appareil, seule la H61D3 pouvait être sauvegardée.
fn legacy_sku() -> String {
    "H61D3".into()
}

fn region(x: &Value) -> Option<[usize; 4]> {
    let n = |k: &str| x.get(k)?.as_u64().and_then(|v| usize::try_from(v).ok());
    let a = [
        n("startColIndex")?,
        n("startRowIndex")?,
        n("colSpanCount")?,
        n("rowSpanCount")?,
    ];
    crate::engine::fits_grid(a, [12, 9]).then_some(a)
}

impl Config {
    pub fn load() -> Result<Self, String> {
        Self::for_lamp(None)
    }
    pub fn for_lamp(binding: Option<Binding>) -> Result<Self, String> {
        if let Some(b) = binding
            && b.layout != ZoneMap::Auto
        {
            return b.local_config();
        }
        if binding.is_some_and(|b| !pairing::dreamview().any(|s| s == b.device.sku)) {
            return Err(crate::backup::MISSING.into());
        }
        let cfg = match Self::desktop_file()? {
            Some(data) => Self::optional(&data, binding.map(|b| b.device.id))?,
            None => crate::backup::Backup::read()?.govee,
        };
        cfg.filter(|c| binding.is_none_or(|b| b.device.mapped(c)))
            .ok_or_else(|| crate::backup::MISSING.into())
    }
    fn path() -> Result<PathBuf, String> {
        let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA absent")?)
            .join(r"GoveeDesktop\config\device_info.ini");
        Ok(path)
    }
    pub fn valid(&self) -> bool {
        self.fingerprint != [0; 32]
            && accepts(&self.sku, self.areas.len())
            && self.brightness <= 100
            && self
                .areas
                .iter()
                .all(|&area| crate::engine::fits_grid(area, [12, 9]))
    }
    fn desktop_file() -> Result<Option<String>, String> {
        let invalid = "Configuration Govee Desktop indisponible";
        crate::local_file::read_optional(&Self::path()?, ".ini", 4 * 1024 * 1024)
            .map_err(|_| invalid)?
            .map(String::from_utf8)
            .transpose()
            .map_err(|_| invalid.into())
    }
    pub fn optional_installed() -> Result<Option<Self>, String> {
        match Self::desktop_file()? {
            Some(data) => Self::optional(&data, None),
            None => Ok(None),
        }
    }
    fn optional(data: &str, selected: Option<[u8; 32]>) -> Result<Option<Self>, String> {
        let invalid = "Configuration Govee Desktop indisponible";
        let field = |k: &str| {
            let mut rows = data.lines().filter_map(|l| l.strip_prefix(k));
            let row = rows.next().ok_or(invalid)?;
            if rows.next().is_some() {
                return Err(invalid);
            }
            serde_json::from_str::<Vec<Value>>(row).map_err(|_| invalid)
        };
        let devices = field("Device=")?;
        let mut eligible = devices
            .iter()
            .filter(|d| {
                d["SkuId"]
                    .as_str()
                    .is_some_and(|sku| pairing::dreamview().any(|s| s == sku))
            })
            .peekable();
        if eligible.peek().is_none() {
            return Ok(None);
        }
        let mut matching = eligible.filter(|d| {
            d["IsSupportedLAN"] == true
                && d["IsLanOn"] == true
                && selected
                    .is_none_or(|id| d["DeviceId"].as_str().and_then(fingerprint) == Some(id))
        });
        let device = matching.next().ok_or(invalid)?;
        if matching.next().is_some() {
            return Err(invalid.into());
        }
        Self::layout(device, &field("DreamviewList=")?)
            .map(Some)
            .ok_or_else(|| invalid.into())
    }
    fn layout(device: &Value, groups: &[Value]) -> Option<Self> {
        let sku = device["SkuId"].as_str()?;
        let count = usize::try_from(device["SegmentNums"].as_u64()?).ok()?;
        if !accepts(sku, count) {
            return None;
        }
        let id = device["DeviceId"].as_str()?;
        let mut candidates = groups.iter().filter(|g| g["on"] == 1).flat_map(|g| {
            g["devices"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(move |v| v["device"] == id)
                .map(move |light| (g, light))
        });
        let (group, light) = candidates.next()?;
        if light["sku"] != sku || candidates.next().is_some() {
            return None;
        }
        let [template] = group["templates"].as_array()?.as_slice() else {
            return None;
        };
        let bounds = template["areaSettings"].as_array()?;
        let segments = light["segments"].as_array()?;
        if segments.len() != count {
            return None;
        }
        // Une zone valide a toujours une largeur non nulle. Chacun des N indices doit apparaître une fois.
        let mut areas = vec![[0; 4]; count];
        for segment in segments {
            let i = segment["segmentIndex"].as_u64()?.checked_sub(1)? as usize;
            if i >= count || areas[i][2] != 0 {
                return None;
            }
            let n = segment["areaIndex"].as_u64()?;
            let mut iter = bounds.iter().filter(|a| a["areaIndex"] == n);
            areas[i] = region(iter.next()?)?;
            if iter.next().is_some() {
                return None;
            }
        }
        let level = |v: &Value| v["brightness"].as_u64().unwrap_or(100).min(100);
        Some(Self {
            fingerprint: fingerprint(id)?,
            sku: sku.into(),
            areas,
            brightness: ((level(group) * level(light) + 50) / 100) as u8,
        })
    }
}

fn encode(sku: &str, colors: &[[u8; 3]]) -> String {
    // Les rubans à interpolation connue gardent leur dégradé. Sinon, zones distinctes.
    let gradient = matches!(
        sku,
        "H61D3"
            | "H6062"
            | "H6072"
            | "H619A"
            | "H619B"
            | "H619C"
            | "H619D"
            | "H619E"
            | "H619Z"
            | "H61A0"
            | "H61A1"
            | "H61A2"
            | "H61A3"
            | "H61A5"
            | "H61C2"
            | "H61C3"
            | "H61E0"
            | "H61E1"
    );
    let mut buf = [0; 7 + 3 * MAX_SEGMENTS];
    let rgb = colors.as_flattened();
    let [hi, lo] = ((rgb.len() + 2) as u16).to_be_bytes();
    buf[..6].copy_from_slice(&[0xbb, hi, lo, 0xb0, gradient as u8, colors.len() as u8]);
    let end = 6 + rgb.len();
    buf[6..end].copy_from_slice(rgb);
    buf[end] = buf[..end].iter().fold(0, |a, b| a ^ b);
    STANDARD.encode(&buf[..=end])
}

fn contradicts(msg: &Value, expected: Device) -> bool {
    let d = &msg["data"];
    msg["cmd"] == "scan"
        && (d["sku"] != expected.sku
            || d["device"].as_str().and_then(fingerprint) != Some(expected.id)
            || d["ip"].as_str().and_then(|s| s.parse::<Ipv4Addr>().ok()) != Some(expected.addr))
}

fn io(e: std::io::Error) -> String {
    format!("Govee LAN ({e})")
}

fn receive(
    socket: &UdpSocket,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
    mut accept: impl FnMut(&Value, Ipv4Addr) -> bool,
) -> Result<Option<(Value, Ipv4Addr)>, String> {
    let mut packet = [0; 4096];
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        if cancelled() {
            return Err("Recherche Govee annulée.".into());
        }
        socket
            .set_read_timeout(Some(
                left.clamp(Duration::from_millis(1), Duration::from_millis(200)),
            ))
            .map_err(io)?;
        match socket.recv_from(&mut packet) {
            Ok((n, SocketAddr::V4(src))) => {
                if let Ok(value) = serde_json::from_slice::<Value>(&packet[..n])
                    && accept(&value["msg"], *src.ip())
                {
                    return Ok(Some((value, *src.ip())));
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                continue;
            }
            Err(e) => return Err(io(e)),
            _ => {}
        }
    }
    Ok(None)
}

pub struct Light {
    layout: ZoneMap,
    initial_level: Option<u8>,
    socket: UdpSocket,
    pub recovering: bool,
    pub fault: Option<String>,
    pub on: bool,
    pub checks: u64,
    pub level: u8,
    activated: Option<Instant>,
    last_frame: Option<(Vec<[u8; 3]>, Instant)>,
    woke: bool,
    device: Device,
    link: Option<route::Link>,
    segments: usize,
    checked: Instant,
    pending: Option<Probe>,
    ports: [u16; 2],
    original: Option<Original>,
    mode: LampMode,
}

impl Light {
    /// Le scan public Govee reste sur le LAN. Les commandes vont à l'adresse
    /// source vérifiée, jamais à une adresse extraite d'un paquet arbitraire.
    pub fn find(
        binding: Binding,
        config: Option<&Config>,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, String> {
        let Binding { device, link, .. } = binding;
        let segments = binding.segments(config)?;
        if route::resolve(device.addr) != Some(link) {
            return Err(LOST.into());
        }
        let socket = pairing::socket(link.ip, link.index)?;
        scan(&socket, binding, cancelled)?;
        let mut light = Self {
            layout: binding.layout,
            initial_level: None,
            socket,
            recovering: false,
            fault: None,
            on: false,
            checks: 0,
            level: 0,
            activated: None,
            last_frame: None,
            woke: false,
            device,
            link: Some(link),
            segments,
            checked: Instant::now(),
            pending: None,
            ports: [4001, 4003],
            original: None,
            mode: LampMode::Off,
        };
        (light.on, light.level, light.original) = light.status_when(cancelled)?;
        Ok(light)
    }
    fn status(&mut self) -> Result<(bool, u8, Option<Original>), String> {
        self.status_when(&|| false)
    }
    /// La lampe peut encore annoncer l’état précédent pendant la transition.
    /// Seules les lectures sont répétées. Une identité contradictoire interrompt
    /// la séquence, y compris lors du retour à l'état initial.
    fn confirm_power(
        &mut self,
        expected: bool,
        mut check: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        let mut last = None;
        for delay in [300, 330, 500, 700] {
            std::thread::sleep(Duration::from_millis(delay));
            check()?;
            self.verify_pending()?;
            match self.status() {
                Ok((on, level, _)) => {
                    self.on = on;
                    self.level = level;
                    if on == expected {
                        return Ok(());
                    }
                    last = Some(on);
                }
                Err(e) if self.fault.is_some() || last.is_none() => return Err(e),
                Err(_) => break,
            }
        }
        Err(if expected {
            "Allumage Govee non confirmé"
        } else {
            "Govee encore allumée, vérifier dans Govee Home"
        }
        .into())
    }
    fn status_when(
        &mut self,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(bool, u8, Option<Original>), String> {
        for delay in [450, 850] {
            if cancelled() {
                return Err("Recherche Govee annulée.".into());
            }
            self.send("devStatus", json!({}))?;
            if let Some((reply, _)) = receive(
                &self.socket,
                Instant::now() + Duration::from_millis(delay),
                cancelled,
                |msg, ip| {
                    ip == self.device.addr
                        && (msg["cmd"] == "devStatus" || contradicts(msg, self.device))
                },
            )? {
                if reply["msg"]["cmd"] == "scan" {
                    return Err(self.abandon());
                }
                return Self::decode_status(&reply);
            }
        }
        Err("Govee sans réponse à la lecture de l’état".into())
    }
    fn decode_status(reply: &Value) -> Result<(bool, u8, Option<Original>), String> {
        let d = &reply["msg"]["data"];
        let on = match d["onOff"].as_u64() {
            Some(0) => false,
            Some(1) => true,
            _ => return Err("État Govee illisible".into()),
        };
        let level = d["brightness"]
            .as_u64()
            .filter(|v| *v <= 100)
            .ok_or("Luminosité Govee inconnue")?;
        Ok((on, level as u8, Original::parse(d)))
    }
    // Une extinction manuelle prime sur la restauration d’un effet. Certains
    // micrologiciels omettent la luminosité de la lampe lorsqu’elle est éteinte.
    fn manual_off(&mut self, msg: &Value) -> bool {
        if self.activated.is_none()
            || msg["cmd"] != "devStatus"
            || msg["data"]["onOff"].as_u64() != Some(0)
        {
            return false;
        }
        self.on = false;
        self.woke = false;
        self.activated = None;
        self.mode = LampMode::Off;
        self.pending = None;
        self.recovering = false;
        self.checks += 1;
        true
    }
    fn abandon(&mut self) -> String {
        self.activated = None;
        self.woke = false;
        let e = LOST.to_string();
        self.fault = Some(e.clone());
        e
    }
    // Chaque datagramme compte, même s’il est ignoré. Seul WouldBlock confirme
    // que la file est vide avant de poursuivre avec cette identité.
    fn drain(&mut self, accept: fn(&mut Self, &Value) -> Result<(), String>) -> Result<(), String> {
        let mut buf = [0; 4096];
        for _ in 0..32 {
            let (n, source) = match self.socket.recv_from(&mut buf) {
                Ok(packet) => packet,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
                Err(e) => return Err(io(e)),
            };
            if source.ip() == self.device.addr
                && let Ok(reply) = serde_json::from_slice::<Value>(&buf[..n])
            {
                if contradicts(&reply["msg"], self.device) {
                    return Err(self.abandon());
                }
                accept(self, &reply)?;
            }
        }
        Err(self.abandon())
    }
    /// Avant les changements d'état, tient compte d'une réponse contradictoire
    /// déjà en attente. Les trames ordinaires sont traitées dans poll().
    fn verify_pending(&mut self) -> Result<(), String> {
        self.socket.set_nonblocking(true).map_err(io)?;
        self.drain(|lamp, reply| {
            lamp.manual_off(&reply["msg"]);
            Ok(())
        })?;
        self.socket.set_nonblocking(false).map_err(io)
    }
    fn verify_route(&mut self) -> Result<(), String> {
        if self.link.is_some() && route::resolve(self.device.addr) != self.link {
            return Err(self.abandon());
        }
        Ok(())
    }
    fn send(&mut self, cmd: &str, data: Value) -> Result<(), String> {
        self.verify_route()?;
        let body = json!({"msg":{"cmd":cmd,"data":data}}).to_string();
        self.socket
            .send_to(body.as_bytes(), (self.device.addr, self.ports[1]))
            .map_err(io)?;
        Ok(())
    }
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(crate) fn manual_light(
        &mut self,
        on: bool,
        level: Option<u8>,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(), String> {
        if level.is_some_and(|n| !(1..=100).contains(&n)) {
            return Err("Luminosité Govee inconnue".into());
        }
        // Une commande explicite remplace DreamView, sans restaurer l’alimentation précédente.
        self.woke = false;
        self.stop()?;
        let check = || {
            if cancelled() {
                Err("Commande Govee annulée.".to_owned())
            } else {
                Ok(())
            }
        };
        self.verify_pending()?;
        check()?;
        self.send("turn", json!({"value": u8::from(on)}))?;
        self.confirm_power(on, check)?;
        if on && let Some(value) = level {
            self.verify_pending()?;
            check()?;
            self.send("brightness", json!({"value": value}))?;
            // La lampe annonce encore sa valeur précédente juste après la commande.
            for _ in 0..5 {
                std::thread::sleep(Duration::from_millis(200));
                (self.on, self.level, _) = self.status_when(cancelled)?;
                if !self.on {
                    return Err("Govee éteinte.".into());
                }
                if self.level == value {
                    return Ok(());
                }
            }
            return Err("Luminosité Govee inconnue".into());
        }
        Ok(())
    }

    pub fn start(
        &mut self,
        wake: bool,
        mode: LampMode,
        mut check: impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        if let Err(start_error) = self.start_checked(wake, mode, &mut check) {
            return match self.stop() {
                Ok(()) => Err(start_error),
                Err(e) => Err(format!(
                    "Restauration Govee à vérifier ({e} · {start_error})."
                )),
            };
        }
        Ok(())
    }
    fn start_checked(
        &mut self,
        wake: bool,
        mode: LampMode,
        check: &mut impl FnMut() -> Result<(), String>,
    ) -> Result<(), String> {
        if !mode.enabled() || (mode == LampMode::Zones && !self.supports_zones()) {
            return Err("Aucun mode Govee sélectionné".into());
        }
        let raw = mode == LampMode::Zones && !matches!(self.layout, ZoneMap::Mask(_));
        let initial_level = self.device.warm_white().then_some(self.level);
        if let Some(level) = initial_level {
            if !matches!(self.layout, ZoneMap::Blend(_)) || level == 0 {
                return Err("Luminosité Govee inconnue".into());
            }
        } else if !raw && self.original.is_none() {
            return Err("État Govee illisible".into());
        }
        if !self.on {
            if !wake {
                return Err("Govee éteinte. Autorise son allumage pour synchroniser.".into());
            }
            self.verify_pending()?;
            check()?;
            self.send("turn", json!({"value":1}))?;
            self.woke = true;
            self.confirm_power(true, &mut *check)?;
        }
        self.verify_pending()?;
        check()?;
        if raw {
            self.send("razer", json!({"pt":"uwABsQEK"}))?;
        }
        self.initial_level = initial_level;
        self.last_frame = None;
        self.mode = mode;
        self.activated = Some(Instant::now());
        if raw {
            std::thread::sleep(Duration::from_millis(80));
        }
        check()?;
        self.socket.set_nonblocking(true).map_err(io)?;
        Ok(())
    }
    fn ask(&mut self, kind: Question, attempt: u8) -> Result<(), String> {
        match kind {
            Question::Identity => {
                self.verify_route()?;
                // Un contrôle commence en direct, puis alterne comme la
                // découverte. Seul le message public scan est multidiffusé.
                let target = if attempt.is_multiple_of(2) && self.ports[0] == 4001 {
                    GROUP
                } else {
                    self.device.addr
                };
                self.socket
                    .send_to(DISCOVER, (target, self.ports[0]))
                    .map_err(io)?;
            }
            Question::Status => self.send("devStatus", json!({}))?,
        }
        self.pending = Some(Probe {
            kind,
            attempt,
            deadline: Instant::now() + Duration::from_millis(if attempt > 3 { 1600 } else { 650 }),
        });
        Ok(())
    }
    fn handle_reply(&mut self, reply: &Value) -> Result<(), String> {
        let msg = &reply["msg"];
        if self.manual_off(msg) {
            return Err("Govee éteinte. La lampe reste à l’arrêt.".into());
        }
        match self.pending.as_ref().map(|p| p.kind) {
            Some(Question::Identity) if msg["cmd"] == "scan" => {
                // En mode zones, la H6022 reste muette à devStatus.
                if self.device.sku != "H6022" || self.mode != LampMode::Zones {
                    return self.ask(Question::Status, 1);
                }
            }
            Some(Question::Status) if msg["cmd"] == "devStatus" => {
                (self.on, self.level, _) = Self::decode_status(reply)?;
            }
            _ => return Ok(()),
        }
        self.pending = None;
        self.recovering = false;
        self.checked = Instant::now();
        self.checks += 1;
        Ok(())
    }
    /// Une requête directe en arrière-plan évite de geler toutes les LED
    /// en attendant les réponses UDP. Aucun changement de cible en cours de flux.
    fn poll(&mut self) -> Result<(), String> {
        self.drain(Self::handle_reply)?;
        if self.pending.is_none() && self.checked.elapsed() >= Duration::from_secs(5) {
            self.ask(Question::Identity, 1)?;
        }
        if let Some(q) = &self.pending
            && Instant::now() >= q.deadline
        {
            // Ne pas interrompre immédiatement l'USB sur une perte de paquets.
            // Les nouvelles couleurs de la lampe attendent une réponse valide.
            if q.attempt >= 3 {
                self.recovering = true;
            }
            if q.attempt >= 9 {
                if q.kind == Question::Identity {
                    return Err(self.abandon());
                }
                return Err("Govee sans réponse. Vérifie son état dans Govee Home.".into());
            }
            self.ask(q.kind, q.attempt + 1)?;
        }
        Ok(())
    }
    pub fn frame(&mut self, colors: &[[u8; 3]]) -> Result<bool, String> {
        let since = self.activated.ok_or("Govee inactive")?;
        self.poll()?;
        if self.recovering {
            return Ok(false);
        }
        let solid = self.mode == LampMode::Solid;
        if colors.is_empty()
            || colors.len() > MAX_SEGMENTS
            || matches!(self.layout, ZoneMap::Blend(n) if n as usize != colors.len())
            || (!solid && colors.len() != self.segments)
        {
            return Err("Découpage Govee invalide".into());
        }
        let masked = !solid && matches!(self.layout, ZoneMap::Mask(_));
        let uniform;
        let colors = if solid {
            let rgb =
                crate::engine::average(colors.iter()).ok_or("Zones de la lampe manquantes")?;
            uniform = [if let Some(level) = self.initial_level {
                // Blanc chaud uniquement. Ne jamais dépasser le niveau initial.
                let [r, g, b] = rgb.map(u32::from);
                let intensity = (54 * r + 183 * g + 19 * b) * u32::from(level) / (256 * 255);
                [intensity.max(1) as u8; 3]
            } else {
                rgb
            }];
            &uniform[..]
        } else {
            if !masked && since.elapsed() >= Duration::from_secs(30) {
                self.send("razer", json!({"pt":"uwABsQEK"}))?;
                self.activated = Some(Instant::now());
            }
            colors
        };
        let interval = match (self.mode, self.device.sku, self.segments) {
            _ if self.initial_level.is_some() => 500,
            _ if masked && self.separate_masks() => 50,
            _ if masked || solid => 200,
            (_, "H70C4", _) => 50,
            // La H6022 perd des trames à pleine résolution au-delà de 3 Hz.
            (_, "H6022", 13..) => 334,
            (_, "H6022", _) => 40,
            _ => 0,
        };
        if let Some((prev, t)) = &self.last_frame
            && (t.elapsed() < Duration::from_millis(interval)
                || (prev == colors
                    && t.elapsed()
                        < Duration::from_millis(if solid || masked { 5000 } else { 900 })))
        {
            return Ok(false);
        }
        if masked {
            self.masked_frame(colors)?;
            return Ok(true);
        }
        if self.initial_level.is_some() {
            self.send("brightness", json!({"value":colors[0][0]}))?;
        } else if solid {
            self.send(
                "colorwc",
                Original {
                    color: colors[0],
                    kelvin: 0,
                }
                .data(),
            )?;
        } else {
            self.send("razer", json!({"pt":encode(self.device.sku, colors)}))?;
        }
        let (prev, time) = self
            .last_frame
            .get_or_insert_with(|| (Vec::new(), Instant::now()));
        prev.clear();
        prev.extend_from_slice(colors);
        *time = Instant::now();
        Ok(true)
    }
    pub fn stop(&mut self) -> Result<(), String> {
        if let Some(e) = &self.fault {
            return Err(e.clone());
        }
        let result = self.restore();
        if let Err(e) = &result {
            self.activated = None;
            self.woke = false;
            self.fault = Some(e.clone());
        }
        result
    }
    fn restore(&mut self) -> Result<(), String> {
        if self.activated.is_none() && !self.woke {
            return Ok(());
        }
        if self.recovering
            && self
                .pending
                .as_ref()
                .is_some_and(|q| q.kind == Question::Identity)
        {
            self.activated = None;
            self.woke = false;
            return Err(LOST.into());
        }
        self.verify_pending()?;
        self.pending = None;
        let mut result = Ok(());
        if self.activated.take().is_some() {
            result = match self.mode {
                LampMode::Zones if !matches!(self.layout, ZoneMap::Mask(_)) => {
                    self.send("razer", json!({"pt":"uwABsQAL"}))
                }
                LampMode::Solid | LampMode::Zones if self.last_frame.is_none() => Ok(()),
                LampMode::Solid if self.initial_level.is_some() => {
                    self.send("brightness", json!({"value":self.initial_level}))
                }
                LampMode::Solid | LampMode::Zones => self
                    .original
                    .take()
                    .map_or(Ok(()), |prev| self.send("colorwc", prev.data())),
                LampMode::Off => Ok(()),
            };
            self.mode = LampMode::Off;
        }
        if self.woke {
            // Laisser au micrologiciel le temps de quitter DreamView.
            let delay = if self.device.sku == "H6022" { 400 } else { 350 };
            std::thread::sleep(Duration::from_millis(delay));
            self.verify_pending()?;
            self.send("turn", json!({"value":0}))?;
            self.woke = false;
            self.confirm_power(false, || Ok(()))?;
        }
        result
    }
}

impl Drop for Light {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

// Confirmer l’identité à l’adresse choisie. Ne jamais suivre un changement d’adresse.
fn scan(s: &UdpSocket, binding: Binding, cancelled: &impl Fn() -> bool) -> Result<(), String> {
    let Binding { device, link, .. } = binding;
    for (i, ms) in [300, 450, 350, 500, 650, 800, 900, 1100, 1500, 1900]
        .into_iter()
        .enumerate()
    {
        if cancelled() {
            return Err(CANCELLED.into());
        }
        if route::resolve(device.addr) != Some(link) {
            return Err(LOST.into());
        }
        let direct = i % 2 == 1;
        let target = if direct { device.addr } else { GROUP };
        s.send_to(DISCOVER, (target, 4001)).map_err(io)?;
        if let Some((reply, _)) = receive(
            s,
            Instant::now() + Duration::from_millis(ms),
            cancelled,
            |msg, ip| ip == device.addr && msg["cmd"] == "scan",
        )? {
            if contradicts(&reply["msg"], device) {
                return Err(LOST.into());
            }
            return Ok(());
        }
    }
    Err("Govee introuvable sur le LAN".into())
}

/// Évite les interfaces virtuelles dépourvues de passerelle (WSL, Docker).
fn lan() -> Result<(Ipv4Addr, u32), String> {
    use windows::Win32::NetworkManagement::IpHelper::{GetAdaptersInfo, IP_ADAPTER_INFO};
    let mut bytes = 0;
    // SAFETY: GetAdaptersInfo renseigne la taille puis écrit dans le tampon aligné.
    // Tous les pointeurs de la liste appartiennent au tampon pendant ce parcours.
    unsafe {
        GetAdaptersInfo(None, &mut bytes);
        if bytes == 0 || bytes > 1_048_576 {
            return Err("Interfaces IPv4 indisponibles".into());
        }
        let mut buf = vec![0u64; (bytes as usize).div_ceil(8)];
        let mut p = buf.as_mut_ptr().cast::<IP_ADAPTER_INFO>();
        if GetAdaptersInfo(Some(p), &mut bytes) != 0 {
            return Err("Lecture des cartes réseau impossible".into());
        }
        let parse = |s: &[i8]| {
            std::str::from_utf8(
                &s.iter()
                    .take_while(|&&b| b != 0)
                    .map(|&b| b as u8)
                    .collect::<Vec<_>>(),
            )
            .ok()?
            .parse::<Ipv4Addr>()
            .ok()
        };
        while !p.is_null() {
            let a = &*p;
            if matches!(a.Type, 6 | 71)
                && let Some(ip) = parse(&a.IpAddressList.IpAddress.String)
                && ip.is_private()
                && parse(&a.GatewayList.IpAddress.String)
                    .and_then(route::resolve)
                    .is_some_and(|link| link.ip == ip && link.index == a.Index)
            {
                return Ok((ip, a.Index));
            }
            p = a.Next;
        }
    }
    Err("Aucun réseau local privé avec passerelle".into())
}

#[cfg(test)]
pub(crate) mod tests;
