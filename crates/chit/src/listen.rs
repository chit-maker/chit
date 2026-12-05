//! Where the proxy listens (`chit serve --listen`), and who can reach it.
//!
//! A place to listen is an address and port (`192.168.1.20:9100`,
//! `[::1]:9100`), a network interface's name and a port (`en0:9100`),
//! which is each address that interface has, or a host name and a port
//! (`localhost:9100`), which is each address it resolves to. Names are
//! read once, at start. `0.0.0.0` and `[::]` are every network, and only
//! when written out: the proxy's own default is this machine only,
//! [`DEFAULT`].

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, ToSocketAddrs};

use socket2::{Domain, Protocol, Socket, Type};

/// Where the proxy listens unless told: this machine only.
pub const DEFAULT: &str = "127.0.0.1:9100";

/// The addresses `spec` names, each with the port given. Read as an
/// address first, then as an interface's name, then as a host name: a name
/// that's both an interface and a host is the interface. An interface's
/// link-local IPv6 address (`fe80::`) is left out, since it takes a scope
/// as well as an address.
pub fn addrs(spec: &str) -> Result<Vec<SocketAddr>, String> {
    if let Ok(a) = spec.parse::<SocketAddr>() {
        return Ok(vec![a]);
    }
    let Some((host, port)) = spec.rsplit_once(':') else {
        return Err(format!(
            "`{spec}`: give an address, a network interface or a host name, and a port: 127.0.0.1:9100, en0:9100, localhost:9100"
        ));
    };
    if host.starts_with('[') || host.parse::<Ipv6Addr>().is_ok() {
        return Err(format!(
            "`{spec}`: write an IPv6 address in brackets, then its port: [::1]:9100"
        ));
    }
    let port: u16 = port
        .parse()
        .map_err(|_| format!("`{spec}`: `{port}` isn't a port: give a number, like {host}:9100"))?;
    let all = interfaces()?;
    let found: Vec<SocketAddr> = all
        .iter()
        .filter(|i| i.name == host)
        .map(|i| SocketAddr::new(i.ip(), port))
        .collect();
    if !found.is_empty() {
        return Ok(found);
    }
    let mut found = Vec::new();
    for a in (host, port).to_socket_addrs().into_iter().flatten() {
        if !found.contains(&a) {
            found.push(a);
        }
    }
    if found.is_empty() {
        let mut names: Vec<&str> = all.iter().map(|i| i.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        return Err(format!(
            "`{spec}`: `{host}` is neither a network interface on this machine nor a host name that resolves; give an address (127.0.0.1:{port}, 0.0.0.0:{port} for every network), a host name, or one of: {}",
            names.join(", ")
        ));
    }
    Ok(found)
}

/// A listener on `addr`. An IPv6 one is IPv6-only, so `[::]:9100` and
/// `0.0.0.0:9100` can both be listened on, on every system.
pub fn bind(addr: SocketAddr) -> io::Result<TcpListener> {
    let s = Socket::new(Domain::for_address(addr), Type::STREAM, Some(Protocol::TCP))?;
    if addr.is_ipv6() {
        s.set_only_v6(true)?;
    }
    // As std does: a port in TIME_WAIT can be listened on again at once.
    // (On Windows the option lets another program take the port.)
    #[cfg(unix)]
    s.set_reuse_address(true)?;
    s.bind(&addr.into())?;
    s.listen(128)?;
    Ok(s.into())
}

/// Who can reach a proxy listening on `addr`: "this machine only", "every
/// network", or the network of the interface that has the address
/// ("the network on en0, 192.168.1.0/24").
pub fn reach(addr: &SocketAddr) -> String {
    let ip = addr.ip();
    if ip.is_loopback() {
        return "this machine only".into();
    }
    if ip.is_unspecified() {
        return "every network".into();
    }
    let on = interfaces()
        .ok()
        .and_then(|all| all.into_iter().find(|i| i.ip() == ip));
    match on {
        Some(i) => format!("the network on {}, {}", i.name, network(&i.addr)),
        None => "the network it's on".into(),
    }
}

fn interfaces() -> Result<Vec<if_addrs::Interface>, String> {
    if_addrs::get_if_addrs()
        .map_err(|e| format!("can't list this machine's network interfaces: {e}"))
}

/// An interface's network, as `192.168.1.0/24`.
fn network(a: &if_addrs::IfAddr) -> String {
    let (net, len) = match a {
        if_addrs::IfAddr::V4(v) => (
            IpAddr::V4(Ipv4Addr::from(v.ip.to_bits() & v.netmask.to_bits())),
            v.prefixlen,
        ),
        if_addrs::IfAddr::V6(v) => (
            IpAddr::V6(Ipv6Addr::from(v.ip.to_bits() & v.netmask.to_bits())),
            v.prefixlen,
        ),
    };
    format!("{net}/{len}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            addrs("127.0.0.1:9100").unwrap(),
            [SocketAddr::from(([127, 0, 0, 1], 9100))]
        );
        assert_eq!(
            addrs("[::1]:9100").unwrap(),
            ["[::1]:9100".parse().unwrap()]
        );
        assert_eq!(
            addrs("0.0.0.0:9100").unwrap(),
            ["0.0.0.0:9100".parse().unwrap()]
        );
        assert_eq!(addrs("[::]:9100").unwrap(), ["[::]:9100".parse().unwrap()]);
    }

    #[test]
    fn misuse_is_refused() {
        for (spec, want) in [
            ("9100", "and a port"),
            ("::1:9100", "in brackets"),
            ("127.0.0.1:printer", "isn't a port"),
            ("en0:99999", "isn't a port"),
            // `.invalid` never resolves (RFC 6761).
            ("nowhere.invalid:9100", "`nowhere.invalid` is neither"),
        ] {
            let e = addrs(spec).unwrap_err();
            assert!(e.contains(want), "{spec}: {e}");
        }
    }

    /// A host name is each address it resolves to, once.
    #[test]
    fn a_host_by_name() {
        let got = addrs("localhost:9100").unwrap();
        assert!(!got.is_empty());
        assert!(
            got.iter().all(|a| a.port() == 9100 && a.ip().is_loopback()),
            "{got:?}"
        );
        let mut unique = got.clone();
        unique.dedup();
        assert_eq!(unique, got);
    }

    /// An IPv6 listener is IPv6-only, so every IPv4 and every IPv6 address
    /// can be listened on with the same port.
    #[test]
    fn ipv6_listeners_leave_ipv4_alone() {
        let v4 = bind("0.0.0.0:0".parse().unwrap()).unwrap();
        let port = v4.local_addr().unwrap().port();
        // A machine without IPv6 has nothing to test.
        if bind("[::1]:0".parse().unwrap()).is_err() {
            return;
        }
        let v6 = bind(SocketAddr::new(Ipv6Addr::UNSPECIFIED.into(), port)).unwrap();
        assert_eq!(v6.local_addr().unwrap().port(), port);
    }

    /// The loopback interface, whatever it's called here, is this machine's
    /// own addresses.
    #[test]
    fn an_interface_by_name() {
        let lo = if_addrs::get_if_addrs()
            .unwrap()
            .into_iter()
            .find(if_addrs::Interface::is_loopback)
            .expect("a loopback interface");
        let got = addrs(&format!("{}:9100", lo.name)).unwrap();
        assert!(
            got.iter().all(|a| a.port() == 9100 && a.ip().is_loopback()),
            "{got:?}"
        );
        assert!(got.contains(&SocketAddr::new(lo.ip(), 9100)));
    }

    #[test]
    fn who_can_reach_it() {
        assert_eq!(
            reach(&"127.0.0.1:9100".parse().unwrap()),
            "this machine only"
        );
        assert_eq!(reach(&"[::1]:9100".parse().unwrap()), "this machine only");
        assert_eq!(reach(&"0.0.0.0:9100".parse().unwrap()), "every network");
        assert_eq!(reach(&"[::]:9100".parse().unwrap()), "every network");
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        let v4 = if_addrs::IfAddr::V4(if_addrs::Ifv4Addr {
            ip: ip("192.168.1.20"),
            netmask: ip("255.255.255.0"),
            prefixlen: 24,
            broadcast: None,
        });
        assert_eq!(network(&v4), "192.168.1.0/24");
        // An interface's own address names it.
        if let Some(i) = if_addrs::get_if_addrs()
            .unwrap()
            .into_iter()
            .find(|i| !i.is_loopback())
        {
            let r = reach(&SocketAddr::new(i.ip(), 9100));
            assert!(
                r.starts_with(&format!("the network on {}, ", i.name)),
                "{r}"
            );
        }
    }
}
