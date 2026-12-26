//! Where phones on the same network find the desktop.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;

use mdns_sd::{IfKind, IfPredicate, ServiceDaemon, ServiceInfo};
use tokio::net::TcpListener;

use crate::identity::Fingerprint;

/// What phones browse for.
pub const SERVICE: &str = "_temoto._tcp.local.";

/// The port phones try first when nothing else was configured.
pub const DEFAULT_PORT: u16 = 47810;

/// As many as a QR code comfortably holds.
const MAX_ADDRESSES: usize = 4;

/// Listens on every interface. Takes any free port when another program has the wanted one:
/// phones learn the port from the QR code and over mDNS.
pub(crate) async fn listen(port: u16) -> io::Result<TcpListener> {
    match bind(port).await {
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            tracing::warn!(port, "the port is taken, using another");
            bind(0).await
        }
        bound => bound,
    }
}

async fn bind(port: u16) -> io::Result<TcpListener> {
    match TcpListener::bind((Ipv6Addr::UNSPECIFIED, port)).await {
        // Also when IPv6 is turned off.
        Err(error) if error.kind() != io::ErrorKind::AddrInUse => {
            TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await
        }
        bound => bound,
    }
}

/// The addresses a phone could reach, IPv4 first. Leaves out containers, virtual machines and
/// VPNs, of which a developer's machine has many.
pub fn addresses() -> Vec<IpAddr> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_else(|error| {
        tracing::warn!(%error, "cannot list the network's addresses");
        Vec::new()
    });
    let real = interfaces
        .iter()
        .filter(|interface| !interface.is_link_local() && is_real(&interface.name))
        .map(if_addrs::Interface::ip);
    let (v4, v6): (Vec<_>, Vec<_>) = real.partition(IpAddr::is_ipv4);
    v4.into_iter().chain(v6).take(MAX_ADDRESSES).collect()
}

/// Whether an interface is a network card, or a bridge or bond on top of one.
fn is_real(name: &str) -> bool {
    is_real_in(Path::new("/sys/class/net"), name)
}

fn is_real_in(root: &Path, name: &str) -> bool {
    let interface = root.join(name);
    interface.join("device").exists()
        || std::fs::read_dir(interface).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .and_then(|entry| entry.strip_prefix("lower_"))
                    .is_some_and(|lower| root.join(lower).join("device").exists())
            })
        })
}

/// Tells the network about this desktop until dropped.
pub(crate) struct Announcement(ServiceDaemon);

impl Announcement {
    pub(crate) fn start(
        desktop: Fingerprint,
        name: &str,
        port: u16,
    ) -> Result<Self, mdns_sd::Error> {
        let id = &desktop.to_string()[..16];
        // The name can be anything and may exist twice, the ID cannot.
        let properties = [("id", id), ("name", name)];
        let service = ServiceInfo::new(
            SERVICE,
            &format!("Temoto {id}"),
            &format!("temoto-{id}.local."),
            "",
            port,
            &properties[..],
        )?
        .enable_addr_auto();
        let daemon = ServiceDaemon::new()?;
        let announcement = Self(daemon);
        announcement.0.disable_interface(IfKind::All)?;
        announcement
            .0
            .enable_interface(IfKind::Predicate(IfPredicate::new(|interface| {
                is_real(&interface.name)
            })))?;
        announcement.0.register(service)?;
        Ok(announcement)
    }
}

impl Drop for Announcement {
    fn drop(&mut self) {
        // Also says goodbye to the network.
        if let Err(error) = self.0.shutdown() {
            tracing::debug!(%error, "cannot stop the announcement");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_taken_port_is_replaced() {
        let first = listen(0).await.unwrap();
        let port = first.local_addr().unwrap().port();
        let second = listen(port).await.unwrap();
        assert_ne!(second.local_addr().unwrap().port(), port);
    }

    #[test]
    fn containers_do_not_count_as_real() {
        let root = std::env::temp_dir().join(format!("temoto-net-{}", std::process::id()));
        for path in [
            "eth0/device",
            "br0/lower_eth0",
            "docker0/lower_veth1",
            "veth1",
        ] {
            std::fs::create_dir_all(root.join(path)).unwrap();
        }
        let real = ["eth0", "br0", "docker0", "veth1", "gone"].map(|name| is_real_in(&root, name));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(real, [true, true, false, false, false]);
    }
}
