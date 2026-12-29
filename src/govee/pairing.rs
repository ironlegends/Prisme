//! Association limitée à la session. Une réponse de découverte ne vaut jamais consentement.
use super::*;
use crate::lan::route::{self, Link};

pub(super) fn models() -> impl Iterator<Item = &'static str> {
    include_str!("models.txt")
        .lines()
        .skip(1)
        .flat_map(str::split_whitespace)
}

pub(super) fn dreamview() -> impl Iterator<Item = &'static str> {
    include_str!("dreamview.txt")
        .lines()
        .skip(1)
        .flat_map(str::split_whitespace)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device {
    pub sku: &'static str,
    pub addr: Ipv4Addr,
    pub(super) id: [u8; 32],
}

impl Device {
    pub(super) fn parse(msg: &Value, addr: Ipv4Addr) -> Option<Self> {
        let data = &msg["data"];
        if msg["cmd"] != "scan"
            || !addr.is_private()
            || data["ip"].as_str()?.parse::<Ipv4Addr>().ok()? != addr
        {
            return None;
        }
        let name = data["sku"].as_str()?;
        let sku = models().chain(dreamview()).find(|&s| s == name)?;
        let raw = data["device"].as_str()?;
        if !raw
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b':' | b'-'))
        {
            return None;
        }
        Some(Self {
            sku,
            addr,
            id: fingerprint(raw)?,
        })
    }
    pub fn label(self) -> String {
        format!(
            "{}  ·  {}  ·  #{:02X}{:02X}",
            self.sku, self.addr, self.id[0], self.id[1]
        )
    }
    pub fn on_lan_list(self) -> bool {
        models().any(|sku| sku == self.sku)
    }
    pub(super) fn mapped(self, config: &Config) -> bool {
        self.sku == config.sku && self.id == config.fingerprint && config.valid()
    }
    pub(crate) fn segments(self, config: Option<&Config>) -> Result<usize, String> {
        match config {
            Some(c) if self.mapped(c) => Ok(c.areas.len()),
            None if self.on_lan_list() => Ok(0),
            _ => Err("Découpage Govee absent.".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub layout: ZoneMap,
    pub device: Device,
    pub(super) link: Link,
}

fn add(found: &mut Vec<Device>, next: Device) -> Result<(), String> {
    if found.contains(&next) {
        return Ok(());
    }
    if found.len() >= 64 || found.iter().any(|p| p.id == next.id || p.addr == next.addr) {
        return Err(LOST.into());
    }
    found.push(next);
    Ok(())
}

pub(super) fn socket(local: Ipv4Addr, index: u32) -> Result<UdpSocket, String> {
    if cfg!(any(test, feature = "studio-lab")) {
        return Err("Banc d’essai en lecture seule.".into());
    }
    let socket = UdpSocket::bind(("0.0.0.0", 4002))
        .map_err(|e| format!("Port Govee 4002 indisponible ({e})."))?;
    route::bind_interface(&socket, index)?;
    socket
        .set_write_timeout(Some(Duration::from_millis(150)))
        .map_err(io)?;
    socket.set_multicast_ttl_v4(1).map_err(io)?;
    socket2::SockRef::from(&socket)
        .set_multicast_if_v4(&local)
        .map_err(io)?;
    socket.join_multicast_v4(&GROUP, &local).map_err(io)?;
    Ok(socket)
}

pub fn discover(epoch: u64) -> Result<Vec<Binding>, String> {
    let cancelled = || {
        crate::desktop::output_epoch() != epoch
            || !crate::desktop::unlocked()
            || crate::desktop::powered() != Some(true)
    };
    let (local, index) = lan()?;
    let socket = socket(local, index)?;
    let mut found = vec![];
    for _ in 0..2 {
        if cancelled() {
            return Err(CANCELLED.into());
        }
        socket.send_to(DISCOVER, (GROUP, 4001)).map_err(io)?;
        let until = Instant::now() + Duration::from_millis(650);
        while let Some((msg, addr)) =
            receive(&socket, until, &cancelled, |m, _| m["cmd"] == "scan")?
        {
            if let Some(device) = Device::parse(&msg["msg"], addr) {
                add(&mut found, device)?;
            }
        }
    }
    Ok(found
        .into_iter()
        .filter_map(|device| {
            let link = route::resolve(device.addr)?;
            (link.ip == local && link.index == index).then_some(Binding {
                device,
                link,
                layout: ZoneMap::Auto,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_model_needs_distinct_identities_and_addresses() {
        let a = Device {
            sku: "H6008",
            id: [1; 32],
            addr: Ipv4Addr::new(10, 0, 0, 1),
        };
        let b = Device {
            addr: Ipv4Addr::new(10, 0, 0, 2),
            id: [2; 32],
            ..a
        };
        let mut found = vec![];
        for d in [a, b, a] {
            add(&mut found, d).unwrap()
        }
        assert_eq!(found, [a, b]);
        assert!(add(&mut found, Device { id: a.id, ..b }).is_err());
        assert!(add(&mut found, Device { sku: "H6061", ..a }).is_err());
        assert!(
            Device::parse(
                &json!({"cmd":"scan","data":{"sku":"H9999","device":"demo","ip":a.addr}}),
                a.addr
            )
            .is_none()
        );
    }
}
