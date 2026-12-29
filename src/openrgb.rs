//! Client local du SDK OpenRGB 6. Les identifiants stables et les accusés
//! de réception évitent de cibler un autre contrôleur après une déconnexion.
mod catalog;
mod descriptor;
use crate::openrgb_portable::Session;
use descriptor::{Capabilities, Descriptor};
pub mod direct;
mod layout;
pub(crate) mod stream;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CStr;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

const GPU: &str = "EVGA GeForce RTX 3080 FTW3 Ultra LHR";
const RAM: &str = "Corsair Vengeance RGB Pro DDR4";
const GPU_LEDS: [&str; 4] = [
    "Front Logo",
    "End plate Logo",
    "Back Logo",
    "Addressable Header",
];
const TIMEOUT: Duration = Duration::from_millis(750);
const INVALID: &str = "Échange OpenRGB interrompu (SDK 6 data).";
const CHANGED: &str =
    "L’inventaire OpenRGB a changé. Vérifie à nouveau les appareils avant la synchronisation.";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    pub(crate) session: Option<Session>,
    pub controllers: Vec<Capabilities>,
    pub targets: Vec<String>,
    pub direct: Vec<direct::Peer>,
    pub other_count: usize,
    pub points: usize,
    // Identité des zones EVGA indépendamment de leur ordre dans le SDK.
    pub gpu_mask: u8,
}

impl Inventory {
    pub fn matches_probe(&self, expected: Option<&Self>) -> Result<(), String> {
        if expected != Some(self) {
            return Err(CHANGED.into());
        }
        Ok(())
    }
    /// La sonde de l’interface et la connexion du moteur appliquent les mêmes exclusions.
    pub fn validate(&self, usb: u8, enabled: impl Fn(&str) -> bool) -> Result<(), String> {
        if self.direct_selected() > direct::LIMIT {
            return Err(INVALID.into());
        }
        if self.active_targets() == 0 {
            return Err(if self.direct.is_empty() {
                "Aucune cible compatible"
            } else {
                "Choisir un appareil"
            }
            .into());
        }
        if self.usb_conflict(usb) {
            return Err("Conflit USB".into());
        }
        if !self.targets.iter().all(|key| enabled(key))
            || self
                .direct
                .iter()
                .any(|p| p.mapping == Some(direct::Map::Studio) && !p.studio.is_some_and(&enabled))
        {
            return Err("Profil SignalRGB incomplet pour les zones OpenRGB.".into());
        }
        Ok(())
    }

    pub fn usb_conflict(&self, usb: u8) -> bool {
        usb != 0
            && match self.session {
                None => self.other_count != 0 || !self.direct.is_empty(),
                Some(child) => {
                    !child.allows_native(usb)
                        || !self.direct.is_empty() && usb & 0b111 != 0
                        || self.other_count != self.direct.len()
                        || self.direct.iter().any(|p| p.studio.is_none())
                }
            }
    }
}

/// Lit les capacités du serveur local et ferme la connexion sans changer les LED.
pub fn probe() -> Result<Inventory, String> {
    Server::connect().map(|server| server.inventory())
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, PartialEq)]
pub struct Stats {
    pub frames: [u64; 3],
    pub direct_frames: u64,
    pub changes: [u64; 3],
    pub replaced: u64,
}
pub struct Server {
    session: Option<Session>,
    controllers: Vec<Capabilities>,
    other_count: usize,
    socket: TcpStream,
    pub stats: Stats,
    targets: BTreeMap<&'static str, Target>,
    direct: Vec<direct::Peer>,
}
struct Target {
    id: u32,
    order: Vec<usize>,
    started: bool,
    previous: Option<[u8; 46]>,
}

impl Server {
    pub fn inventory(&self) -> Inventory {
        Inventory {
            session: self.session,
            controllers: self.controllers.clone(),
            targets: self.targets.keys().map(|s| s.to_string()).collect(),
            direct: self.direct.clone(),
            gpu_mask: self.targets.get("gpu").map_or(0, |gpu| {
                gpu.order.iter().fold(0u8, |mask, i| mask | (1 << i))
            }),
            other_count: self.other_count,
            points: self.targets.values().map(|target| target.order.len()).sum(),
        }
    }
    pub fn connect() -> Result<Self, String> {
        Self::connect_to(None)
    }
    pub fn connect_to(session: Option<Session>) -> Result<Self, String> {
        if let Some(child) = session {
            child.verify()?;
        }
        let addr = SocketAddr::from(([127, 0, 0, 1], 6742));
        let mut server = Self::from_socket(
            TcpStream::connect_timeout(&addr, TIMEOUT)
                .map_err(|e| format!("OpenRGB est inaccessible ({addr}, {e})."))?,
        )?;
        if let Some(child) = session {
            child.verify()?;
        }
        server.session = session;
        Ok(server)
    }
    fn from_socket(mut socket: TcpStream) -> Result<Self, String> {
        socket.set_nodelay(true).map_err(io_error)?;
        socket.set_write_timeout(Some(TIMEOUT)).map_err(io_error)?;
        exchange(&mut socket, 0, 40, &6u32.to_le_bytes(), &[], None)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut query =
            |id, cmd, body: &[u8]| exchange(&mut socket, id, cmd, body, &[], Some(deadline));
        let list = query(0, 0, &[])?;
        let mut cursor = Cursor(&list);
        let n = cursor.u32()? as usize;
        if n > 128 || list.len() != 4 + 4 * n {
            return Err("Échange OpenRGB interrompu (device list).".into());
        }
        let mut controllers = Vec::with_capacity(n);
        let mut targets = BTreeMap::new();
        let mut ids = BTreeSet::new();
        let mut direct = vec![];
        let mut other_count = 0;
        for _ in 0..n {
            if Instant::now() >= deadline {
                return Err("Échange OpenRGB interrompu (timeout).".into());
            }
            let id = cursor.u32()?;
            if !ids.insert(id) {
                return Err("Échange OpenRGB interrompu (duplicate ID).".into());
            }
            let descriptor = query(id, 1, &[])?;
            let device = Descriptor::parse(id, &descriptor)?;
            controllers.push(device.caps.clone());
            let Some((name, order)) = device.dedicated(false)? else {
                if let Some(peer) = direct::Peer::from_device(&device) {
                    direct.push(peer);
                }
                other_count += 1;
                continue;
            };
            if targets
                .insert(
                    name,
                    Target {
                        id,
                        order,
                        started: false,
                        previous: None,
                    },
                )
                .is_some()
            {
                return Err(format!("Cible OpenRGB ambiguë ({name})."));
            }
        }
        Ok(Self {
            session: None,
            controllers,
            socket,
            stats: Default::default(),
            other_count,
            targets,
            direct,
        })
    }
    #[cfg(test)]
    pub fn has_others(&self) -> bool {
        self.other_count != 0
    }
    pub fn devices(&self) -> Vec<String> {
        self.targets
            .keys()
            .map(|s| s.to_string())
            .chain(self.direct.iter().filter(|p| p.mapping.is_some()).map(|p| {
                match (p.mapping, p.studio) {
                    (Some(direct::Map::Studio), Some(key)) => key.to_owned(),
                    _ => format!("Direct #{}", p.id),
                }
            }))
            .collect()
    }
    #[cfg(test)]
    pub fn frame(&mut self, colors: &BTreeMap<String, Vec<[u8; 3]>>) -> Result<(), String> {
        self.transmit(colors, || false)
    }
    fn transmit(
        &mut self,
        colors: &crate::engine::Frame,
        closed: impl Fn() -> bool,
    ) -> Result<(), String> {
        for &name in self.targets.keys() {
            if let Some(samples) = colors.get(name) {
                let expected = if name == "gpu" { 4 } else { 10 };
                if samples.len() != expected {
                    return Err(format!(
                        "Échange OpenRGB interrompu ({name}, {expected} LED)."
                    ));
                }
            }
        }
        let mut out = Sender(&mut self.socket, &self.controllers, &closed);
        for (&name, target) in &mut self.targets {
            let Some(samples) = colors.get(name) else {
                continue;
            };
            if !target.started {
                // SetCustomMode choisit Direct en premier sur ces deux modèles.
                if !out.send(target.id, 1100, &[])? {
                    break;
                }
                target.started = true;
            }
            let n = target.order.len();
            let mut payload = [0u8; 46];
            let size = 6 + 4 * n;
            payload[..4].copy_from_slice(&(size as u32).to_le_bytes());
            payload[4..6].copy_from_slice(&(n as u16).to_le_bytes());
            for (pixel, &index) in payload[6..size]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&target.order)
            {
                pixel[..3].copy_from_slice(&samples[index]);
            }
            if !out.send(target.id, 1050, &payload[..size])? {
                break;
            }
            let index = match name {
                "gpu" => 0,
                "ram89" => 1,
                "ram91" => 2,
                _ => return Err(INVALID.into()),
            };
            self.stats.frames[index] += 1;
            self.stats.changes[index] +=
                u64::from(target.previous.replace(payload) != Some(payload));
        }
        Ok(())
    }
}

fn io_error(e: std::io::Error) -> String {
    format!("Échange OpenRGB interrompu ({e}).")
}
fn read(s: &mut TcpStream, mut dst: &mut [u8], deadline: Instant) -> Result<(), String> {
    while !dst.is_empty() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("Délai OpenRGB dépassé".into());
        }
        s.set_read_timeout(Some(remaining)).map_err(io_error)?;
        let n = s.read(dst).map_err(io_error)?;
        if n == 0 {
            return Err("Connexion OpenRGB fermée".into());
        }
        dst = &mut dst[n..];
    }
    Ok(())
}

// Les notifications 1150 peuvent annoncer une nouvelle configuration entre deux
// images ou pendant un échange. Ne laisser passer que les couleurs et le retour
// de SetCustomMode des deux profils dédiés, jamais un changement de mode Direct.
fn header(
    s: &mut TcpStream,
    deadline: Instant,
    controllers: &[Capabilities],
) -> Result<Option<(u32, u32, usize)>, String> {
    let mut bytes = [0; 16];
    read(s, &mut bytes, deadline)?;
    let mut h = Cursor(&bytes);
    if h.take(4)? != b"ORGB" {
        return Err("Échange OpenRGB interrompu (signature).".into());
    }
    let dev = h.u32()?;
    let kind = h.u32()?;
    let size = h.u32()? as usize;
    if size > 1024 * 1024 {
        return Err("Échange OpenRGB interrompu (reply size).".into());
    }
    if kind == 100 {
        return Err(CHANGED.into());
    }
    if kind != 1150 {
        return Ok(Some((dev, kind, size)));
    }
    let mut data = vec![0; size];
    read(s, &mut data, deadline)?;
    let mut c = Cursor(&data);
    if c.u32()? as usize != size {
        return Err(INVALID.into());
    }
    let known = controllers.iter().find(|p| p.id == dev);
    let valid = match c.u32()? {
        0 => {
            let n = c.count()?;
            n * 4 == c.0.len() && (controllers.is_empty() || known.is_some_and(|p| p.leds == n))
        }
        1 => {
            let update = Descriptor::read(dev, c)?;
            known.is_some_and(|p| {
                p.identity == update.caps.identity && p.direct == Some(update.caps.active)
            }) && update.dedicated(true)?.is_some()
        }
        _ => false,
    };
    valid.then_some(None).ok_or_else(|| CHANGED.into())
}

struct Sender<'a>(&'a mut TcpStream, &'a [Capabilities], &'a dyn Fn() -> bool);

impl Sender<'_> {
    fn send(&mut self, id: u32, cmd: u32, body: &[u8]) -> Result<bool, String> {
        let Self(socket, controllers, closed) = self;
        if closed() {
            return Ok(false);
        }
        pending(socket, controllers)?;
        if closed() {
            return Ok(false);
        }
        exchange(socket, id, cmd, body, controllers, None)?;
        Ok(true)
    }
}

// Traiter les notifications déjà reçues avant de revérifier le consentement.
fn pending(s: &mut TcpStream, controllers: &[Capabilities]) -> Result<(), String> {
    let deadline = Instant::now() + TIMEOUT;
    for _ in 0..16 {
        s.set_nonblocking(true).map_err(io_error)?;
        let next = s.peek(&mut [0]);
        s.set_nonblocking(false).map_err(io_error)?;
        match next {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(io_error(e)),
            Ok(_) if header(s, deadline, controllers)?.is_none() => (),
            _ => return Err(INVALID.into()),
        }
    }
    Err("Échange OpenRGB interrompu (notifications).".into())
}

// NetworkProtocol.h et NetworkServer.cpp, OpenRGB release_1.1.
// Une réponse de lecture précède l’accusé. Aucune commande de sauvegarde.
fn exchange(
    s: &mut TcpStream,
    id: u32,
    cmd: u32,
    body: &[u8],
    controllers: &[Capabilities],
    inventory_deadline: Option<Instant>,
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + TIMEOUT;
    let deadline = inventory_deadline.map_or(deadline, |limit| limit.min(deadline));
    if body.len() > direct::BYTES {
        return Err(INVALID.into());
    }
    let mut packet = [0u8; 16 + direct::BYTES];
    packet[..4].copy_from_slice(b"ORGB");
    packet[4..8].copy_from_slice(&id.to_le_bytes());
    packet[8..12].copy_from_slice(&cmd.to_le_bytes());
    packet[12..16].copy_from_slice(&(body.len() as u32).to_le_bytes());
    packet[16..16 + body.len()].copy_from_slice(body);
    s.write_all(&packet[..16 + body.len()]).map_err(io_error)?;
    let mut response = None;
    for _ in 0..16 {
        let Some((dev, kind, size)) = header(s, deadline, controllers)? else {
            continue;
        };
        if kind == 10 && dev == id && size == 8 {
            let mut bytes = [0; 8];
            read(s, &mut bytes, deadline)?;
            let mut ack = Cursor(&bytes);
            if ack.u32()? != cmd {
                return Err("Échange OpenRGB interrompu (ack).".into());
            }
            let status = ack.u32()?;
            if status != 0 {
                return Err(format!(
                    "Échange OpenRGB interrompu (command {cmd}, ID {id}, status {status})."
                ));
            }
            if matches!(cmd, 0 | 1 | 40) && response.is_none() {
                return Err("Échange OpenRGB interrompu (no reply).".into());
            }
            return Ok(response.unwrap_or_default());
        }
        let mut data = vec![0; size];
        read(s, &mut data, deadline)?;
        if cmd == 40 && kind == 51 {
            continue;
        }
        if dev != id || kind != cmd || response.is_some() || !matches!(cmd, 0 | 1 | 40) {
            return Err("Échange OpenRGB interrompu (packet).".into());
        }
        if cmd == 40 && (size != 4 || Cursor(&data).u32()? < 6) {
            return Err("OpenRGB SDK 6 requis".into());
        }
        response = Some(data);
    }
    Err("Échange OpenRGB interrompu (notifications).".into())
}

struct Cursor<'a>(&'a [u8]);
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (bytes, rest) = self.0.split_at_checked(n).ok_or(INVALID)?;
        self.0 = rest;
        Ok(bytes)
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn count(&mut self) -> Result<usize, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as usize)
    }
    fn block(&mut self) -> Result<&'a [u8], String> {
        let n = self.count()?;
        self.take(n)
    }
    // Descriptors may use a Windows code page for opaque vendor and LED labels.
    // Keep length and NUL validation, and require UTF-8 only for names we display or match.
    fn opaque_string(&mut self) -> Result<&'a CStr, String> {
        CStr::from_bytes_with_nul(self.block()?).map_err(|_| INVALID.into())
    }
    fn string(&mut self) -> Result<&'a str, String> {
        self.opaque_string()?.to_str().map_err(|_| INVALID.into())
    }
    fn direct_mode(
        &mut self,
        n: usize,
        active: Option<usize>,
    ) -> Result<Option<(usize, u32)>, String> {
        let mut direct = None;
        for index in 0..n {
            let name = self.string()?;
            // Drapeaux, bornes de vitesse, luminosité et couleurs, puis vitesse, luminosité et direction.
            let flags = self.u32()?;
            self.take(36)?;
            let color_mode = self.u32()?;
            if (direct.is_none() || active == Some(index)) && name == "Direct" && color_mode == 1 {
                direct = Some((index, flags));
            }
            let colors = self.count()?;
            self.take(4 * colors)?;
        }
        Ok(direct)
    }
    fn zones(&mut self) -> Result<Vec<catalog::Zone<'a>>, String> {
        let n = self.count()?;
        if n > 512 {
            return Err(INVALID.into());
        }
        let mut zones = Vec::with_capacity(n);
        for _ in 0..n {
            let name = self.opaque_string()?.to_bytes();
            let kind = self.u32()?;
            let min = self.u32()? as usize;
            let max = self.u32()? as usize;
            let leds = self.u32()? as usize;
            let matrix = self.block()?; // Nom, type, dimensions et matrice.
            let segments = self.count()?;
            for _ in 0..segments {
                self.block()?;
                self.take(12)?;
                self.block()?;
                self.take(4)?;
            }
            let flags = self.u32()?;
            let active = self.u32()?;
            let n = self.count()?;
            self.direct_mode(n, None)?;
            self.block()?;
            zones.push(catalog::Zone {
                name,
                kind,
                min,
                max,
                leds,
                matrix,
                custom: flags != 0 || active != u32::MAX || n != 0 || segments != 0,
            });
        }
        Ok(zones)
    }
    fn tail(&mut self, count: usize) -> Result<(u32, &'a [u8]), String> {
        if self.count()? != count {
            return Err(INVALID.into());
        }
        self.take(4 * count)?;
        let metadata = self.0;
        for _ in 0..self.count()? {
            self.block()?;
        }
        let flags = self.u32()?;
        self.block()?;
        let config_size = self.u32()? as usize;
        CStr::from_bytes_with_nul(self.take(config_size)?).map_err(|_| INVALID)?;
        if !self.0.is_empty() {
            return Err(INVALID.into());
        }
        Ok((flags, metadata))
    }
}

#[cfg(test)]
fn parse(bytes: &[u8]) -> Result<Option<(&'static str, Vec<usize>)>, String> {
    Descriptor::parse(0, bytes)?.dedicated(false)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpListener;
    mod explicit {
        include!("openrgb/direct_tests.rs");
    }
    mod qualified;
    pub(crate) use qualified::{delayed_gpu, memory_and_fans, razer_inventory};
    use std::thread;
    fn string(out: &mut Vec<u8>, s: &str) {
        out.extend(((s.len() + 1) as u16).to_le_bytes());
        out.extend(s.as_bytes());
        out.push(0);
    }
    fn fixture(name: &str, address: &str, leds: &[&str], direct: &str) -> Vec<u8> {
        let mut p = vec![0; 4];
        p.extend(if address.is_empty() { 2u32 } else { 1 }.to_le_bytes());
        for s in [name, "vendor", "description", "version", "serial", address] {
            string(&mut p, s)
        }
        p.extend([1, 0, 0, 0, 0, 0]);
        string(&mut p, direct);
        p.extend([0; 40]);
        p.extend([1, 0, 0, 0, 0, 0]);
        p.extend([1, 0]);
        string(&mut p, "Zone");
        p.extend([0; 16 + 2 + 2 + 4 + 4 + 2]);
        string(&mut p, "");
        p.extend((leds.len() as u16).to_le_bytes());
        for s in leds {
            string(&mut p, s)
        }
        p.extend((leds.len() as u16).to_le_bytes());
        p.resize(p.len() + leds.len() * 4, 0);
        p.extend([0; 6]);
        string(&mut p, "");
        p.extend([1, 0, 0, 0, 0]);
        let size = p.len() as u32;
        p[..4].copy_from_slice(&size.to_le_bytes());
        p
    }
    fn reply(s: &mut TcpStream, id: u32, cmd: u32, body: &[u8]) {
        let mut p = b"ORGB".to_vec();
        for n in [id, cmd, body.len() as u32] {
            p.extend(n.to_le_bytes())
        }
        p.extend(body);
        s.write_all(&p).unwrap();
    }
    fn signal(s: &mut TcpStream, id: u32, reason: u32, body: &[u8]) {
        let mut data = ((8 + body.len()) as u32).to_le_bytes().to_vec();
        data.extend(reason.to_le_bytes());
        data.extend(body);
        reply(s, id, 1150, &data);
    }
    fn request(
        s: &mut TcpStream,
        id: u32,
        cmd: u32,
        body: &[u8],
        response: Option<&[u8]>,
        status: u32,
    ) {
        let mut b = vec![0; 16 + body.len()];
        s.read_exact(&mut b).unwrap();
        assert_eq!(&b[..4], b"ORGB");
        assert_eq!(b[4..8], id.to_le_bytes());
        assert_eq!(b[8..12], cmd.to_le_bytes());
        assert_eq!(b[12..16], (body.len() as u32).to_le_bytes());
        assert_eq!(&b[16..], body);
        if let Some(r) = response {
            reply(s, id, cmd, r)
        }
        if cmd == 40 {
            reply(s, 0, 51, b"OpenRGB\0")
        }
        reply(
            s,
            id,
            10,
            &[cmd.to_le_bytes(), status.to_le_bytes()].concat(),
        );
    }
    fn sdk_peer(listener: &TcpListener) -> TcpStream {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.set_nodelay(true).unwrap();
        request(&mut s, 0, 40, &[6, 0, 0, 0], Some(&[6, 0, 0, 0]), 0);
        s
    }

    fn mock_sdk(
        serve: impl FnOnce(&mut TcpStream) + Send + 'static,
    ) -> (Server, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let peer = thread::spawn(move || serve(&mut sdk_peer(&listener)));
        (
            Server::from_socket(TcpStream::connect(addr).unwrap()).unwrap(),
            peer,
        )
    }

    fn describe(s: &mut TcpStream, id: u32, device: Vec<u8>) {
        request(s, id, 1, &[], Some(&device), 0);
    }

    fn ram(address: &str) -> Vec<u8> {
        fixture(RAM, address, &["LED"; 10], "Direct")
    }

    fn direct_gpu() -> Vec<u8> {
        fixture(GPU, "", &["Front Logo", "Back Logo"], "Direct")
    }

    #[test]
    fn the_dedicated_route_rechecks_identity_and_refuses_unsafe_modes() {
        let read = |id, model| {
            probe_peer(move |s| {
                request(
                    s,
                    0,
                    0,
                    &[],
                    Some(&[1u32, id].map(u32::to_le_bytes).concat()),
                    0,
                );
                describe(s, id, model);
            })
        };
        let gpu = direct_gpu();
        let first = read(7, gpu.clone()).unwrap();
        assert!(
            read(8, gpu.clone())
                .unwrap()
                .matches_probe(Some(&first))
                .is_err()
        );
        let at = |key: &[u8]| gpu.windows(key.len()).position(|b| b == key).unwrap();
        let mut changed = gpu.clone();
        changed[at(b"serial")] ^= 1;
        assert!(
            read(7, changed)
                .unwrap()
                .matches_probe(Some(&first))
                .is_err()
        );
        for (pos, value) in [(at(b"Direct\0") + 8, 2), (gpu.len() - 12, 8)] {
            let mut changed = gpu.clone();
            changed[pos] = value;
            assert!(read(7, changed).is_err());
        }
    }
    #[test]
    fn probe_counts_only_exposed_points_and_closes_without_writes() {
        let inventory = probe_peer(|s| {
            let list = [5u32, 73, 42, 11, 56, 90].map(u32::to_le_bytes).concat();
            request(s, 0, 0, &[], Some(&list), 0);
            for (id, device) in [
                (73, ram("SMBus, address 0x59")),
                (42, fixture(GPU, "", &["Back Logo", "Front Logo"], "Direct")),
                (11, ram("SMBus, address 0x5B")),
                (56, ram("SMBus, address 0x58")),
                (90, fixture("Autre", "", &["LED"; 4], "Custom")),
            ] {
                describe(s, id, device);
            }
        })
        .unwrap();
        assert_eq!(inventory.targets, ["gpu", "ram89", "ram91"]);
        assert_eq!(inventory.points, 22);
        assert_eq!(inventory.other_count, 2);
    }

    fn probe_peer(
        serve: impl FnOnce(&mut TcpStream) + Send + 'static,
    ) -> Result<Inventory, String> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let peer = thread::spawn(move || {
            let mut s = sdk_peer(&listener);
            serve(&mut s);
            assert_eq!(s.read(&mut [0]).unwrap(), 0, "Command after probe");
        });
        let result = Server::from_socket(client).map(|server| server.inventory());
        peer.join().unwrap();
        result
    }

    #[test]
    fn probe_rejects_duplicates_and_incompatible_modes_then_closes() {
        for (ids, modes, reason) in [
            ([7u32, 7], &["Direct"][..], "duplicate ID"),
            ([7, 8], &["Direct", "Direct"], "ambiguë"),
            ([7, 8], &["Direct", "Custom"], "Mode Direct"),
        ] {
            let err = probe_peer(move |s| {
                let list = [2, ids[0], ids[1]].map(u32::to_le_bytes).concat();
                request(s, 0, 0, &[], Some(&list), 0);
                for (id, mode) in ids.into_iter().zip(modes) {
                    describe(s, id, fixture(GPU, "", &["Front Logo"], mode));
                }
            })
            .unwrap_err();
            assert!(err.contains(reason), "{err}");
        }
    }

    pub(crate) fn two_gpu_frames() -> (Server, thread::JoinHandle<()>) {
        mock_sdk(|s| {
            request(s, 0, 0, &[], Some(&[1, 0, 0, 0, 42, 0, 0, 0]), 0);
            describe(s, 42, direct_gpu());
            request(s, 42, 1100, &[], None, 0);
            for i in [1, 2] {
                request(
                    s,
                    42,
                    1050,
                    &[14, 0, 0, 0, 2, 0, i, 2, 3, 0, i, 2, 3, 0],
                    None,
                    0,
                );
            }
        })
    }
    #[test]
    fn queued_update_cannot_reassign_a_dedicated_output() {
        let swapped = fixture(GPU, "", &["Back Logo", "Front Logo"], "Direct");
        let moved = ram("SMBus, address 0x5B");
        let frame = BTreeMap::from([
            ("gpu".into(), vec![[1, 2, 3]; 4]),
            ("ram89".into(), vec![[1, 2, 3]; 10]),
        ]);
        for (before, reason, update) in [
            (direct_gpu(), 1, swapped[4..].to_vec()),
            (ram("SMBus, address 0x59"), 1, moved[4..].to_vec()),
            (direct_gpu(), 0, vec![1, 0, 1, 2, 3, 0]),
        ] {
            let (mut server, peer) = mock_sdk(move |s| {
                request(s, 0, 0, &[], Some(&[1, 0, 0, 0, 42, 0, 0, 0]), 0);
                describe(s, 42, before);
                signal(s, 42, reason, &update);
                assert_eq!(s.read(&mut [0]).unwrap(), 0, "Output after change");
            });
            assert_eq!(server.socket.peek(&mut [0]).unwrap(), 1);
            let result = server.frame(&frame);
            drop(server);
            peer.join().unwrap();
            assert_eq!(result, Err(CHANGED.into()));
        }
    }
    #[test]
    fn sdk6_direct_only_when_requested_and_rejection_propagates() {
        let (mut client, t) = mock_sdk(|s| {
            let list = [3u32, 42, 73, 11].map(u32::to_le_bytes).concat();
            request(s, 0, 0, &[], Some(&list), 0);
            describe(s, 42, direct_gpu());
            for (id, loc) in [
                (73, "I2C: SMBus, address 0x59"),
                (11, "I2C: SMBus, address 0x5B"),
            ] {
                describe(s, id, ram(loc));
            }
            request(s, 42, 1100, &[], None, 0);
            signal(s, 42, 1, &direct_gpu()[4..]);
            let rgb = [14, 0, 0, 0, 2, 0, 1, 2, 3, 0, 7, 8, 9, 0];
            request(s, 42, 1050, &rgb, None, 0);
            signal(s, 42, 0, &rgb[4..]);
            request(s, 73, 1100, &[], None, 0);
            let mut ram = vec![46, 0, 0, 0, 10, 0];
            for i in 0..10 {
                ram.extend([i, 4, 5, 0]);
            }
            request(s, 73, 1050, &ram, None, 0);
            request(s, 42, 1050, &rgb, None, 2);
        });
        assert_eq!(client.devices(), ["gpu", "ram89", "ram91"]);
        client.frame(&BTreeMap::new()).unwrap();
        let mut data = BTreeMap::from([(
            "gpu".into(),
            vec![[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]],
        )]);
        data.insert("ram89".into(), vec![]);
        assert!(client.frame(&data).is_err());
        data.insert("ram89".into(), (0..10).map(|i| [i, 4, 5]).collect());
        client.frame(&data).unwrap();
        assert!(client.frame(&data).unwrap_err().contains("status 2"));
        t.join().unwrap();
    }
    #[test]
    fn rejects_incompatible_or_invalid_server_before_inventory() {
        for (kind, size, body, reason) in [
            (40u32, 4u32, &[5, 0, 0, 0][..], "SDK 6"),
            (100, 0, &[], "inventaire"),
            (1150, 8, &[8, 0, 0, 0, 3, 0, 0, 0], "inventaire"),
            (40, 1_048_577, &[], "reply size"),
            (10, 8, &[0; 8], "ack"),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let peer = thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                socket.read_exact(&mut [0; 20]).unwrap();
                let mut packet = b"ORGB\0\0\0\0".to_vec();
                packet.extend(kind.to_le_bytes());
                packet.extend(size.to_le_bytes());
                packet.extend(body);
                socket.write_all(&packet).unwrap();
            });
            let error = Server::from_socket(TcpStream::connect(addr).unwrap())
                .err()
                .unwrap();
            peer.join().unwrap();
            assert!(error.contains(reason), "{error}");
        }
    }
    #[test]
    fn rejects_embedded_nul_in_location_and_unterminated_configuration() {
        let loc = "SMBus, address 0x58\0, address 0x59";
        assert!(parse(&fixture(RAM, loc, &["LED"; 10], "Direct")).is_err());
        let mut data = fixture(GPU, "", &["Back Logo"], "Direct");
        *data.last_mut().unwrap() = b'x';
        assert!(parse(&data).is_err());
    }

    #[test]
    fn partial_reply_cannot_extend_the_read_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.set_read_timeout(Some(TIMEOUT)).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        peer.write_all(b"O").unwrap();
        let start = Instant::now();
        assert!(read(&mut client, &mut [0; 16], start + Duration::from_millis(50)).is_err());
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn matches_evga_zone_names_even_when_reordered() {
        let names = [
            "Addressable Header",
            "Back Logo",
            "End plate Logo",
            "Front Logo",
        ];
        assert_eq!(
            parse(&fixture(GPU, "", &names, "Direct")).unwrap(),
            Some(("gpu", vec![3, 2, 1, 0]))
        );
        assert!(parse(&fixture(GPU, "", &["Back Logo"; 2], "Direct")).is_err());
    }
    #[test]
    fn device_change_requires_another_inventory_before_direct() {
        let checked = Inventory {
            session: None,
            controllers: vec![],
            direct: vec![],
            targets: vec!["gpu".into()],
            gpu_mask: 0b1111,
            points: 4,
            other_count: 0,
        };
        let mut changed = checked.clone();
        assert!(changed.matches_probe(Some(&checked)).is_ok());
        assert!(changed.matches_probe(None).is_err());
        changed.targets.push("ram89".into());
        assert!(changed.matches_probe(Some(&checked)).is_err());
        changed = checked.clone();
        changed.points = 2;
        assert!(changed.matches_probe(Some(&checked)).is_err());
        let mut same_count = changed.clone();
        changed.gpu_mask = 0b0011;
        same_count.gpu_mask = 0b0101;
        assert!(changed.matches_probe(Some(&same_count)).is_err());
    }
    #[test]
    fn filters_and_truncation() {
        for (model, loc) in [
            (RAM, "SMBus, address 0x58"),
            ("Corsair Vengeance RGB Pro SL DDR4", "SMBus, address 0x59"),
        ] {
            assert!(
                parse(&fixture(model, loc, &["LED"; 10], "Direct"))
                    .unwrap()
                    .is_none()
            );
        }
        assert!(parse(&fixture(RAM, "SMBus, address 0x59", &["LED"; 10], "Custom")).is_err());
        assert!(parse(&fixture(GPU, "", &["Unknown"], "Direct")).is_err());
        let f = fixture(GPU, "", &["Front Logo"], "Direct");
        for i in 4..f.len() {
            let mut b = f[..i].to_vec();
            b[..4].copy_from_slice(&(i as u32).to_le_bytes());
            assert!(parse(&b).is_err());
        }
    }
}

#[test]
#[ignore = "requires OpenRGB 1.1 with --nodetect on a dedicated test port"]
fn isolated_sdk_empty_server() -> Result<(), String> {
    let server = Server::from_socket(TcpStream::connect(("127.0.0.1", 16742)).map_err(io_error)?)?;
    assert!(!server.has_others());
    assert!(server.devices().is_empty());
    Ok(())
}
