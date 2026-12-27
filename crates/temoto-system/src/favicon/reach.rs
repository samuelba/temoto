//! Keeps websites out there from sending us to devices at home.

use std::net::{IpAddr, Ipv6Addr};
use std::sync::OnceLock;

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

/// Finds servers. Once the first one was out there, all others must be too, wherever a website
/// says its page or its icon is.
#[derive(Debug, Default)]
pub struct Reach {
    servers: DefaultResolver,
    begins_at_home: OnceLock<bool>,
}

impl Resolver for Reach {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.servers.resolve(uri, config, timeout)?;
        let mut allowed = self.empty();
        for server in found.iter().filter(|server| self.allows(server.ip())) {
            allowed.push(*server);
        }
        if allowed.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(allowed)
    }
}

impl Reach {
    fn allows(&self, server: IpAddr) -> bool {
        let is_home = is_at_home(server);
        *self.begins_at_home.get_or_init(|| is_home) || !is_home
    }
}

/// Whether an address is of this computer or its network, rather than of the internet.
fn is_at_home(server: IpAddr) -> bool {
    match server.to_canonical() {
        IpAddr::V4(server) => {
            let [first, second, ..] = server.octets();
            // The last one is what providers and VPNs use inside.
            first == 0
                || server.is_loopback()
                || server.is_private()
                || server.is_link_local()
                || server.is_multicast()
                || server.is_broadcast()
                || (first == 100 && (64..128).contains(&second))
        }
        IpAddr::V6(server) => {
            server == Ipv6Addr::UNSPECIFIED
                || server.is_loopback()
                || server.is_unique_local()
                || server.is_unicast_link_local()
                || server.is_multicast()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: [&str; 12] = [
        "127.0.0.1",
        "0.0.0.0",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.0.1",
        "169.254.169.254",
        "100.64.0.1",
        "::1",
        "::",
        "fd00::1",
        "fe80::1",
        "::ffff:192.168.0.1",
    ];
    const OUT_THERE: [&str; 4] = ["1.1.1.1", "172.32.0.1", "100.128.0.1", "2606:4700::1111"];

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn a_website_out_there_cannot_send_us_home() {
        let reach = Reach::default();
        for server in OUT_THERE {
            assert!(reach.allows(ip(server)), "{server}");
        }
        for server in HOME {
            assert!(!reach.allows(ip(server)), "{server}");
        }
    }

    #[test]
    fn a_device_at_home_may_send_us_anywhere() {
        for first in HOME {
            let reach = Reach::default();
            for server in [first].iter().chain(&HOME).chain(&OUT_THERE) {
                assert!(reach.allows(ip(server)), "{first} to {server}");
            }
        }
    }
}
