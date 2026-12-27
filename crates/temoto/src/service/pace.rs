//! Keeps one phone from asking for more than can be done.

use std::time::Duration;

use temoto_protocol::{FromPhone, Gesture};
use tokio::time::Instant;

const PER_SECOND: f64 = 60.0;
const AT_ONCE: f64 = 60.0;

/// Fills up over time; every message takes something out.
#[derive(Debug)]
pub struct Pace {
    left: f64,
    since: Instant,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            left: AT_ONCE,
            since: Instant::now(),
        }
    }

    /// Whether there is still room for this message.
    pub fn allows(&mut self, message: &FromPhone) -> bool {
        let passed: Duration = self.since.elapsed();
        self.since += passed;
        self.left = (self.left + passed.as_secs_f64() * PER_SECOND).min(AT_ONCE);
        let cost = cost(message);
        let fits = cost <= self.left;
        if fits {
            self.left -= cost;
        }
        fits
    }
}

/// A slider says a lot while it is dragged, and only its last value matters. Nobody taps as fast.
/// What a phone says about its countdowns must not get lost, as it says so only once.
fn cost(message: &FromPhone) -> f64 {
    match message {
        FromPhone::Touched {
            gesture: Gesture::Set { .. },
            ..
        } => 1.0,
        FromPhone::Touched { .. } | FromPhone::PageShown { .. } | FromPhone::WantBlobs { .. } => {
            4.0
        }
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use temoto_protocol::Fraction;

    use super::*;

    fn touched(gesture: Gesture) -> FromPhone {
        let component = 1;
        FromPhone::Touched { component, gesture }
    }

    #[tokio::test(start_paused = true)]
    async fn a_flood_of_taps_is_cut_off_for_a_moment() {
        let mut pace = Pace::new();
        let tap = touched(Gesture::Tap);
        let allowed = (0..1000).filter(|_| pace.allows(&tap)).count();
        assert_eq!(allowed, 15);
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(pace.allows(&tap));
    }

    #[tokio::test(start_paused = true)]
    async fn countdowns_are_always_heard() {
        let mut pace = Pace::new();
        let tap = touched(Gesture::Tap);
        while pace.allows(&tap) {}
        let running = Vec::new();
        assert!(pace.allows(&FromPhone::Countdowns { running }));
    }

    #[tokio::test(start_paused = true)]
    async fn a_dragged_slider_is_never_cut_off() {
        let mut pace = Pace::new();
        let value = Fraction::from(0.5);
        let drag = touched(Gesture::Set { value });
        for _ in 0..1000 {
            assert!(pace.allows(&drag));
            tokio::time::advance(Duration::from_millis(33)).await;
        }
    }
}
