#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::net::IpAddr;

    #[test]
    fn default_route_selection_excludes_tunnels_and_counts_interface_metric() {
        let routes = [
            Route {
                index: 4,
                luid: 4,
                name: "AQQUMA".into(),
                uplink: true,
                route_metric: 0,
                interface_metric: 0,
            },
            Route {
                index: 7,
                luid: 7,
                name: "Other tunnel".into(),
                uplink: false,
                route_metric: 1,
                interface_metric: 0,
            },
            Route {
                index: 9,
                luid: 9,
                name: "Wi-Fi".into(),
                uplink: true,
                route_metric: 0,
                interface_metric: 25,
            },
            Route {
                index: 12,
                luid: 12,
                name: "Ethernet".into(),
                uplink: true,
                route_metric: 5,
                interface_metric: 5,
            },
        ];
        assert_eq!(select_route(routes.iter().cloned()).unwrap().index, 12);
        assert!(select_route(routes.into_iter().take(2)).is_none());
    }

    #[tokio::test]
    async fn a_failed_windows_interface_bind_prevents_the_connection() {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        let invalid = Uplink {
            index: u32::MAX,
            luid: u64::MAX,
            name: "Missing".into(),
        };
        let result = bind_socket(&socket, &invalid, false);
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn no_upstream_still_allows_loopback_but_rejects_an_external_socket() {
        let network = ProbeNetwork::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (socket, address) = network.tcp_socket(listener.local_addr().unwrap()).unwrap();
        assert!(socket.connect(address).await.is_ok());
        let remote = IpAddr::from([198, 51, 100, 1]);
        assert!(!network.supports(remote));
        assert!(network.interface_name(remote).is_err());
        assert!(network.tcp_socket(SocketAddr::new(remote, 443)).is_err());
    }
}

use std::{
    io,
    net::{IpAddr, SocketAddr},
};
use tokio::net::TcpSocket;
#[cfg(windows)]
use windows_sys::Win32::{
    NetworkManagement::{
        IpHelper::{
            FreeMibTable, GetIfEntry2, GetIpForwardTable2, GetIpInterfaceEntry,
            IF_TYPE_ETHERNET_CSMACD, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_ROW2,
            MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2, MIB_IPINTERFACE_ROW,
        },
        Ndis::{IfOperStatusUp, TUNNEL_TYPE_NONE},
    },
    Networking::WinSock::{
        setsockopt, WSAGetLastError, ADDRESS_FAMILY, AF_INET, AF_INET6, IPPROTO_IP, IPPROTO_IPV6,
        IPV6_UNICAST_IF, IP_UNICAST_IF, SOCKADDR_INET,
    },
};

#[cfg(windows)]
#[derive(Clone)]
struct Route {
    index: u32,
    luid: u64,
    name: String,
    uplink: bool,
    route_metric: u32,
    interface_metric: u32,
}

#[cfg(windows)]
fn select_route(routes: impl IntoIterator<Item = Route>) -> Option<Route> {
    routes
        .into_iter()
        .filter(|route| {
            route.uplink && !route.name.is_empty() && !route.name.eq_ignore_ascii_case("AQQUMA")
        })
        .min_by_key(|route| {
            (
                u64::from(route.route_metric) + u64::from(route.interface_metric),
                route.index,
            )
        })
}

#[cfg(windows)]
struct Uplink {
    index: u32,
    luid: u64,
    name: String,
}

#[derive(Default)]
pub(crate) struct ProbeNetwork {
    #[cfg(windows)]
    ipv4: Option<Uplink>,
    #[cfg(windows)]
    ipv6: Option<Uplink>,
}

impl ProbeNetwork {
    pub(crate) fn has_ipv4_without_ipv6(&self) -> bool {
        #[cfg(windows)]
        return self.ipv4.is_some() && self.ipv6.is_none();
        #[cfg(not(windows))]
        false
    }

    #[cfg(all(test, windows))]
    pub(crate) fn fixture(ipv4: Option<&str>, ipv6: Option<&str>) -> Self {
        let uplink = |name: &str| Uplink {
            index: 1,
            luid: 1,
            name: name.into(),
        };
        Self {
            ipv4: ipv4.map(uplink),
            ipv6: ipv6.map(uplink),
        }
    }

    pub(crate) fn discover() -> Self {
        #[cfg(windows)]
        return Self {
            ipv4: windows_uplink(AF_INET),
            ipv6: windows_uplink(AF_INET6),
        };
        #[cfg(not(windows))]
        Self::default()
    }

    #[cfg(windows)]
    fn interface(&self, address: IpAddr) -> io::Result<Option<&Uplink>> {
        let address = address.to_canonical();
        if address.is_loopback() {
            return Ok(None);
        }
        let uplink = if address.is_ipv4() {
            &self.ipv4
        } else {
            &self.ipv6
        };
        uplink.as_ref().map(Some).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NetworkUnreachable,
                "Нет активного сетевого интерфейса для проверки",
            )
        })
    }

    pub(crate) fn interface_name(&self, address: IpAddr) -> io::Result<Option<&str>> {
        #[cfg(windows)]
        return self
            .interface(address)
            .map(|uplink| uplink.map(|uplink| uplink.name.as_str()));
        #[cfg(not(windows))]
        {
            let _ = address;
            Ok(None)
        }
    }

    pub(crate) fn supports(&self, address: IpAddr) -> bool {
        self.interface_name(address).is_ok()
    }

    pub(crate) fn tcp_socket(&self, address: SocketAddr) -> io::Result<(TcpSocket, SocketAddr)> {
        #[cfg(windows)]
        let address = match address.ip().to_canonical() {
            IpAddr::V4(ip) => SocketAddr::new(ip.into(), address.port()),
            IpAddr::V6(_) => address,
        };
        let socket = if address.is_ipv4() {
            TcpSocket::new_v4()?
        } else {
            TcpSocket::new_v6()?
        };
        #[cfg(windows)]
        if let Some(uplink) = self.interface(address.ip())? {
            bind_socket(&socket, uplink, address.is_ipv6())?;
        }
        Ok((socket, address))
    }
}

#[cfg(windows)]
fn bind_socket(socket: &TcpSocket, uplink: &Uplink, is_ipv6: bool) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    let mut adapter = MIB_IF_ROW2 {
        InterfaceIndex: uplink.index,
        ..Default::default()
    };
    // Winsock can accept a stale index at setsockopt time. Reject an absent,
    // disconnected or replaced interface before even attempting to connect.
    let status = unsafe { GetIfEntry2(&mut adapter) };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    if adapter.OperStatus != IfOperStatusUp || unsafe { adapter.InterfaceLuid.Value } != uplink.luid
    {
        return Err(io::Error::new(
            io::ErrorKind::NetworkUnreachable,
            "Изменился сетевой интерфейс проверки",
        ));
    }
    let (level, option, index) = if is_ipv6 {
        (IPPROTO_IPV6, IPV6_UNICAST_IF, uplink.index)
    } else {
        (IPPROTO_IP, IP_UNICAST_IF, uplink.index.to_be())
    };
    // Winsock takes a DWORD in network byte order for IPv4, host order for IPv6.
    let result = unsafe {
        setsockopt(
            socket.as_raw_socket() as usize,
            level,
            option,
            (&index as *const u32).cast(),
            size_of::<u32>() as i32,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }))
    }
}

#[cfg(windows)]
fn windows_uplink(family: ADDRESS_FAMILY) -> Option<Uplink> {
    let mut table = std::ptr::null_mut::<MIB_IPFORWARD_TABLE2>();
    // Windows owns the table and returns a variable-length array after the header.
    if unsafe { GetIpForwardTable2(family, &mut table) } != 0 || table.is_null() {
        return None;
    }
    let rows = unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!((*table).Table).cast::<MIB_IPFORWARD_ROW2>(),
            (*table).NumEntries as usize,
        )
    };
    let route = select_route(rows.iter().filter_map(|row| {
        if row.DestinationPrefix.PrefixLength != 0 || row.Loopback || row.InterfaceIndex == 0 {
            return None;
        }
        let mut adapter = MIB_IF_ROW2 {
            InterfaceLuid: row.InterfaceLuid,
            ..Default::default()
        };
        if unsafe { GetIfEntry2(&mut adapter) } != 0
            || adapter.OperStatus != IfOperStatusUp
            || adapter.TunnelType != TUNNEL_TYPE_NONE
            || matches!(adapter.Type, IF_TYPE_SOFTWARE_LOOPBACK | IF_TYPE_TUNNEL)
        {
            return None;
        }
        let mut interface = MIB_IPINTERFACE_ROW {
            Family: family,
            InterfaceLuid: row.InterfaceLuid,
            ..Default::default()
        };
        if unsafe { GetIpInterfaceEntry(&mut interface) } != 0
            || !interface.Connected
            || interface.DisableDefaultRoutes
        {
            return None;
        }
        // The hardware flag excludes Wintun/TAP. Hyper-V guests and external
        // switches can expose their ordinary Ethernet uplink as virtual hardware.
        let description = utf16_text(&adapter.Description);
        let hyper_v = adapter.Type == IF_TYPE_ETHERNET_CSMACD
            && (description.starts_with("Hyper-V Virtual Ethernet Adapter")
                || description.starts_with("Microsoft Hyper-V Network Adapter"))
            && has_gateway(row.NextHop);
        Some(Route {
            index: row.InterfaceIndex,
            luid: unsafe { adapter.InterfaceLuid.Value },
            name: utf16_text(&adapter.Alias),
            uplink: adapter.InterfaceAndOperStatusFlags._bitfield & 1 != 0 || hyper_v,
            route_metric: row.Metric,
            interface_metric: interface.Metric,
        })
    }));
    unsafe {
        FreeMibTable(table.cast());
    }
    route.map(|route| Uplink {
        index: route.index,
        luid: route.luid,
        name: route.name,
    })
}

#[cfg(windows)]
fn has_gateway(address: SOCKADDR_INET) -> bool {
    // The address family discriminates the active member of this Winsock union.
    unsafe {
        match address.si_family {
            AF_INET => address.Ipv4.sin_addr.S_un.S_addr != 0,
            AF_INET6 => address.Ipv6.sin6_addr.u.Byte != [0; 16],
            _ => false,
        }
    }
}

#[cfg(windows)]
fn utf16_text(chars: &[u16]) -> String {
    String::from_utf16_lossy(&chars[..chars.iter().position(|&ch| ch == 0).unwrap_or(chars.len())])
}
