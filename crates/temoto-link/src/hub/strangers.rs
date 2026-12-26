//! Bounds the network connections that are not let in yet, so that nobody can keep the paired
//! phones out by opening many.

use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio_util::sync::CancellationToken;

const MAX: usize = 16;
const MAX_PER_SOURCE: usize = 3;

#[derive(Debug, Default)]
pub(super) struct Strangers(Mutex<Waiting>);

#[derive(Debug, Default)]
struct Waiting {
    admitted: u64,
    /// Oldest first.
    strangers: Vec<Entry>,
}

#[derive(Debug)]
struct Entry {
    id: u64,
    source: IpAddr,
    evicted: CancellationToken,
}

/// A place among the strangers, until dropped.
#[derive(Debug)]
pub(super) struct Stranger {
    strangers: Arc<Strangers>,
    id: u64,
    pub(super) evicted: CancellationToken,
}

impl Strangers {
    /// Makes room by ending the oldest connection, of the same source if that has too many.
    pub(super) fn admit(self: &Arc<Self>, address: IpAddr) -> Stranger {
        let source = source(address);
        let mut waiting = self.waiting();
        let mut same = waiting
            .strangers
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.source == source)
            .map(|(index, _)| index);
        let oldest_same = same.next();
        let oldest = if same.count() + 1 >= MAX_PER_SOURCE {
            oldest_same
        } else {
            (waiting.strangers.len() >= MAX).then_some(0)
        };
        if let Some(oldest) = oldest {
            waiting.strangers.remove(oldest).evicted.cancel();
        }
        waiting.admitted += 1;
        let id = waiting.admitted;
        let evicted = CancellationToken::new();
        waiting.strangers.push(Entry {
            id,
            source,
            evicted: evicted.clone(),
        });
        Stranger {
            strangers: Arc::clone(self),
            id,
            evicted,
        }
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Stranger {
    fn drop(&mut self) {
        self.strangers
            .waiting()
            .strangers
            .retain(|entry| entry.id != self.id);
    }
}

/// One host can use any address of its IPv6 network.
fn source(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6((v6.to_bits() >> 64 << 64).into()),
        v4 @ IpAddr::V4(_) => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(number: u8) -> IpAddr {
        [10, 0, 0, number].into()
    }

    #[test]
    fn one_host_only_pushes_itself_out() {
        let strangers = Arc::new(Strangers::default());
        let phone = strangers.admit(host(1));
        let flood: Vec<_> = (0..100).map(|_| strangers.admit(host(2))).collect();
        assert!(!phone.evicted.is_cancelled());
        let left = flood.iter().filter(|one| !one.evicted.is_cancelled());
        assert_eq!(left.count(), MAX_PER_SOURCE);
        assert!(!flood[99].evicted.is_cancelled());
    }

    #[test]
    fn a_newcomer_replaces_the_oldest_when_full() {
        let strangers = Arc::new(Strangers::default());
        let all: Vec<_> = (0..17).map(|n| strangers.admit(host(n))).collect();
        let evicted: Vec<_> = all.iter().map(|one| one.evicted.is_cancelled()).collect();
        assert!(evicted[0]);
        assert!(!evicted[1..].contains(&true));
    }

    #[test]
    fn places_are_given_back() {
        let strangers = Arc::new(Strangers::default());
        let first = strangers.admit(host(1));
        for _ in 0..100 {
            drop(strangers.admit(host(1)));
        }
        assert!(!first.evicted.is_cancelled());
        assert_eq!(strangers.waiting().strangers.len(), 1);
    }

    #[test]
    fn an_ipv6_network_counts_as_one_source() {
        let same = |text: &str| source(text.parse().unwrap());
        assert_eq!(same("fd00::1"), same("fd00::ffff:1:2:3"));
        assert_ne!(same("fd00::1"), same("fd00:0:0:1::1"));
        assert_eq!(same("::ffff:10.0.0.1"), host(1));
    }
}
