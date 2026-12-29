//! Resolve only numeric IPv4 routes in the current Windows compartment.
//! A connected socket is bound to both the source address and its physical interface.
use super::{FAILED, Target, UNAVAILABLE};
use std::{
    net::{Ipv4Addr, SocketAddrV4, UdpSocket},
    os::windows::io::AsRawSocket,
};
use windows::Win32::{
    NetworkManagement::{IpHelper::*, Ndis::*},
    Networking::WinSock::*,
};

fn sockaddr(ip: Ipv4Addr) -> SOCKADDR_INET {
    SOCKADDR_INET {
        Ipv4: SOCKADDR_IN {
            sin_family: AF_INET,
            sin_addr: IN_ADDR {
                S_un: IN_ADDR_0 {
                    S_addr: u32::from_ne_bytes(ip.octets()),
                },
            },
            ..Default::default()
        },
    }
}
fn ipv4(ip: SOCKADDR_INET) -> Option<Ipv4Addr> {
    // SAFETY: the address family precedes both variants. Read only an IPv4 body.
    unsafe {
        (ip.si_family == AF_INET)
            .then(|| Ipv4Addr::from(ip.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes()))
    }
}
fn local(src: Ipv4Addr, dest: Ipv4Addr, prefix: u8) -> bool {
    if src == dest || !src.is_private() || !dest.is_private() {
        return false;
    }
    let min = match src.octets()[0] {
        10 => 8,
        172 => 12,
        _ => 16,
    };
    if !(min..=30).contains(&prefix) {
        return false;
    }
    let mask = u32::MAX << (32 - prefix);
    let (a, b) = (u32::from(src), u32::from(dest));
    let host = |ip: u32| ip & !mask != 0 && ip & !mask != !mask;
    a & mask == b & mask && host(a) && host(b)
}

fn usable(
    dest: Ipv4Addr,
    nic: &MIB_IF_ROW2,
    route: &MIB_IPFORWARD_ROW2,
    src: &MIB_UNICASTIPADDRESS_ROW,
) -> bool {
    let Some(ip) = ipv4(src.Address) else {
        return false;
    };
    // SAFETY: each IP Helper row contains an initialized 64-bit NET_LUID.
    // A matching index alone is insufficient when Windows reuses an adapter slot.
    let same_adapter = unsafe {
        route.InterfaceLuid.Value != 0
            && nic.InterfaceLuid.Value == route.InterfaceLuid.Value
            && src.InterfaceLuid.Value == route.InterfaceLuid.Value
    };
    if !same_adapter {
        return false;
    }
    let bits = src.OnLinkPrefixLength;
    if !local(ip, dest, bits) {
        return false;
    }
    let network = Ipv4Addr::from(u32::from(ip) & (u32::MAX << (32 - bits)));
    // HardwareInterface (bit 0) is mandatory. Only ConnectorPresent (bit 2) may vary.
    matches!(nic.InterfaceAndOperStatusFlags._bitfield, 1 | 5)
        && nic.TunnelType == TUNNEL_TYPE_NONE
        && nic.OperStatus == IfOperStatusUp
        && nic.MediaConnectState == MediaConnectStateConnected
        && ((nic.Type == IF_TYPE_ETHERNET_CSMACD
            && nic.PhysicalMediumType == NdisPhysicalMedium802_3)
            || (nic.Type == IF_TYPE_IEEE80211
                && (nic.PhysicalMediumType == NdisPhysicalMediumNative802_11
                    || nic.PhysicalMediumType == NdisPhysicalMediumWirelessLan)))
        && nic.InterfaceIndex != 0
        && nic.InterfaceIndex == route.InterfaceIndex
        && nic.InterfaceIndex == src.InterfaceIndex
        && src.DadState == IpDadStatePreferred
        && !src.SkipAsSource
        && !route.Loopback
        && route.Protocol == MIB_IPPROTO_LOCAL
        && ipv4(route.NextHop) == Some(Ipv4Addr::UNSPECIFIED)
        && route.DestinationPrefix.PrefixLength == bits
        && ipv4(route.DestinationPrefix.Prefix) == Some(network)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub ip: Ipv4Addr,
    pub index: u32,
    luid: u64,
    prefix: u8,
    network: windows_core::GUID,
}

pub(crate) fn resolve(dest: Ipv4Addr) -> Option<Link> {
    if !dest.is_private() {
        return None;
    }
    let address = sockaddr(dest);
    let mut index = 0;
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut source = SOCKADDR_INET::default();
    // SAFETY: stack-backed structures remain live through each synchronous lookup.
    // IP Helper only reads local state. No probe, reverse lookup or neighbor discovery.
    unsafe {
        if GetBestInterfaceEx(std::ptr::from_ref(&address).cast(), &mut index) != 0
            || index == 0
            || GetBestRoute2(None, index, None, &address, 0, &mut route, &mut source).is_err()
            || route.InterfaceIndex != index
        {
            return None;
        }
        let mut nic = MIB_IF_ROW2 {
            InterfaceLuid: route.InterfaceLuid,
            ..Default::default()
        };
        let mut src = MIB_UNICASTIPADDRESS_ROW {
            InterfaceLuid: route.InterfaceLuid,
            Address: source,
            ..Default::default()
        };
        if GetIfEntry2Ex(MibIfEntryNormalWithoutStatistics, &mut nic).is_err()
            || GetUnicastIpAddressEntry(&mut src).is_err()
            || !usable(dest, &nic, &route, &src)
        {
            return None;
        }
        Some(Link {
            ip: ipv4(src.Address)?,
            index,
            luid: route.InterfaceLuid.Value,
            prefix: src.OnLinkPrefixLength,
            network: nic.NetworkGuid,
        })
    }
}

pub(crate) fn bind_interface(socket: &UdpSocket, index: u32) -> Result<(), &'static str> {
    socket.set_broadcast(false).map_err(|_| FAILED)?;
    socket.set_ttl(1).map_err(|_| FAILED)?;
    // SAFETY: setsockopt borrows a live socket and four network-order bytes.
    if unsafe {
        setsockopt(
            SOCKET(socket.as_raw_socket() as usize),
            IPPROTO_IP.0,
            IP_UNICAST_IF,
            Some(&index.to_be_bytes()),
        )
    } != 0
    {
        return Err(UNAVAILABLE);
    }
    Ok(())
}

pub(super) struct Output {
    socket: UdpSocket,
    dest: Ipv4Addr,
    link: Link,
}
impl Output {
    pub(super) fn open(target: Target) -> Result<Self, &'static str> {
        let dest = target.address;
        let link = resolve(dest).ok_or(UNAVAILABLE)?;
        let socket = UdpSocket::bind(SocketAddrV4::new(link.ip, 0)).map_err(|_| FAILED)?;
        socket.set_nonblocking(true).map_err(|_| FAILED)?;
        bind_interface(&socket, link.index)?;
        socket
            .connect(SocketAddrV4::new(dest, target.protocol.port()))
            .map_err(|_| FAILED)?;
        Ok(Self { socket, dest, link })
    }
}
impl super::session::Output for Output {
    fn check(&self) -> Result<(), &'static str> {
        if resolve(self.dest).as_ref() != Some(&self.link) {
            return Err(UNAVAILABLE);
        }
        Ok(())
    }
    fn send(&self, data: &[u8]) -> Result<(), &'static str> {
        if self.socket.send(data).ok() != Some(data.len()) {
            return Err(FAILED);
        }
        Ok(())
    }
}
#[cfg(test)]
pub(crate) fn fixture() -> Link {
    Link {
        ip: Ipv4Addr::LOCALHOST,
        index: 1,
        luid: 1,
        prefix: 24,
        network: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_distinct_hosts_on_a_known_private_prefix() {
        let src = Ipv4Addr::new(192, 168, 1, 20);
        let host = |last| Ipv4Addr::new(192, 168, 1, last);
        assert!(local(src, host(21), 24));
        assert!(local(src, host(17), 28));
        for (address, bits) in [
            (src, 24),
            (host(0), 24),
            (host(255), 24),
            (host(31), 28),
            (host(16), 28),
            (host(129), 25),
            (host(1), 0),
            (host(1), 15),
            (host(21), 31),
            (host(21), 32),
            (host(21), 255),
        ] {
            assert!(!local(src, address, bits));
        }
        assert!(!local(src, Ipv4Addr::new(192, 168, 2, 3), 24));
        assert!(!local(
            Ipv4Addr::new(10, 7, 0, 5),
            Ipv4Addr::new(10, 7, 7, 255),
            21
        ));
        assert!(!local(
            Ipv4Addr::new(172, 16, 1, 1),
            Ipv4Addr::new(172, 17, 1, 1),
            11
        ));
        assert!(!local(
            Ipv4Addr::new(127, 0, 0, 1),
            Ipv4Addr::new(127, 0, 0, 2),
            24
        ));
    }
}

#[cfg(test)]
mod windows_tests {
    use super::*;

    #[test]
    fn windows_ipv4_keeps_network_byte_order_and_rejects_other_families() {
        let addr = sockaddr(Ipv4Addr::new(172, 16, 55, 61));
        // SAFETY: the test constructs an IPv4 address above.
        assert_eq!(
            unsafe { addr.Ipv4.sin_addr.S_un.S_addr }.to_ne_bytes(),
            [172, 16, 55, 61]
        );
        assert_eq!(ipv4(addr), Some(Ipv4Addr::new(172, 16, 55, 61)));
        assert_eq!(
            ipv4(SOCKADDR_INET {
                si_family: AF_INET6
            }),
            None
        );
    }

    #[test]
    fn route_must_match_the_actual_prefix_and_a_physical_active_adapter() {
        let dest = Ipv4Addr::new(10, 7, 2, 20);
        let mut nic = MIB_IF_ROW2 {
            InterfaceLuid: NET_LUID_LH { Value: 17 },
            InterfaceIndex: 4,
            Type: IF_TYPE_ETHERNET_CSMACD,
            PhysicalMediumType: NdisPhysicalMedium802_3,
            OperStatus: IfOperStatusUp,
            MediaConnectState: MediaConnectStateConnected,
            InterfaceAndOperStatusFlags: MIB_IF_ROW2_0 { _bitfield: 1 },
            ..Default::default()
        };
        let src = MIB_UNICASTIPADDRESS_ROW {
            InterfaceLuid: NET_LUID_LH { Value: 17 },
            InterfaceIndex: 4,
            Address: sockaddr(Ipv4Addr::new(10, 7, 2, 56)),
            OnLinkPrefixLength: 24,
            DadState: IpDadStatePreferred,
            ..Default::default()
        };
        let route = MIB_IPFORWARD_ROW2 {
            DestinationPrefix: IP_ADDRESS_PREFIX {
                Prefix: sockaddr(Ipv4Addr::new(10, 7, 2, 0)),
                PrefixLength: 24,
            },
            Protocol: MIB_IPPROTO_LOCAL,
            InterfaceLuid: NET_LUID_LH { Value: 17 },
            InterfaceIndex: 4,
            NextHop: sockaddr(Ipv4Addr::UNSPECIFIED),
            ..Default::default()
        };
        assert!(usable(dest, &nic, &route, &src));
        nic.Type = IF_TYPE_IEEE80211;
        nic.PhysicalMediumType = NdisPhysicalMediumNative802_11;
        assert!(usable(dest, &nic, &route, &src));
        for bad in [
            MIB_IF_ROW2 {
                InterfaceLuid: NET_LUID_LH { Value: 18 },
                ..nic
            },
            MIB_IF_ROW2 {
                InterfaceIndex: 5,
                ..nic
            },
            MIB_IF_ROW2 {
                Type: IF_TYPE_PPP,
                ..nic
            },
            MIB_IF_ROW2 {
                PhysicalMediumType: NdisPhysicalMediumUnspecified,
                ..nic
            },
            MIB_IF_ROW2 {
                InterfaceAndOperStatusFlags: MIB_IF_ROW2_0 { _bitfield: 0 },
                ..nic
            },
            MIB_IF_ROW2 {
                InterfaceAndOperStatusFlags: MIB_IF_ROW2_0 { _bitfield: 3 },
                ..nic
            },
            MIB_IF_ROW2 {
                OperStatus: IfOperStatusDown,
                ..nic
            },
            MIB_IF_ROW2 {
                MediaConnectState: MediaConnectStateDisconnected,
                ..nic
            },
            MIB_IF_ROW2 {
                TunnelType: TUNNEL_TYPE_OTHER,
                ..nic
            },
        ] {
            assert!(!usable(dest, &bad, &route, &src));
        }
        for bad in [
            MIB_IPFORWARD_ROW2 {
                NextHop: sockaddr(Ipv4Addr::new(10, 7, 2, 1)),
                ..route
            },
            MIB_IPFORWARD_ROW2 {
                DestinationPrefix: IP_ADDRESS_PREFIX {
                    PrefixLength: 16,
                    ..route.DestinationPrefix
                },
                ..route
            },
            MIB_IPFORWARD_ROW2 {
                DestinationPrefix: IP_ADDRESS_PREFIX {
                    Prefix: sockaddr(Ipv4Addr::new(10, 7, 3, 0)),
                    ..route.DestinationPrefix
                },
                ..route
            },
            MIB_IPFORWARD_ROW2 {
                Protocol: MIB_IPPROTO_NETMGMT,
                ..route
            },
            MIB_IPFORWARD_ROW2 {
                Loopback: true,
                ..route
            },
        ] {
            assert!(!usable(dest, &nic, &bad, &src));
        }
        for bad in [
            MIB_UNICASTIPADDRESS_ROW {
                InterfaceLuid: NET_LUID_LH { Value: 20 },
                ..src
            },
            MIB_UNICASTIPADDRESS_ROW {
                OnLinkPrefixLength: 28,
                ..src
            },
            MIB_UNICASTIPADDRESS_ROW {
                DadState: IpDadStateTentative,
                ..src
            },
            MIB_UNICASTIPADDRESS_ROW {
                SkipAsSource: true,
                ..src
            },
            MIB_UNICASTIPADDRESS_ROW {
                Address: sockaddr(dest),
                ..src
            },
        ] {
            assert!(!usable(dest, &nic, &route, &bad));
        }
    }
}
