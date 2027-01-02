//! Requests to other systems, without opening a way into our own network.
//!
//! Where a name leads is decided by whoever runs its DNS, and can change
//! between a check and the connection. So addresses are checked where the
//! connection is made: names resolve to permitted addresses only, and those
//! are the ones connected to.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::Policy;
use reqwest::{Client, Url};

const TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, thiserror::Error)]
#[error("the address is not permitted")]
struct NotPermitted;

/// Whether to connect to `ip`. Without `private`, only to the public
/// internet. Addresses that only make sense on this very link, among them
/// those where cloud providers hand out credentials, are never permitted.
pub(crate) fn permitted(ip: IpAddr, private: bool) -> bool {
    match ip {
        IpAddr::V4(ip) => permitted_v4(ip, private),
        IpAddr::V6(ip) => match embedded(ip) {
            Some(ip) => permitted_v4(ip, private),
            None => permitted_v6(ip, private),
        },
    }
}

fn permitted_v4(ip: Ipv4Addr, private: bool) -> bool {
    let metadata = [
        // Alibaba Cloud, Azure, Oracle Cloud; most others are link-local.
        Ipv4Addr::new(100, 100, 100, 200),
        Ipv4Addr::new(168, 63, 129, 16),
        Ipv4Addr::new(192, 0, 0, 192),
    ];
    let [a, b, c, _] = ip.octets();
    let never = a == 0
        || a >= 224
        || ip.is_link_local()
        || ip.is_documentation()
        || (a, b, c) == (192, 0, 0)
        || metadata.contains(&ip);
    let internal = ip.is_private()
        || ip.is_loopback()
        // Shared address space and benchmarking.
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (18..20).contains(&b));
    !never && (private || !internal)
}

fn permitted_v6(ip: Ipv6Addr, private: bool) -> bool {
    let segments = ip.segments();
    // 2000::/3 is what has been given out. Of that, 2001::/23 is for
    // protocols such as tunnels, 2001:db8::/32 for examples, and 2002::/16
    // another tunnel.
    let public = segments[0] & 0xe000 == 0x2000
        && !(segments[0] == 0x2001 && (segments[1] < 0x200 || segments[1] == 0xdb8))
        && segments[0] != 0x2002;
    let internal = ip.is_loopback() || segments[0] & 0xfe00 == 0xfc00;
    let metadata = ip == Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254);
    public || (private && internal && !metadata)
}

/// The IPv4 address this one stands for.
fn embedded(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let translated = ip.segments()[..6] == [0x64, 0xff9b, 0, 0, 0, 0];
    ip.to_ipv4_mapped().or_else(|| {
        let [.., a, b, c, d] = ip.octets();
        translated.then(|| Ipv4Addr::new(a, b, c, d))
    })
}

struct Resolver {
    private: bool,
}

impl Resolve for Resolver {
    fn resolve(&self, name: Name) -> Resolving {
        let private = self.private;
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let addresses: Vec<_> = found
                .filter(|address| permitted(address.ip(), private))
                .collect();
            if addresses.is_empty() {
                return Err(NotPermitted.into());
            }
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

/// A client that only connects where it is permitted. Addresses written as
/// such in a URL are not resolved; [`check_url`] is for them.
pub(crate) fn client(private: bool) -> reqwest::Result<Client> {
    Client::builder()
        .dns_resolver(std::sync::Arc::new(Resolver { private }))
        .redirect(Policy::none())
        // A proxy from the environment would connect for us, unchecked.
        .no_proxy()
        .https_only(!private)
        .timeout(TIMEOUT)
        .user_agent("strata")
        .build()
}

/// Refuse what can be seen from the URL alone.
pub(crate) fn check_url(url: &Url, private: bool) -> Result<(), &'static str> {
    match url.scheme() {
        "https" => {}
        "http" if private => {}
        "http" => return Err("only https is possible outside the internal network"),
        _ => return Err("the address must start with https://"),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("put user names and passwords into a secret header, not into the address");
    }
    let ip = match url.host() {
        Some(url::Host::Ipv4(ip)) => IpAddr::V4(ip),
        Some(url::Host::Ipv6(ip)) => IpAddr::V6(ip),
        Some(url::Host::Domain(_)) => return Ok(()),
        None => return Err("the address needs a host"),
    };
    if permitted(ip, private) {
        Ok(())
    } else if permitted(ip, true) {
        Err("this address is in an internal network, which has to be allowed explicitly")
    } else {
        Err("this address is never permitted")
    }
}

/// Whether the connection was refused by us.
pub(crate) fn is_not_permitted(error: &reqwest::Error) -> bool {
    let mut source = std::error::Error::source(error);
    while let Some(error) = source {
        if error.is::<NotPermitted>() {
            return true;
        }
        source = error.source();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(addresses: &[&str], private: bool, expected: bool) {
        for address in addresses {
            let ip = address.parse().unwrap();
            assert_eq!(permitted(ip, private), expected, "{address} {private}");
        }
    }

    #[test]
    fn public_addresses_are_permitted() {
        let public = [
            "1.1.1.1",
            "172.32.0.1",
            "100.128.0.1",
            "2606:4700:4700::1111",
            "::ffff:1.1.1.1",
            "64:ff9b::1.1.1.1",
        ];
        check(&public, false, true);
        check(&public, true, true);
    }

    #[test]
    fn internal_addresses_need_permission_however_they_are_written() {
        let internal = [
            "127.0.0.1",
            "127.8.8.8",
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "100.64.0.1",
            "::1",
            "fd12::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::10.0.0.1",
        ];
        check(&internal, false, false);
        check(&internal, true, true);
    }

    #[test]
    fn metadata_link_local_and_special_addresses_are_never_permitted() {
        let never = [
            "169.254.169.254",
            "::ffff:169.254.169.254",
            "64:ff9b::169.254.169.254",
            "fd00:ec2::254",
            "100.100.100.200",
            "168.63.129.16",
            "192.0.0.192",
            "fe80::1",
            "fec0::1",
            "0.0.0.0",
            "::",
            "224.0.0.1",
            "ff02::1",
            "255.255.255.255",
            "2002:7f00:1::",
            "2001::1",
            "::127.0.0.1",
        ];
        check(&never, false, false);
        check(&never, true, false);
    }

    #[test]
    fn urls_cannot_disguise_an_address() {
        let check = |url: &str, private| check_url(&Url::parse(url).unwrap(), private);
        for disguised in [
            "https://2130706433/",
            "https://0x7f.1/",
            "https://0177.0.0.1/",
            "https://[::ffff:7f00:1]/",
        ] {
            assert!(check(disguised, false).is_err(), "{disguised}");
        }
        assert!(check("https://169.254.169.254/latest", true).is_err());
        assert!(check("http://example.org/", false).is_err());
        assert!(check("http://erp.internal/", true).is_ok());
        assert!(check("ftp://example.org/", true).is_err());
        assert!(check("https://user:secret@example.org/", false).is_err());
        assert!(check("https://example.org/", false).is_ok());
    }

    /// What a name resolves to is checked at the moment of connecting, so a
    /// name that is changed to lead inside (DNS rebinding) gets nowhere.
    #[tokio::test]
    async fn names_that_lead_inside_are_refused_when_connecting() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let url = format!("https://localhost:{port}/");
        let error = client(false).unwrap().get(url).send().await.unwrap_err();
        assert!(is_not_permitted(&error), "{error:?}");
        let accepted = tokio::time::timeout(Duration::from_millis(100), listener.accept()).await;
        assert!(accepted.is_err(), "nobody may have connected");
    }
}
