//! Evens out how the pointer moves.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::time::Instant;

use super::pointing::Pointing;

/// Shorter than the time between two moves of a finger, so that what comes in time never waits.
const STEP: Duration = Duration::from_millis(8);

/// The part of what waits that one step takes, so that the pointer soon catches up with the finger.
const SHARE: usize = 8;

/// Moves that wait for their turn. Wi-Fi often holds them back and then brings them all at once,
/// which would make the pointer jump.
#[derive(Debug)]
pub struct Glide {
    waiting: VecDeque<Pointing>,
    after: Instant,
}

impl Glide {
    pub fn new() -> Self {
        Self {
            waiting: VecDeque::new(),
            after: Instant::now(),
        }
    }

    pub fn add(&mut self, pointing: Pointing) {
        self.waiting.push_back(pointing);
    }

    /// When to take the next step, if there is one.
    pub fn due(&self) -> Option<Instant> {
        (!self.waiting.is_empty()).then_some(self.after)
    }

    pub fn step(&mut self) -> Option<Pointing> {
        self.after = Instant::now() + STEP;
        self.first(self.waiting.len().div_ceil(SHARE))
    }

    /// As much of what waits as fits into one step, for when something else has to follow at once.
    pub fn rest(&mut self) -> Option<Pointing> {
        self.first(self.waiting.len())
    }

    pub fn clear(&mut self) {
        self.waiting.clear();
    }

    /// Up to `most` of them in one, as long as they are of the same kind.
    fn first(&mut self, most: usize) -> Option<Pointing> {
        let mut sum = self.waiting.pop_front()?;
        for _ in 1..most {
            let Some(both) = self.waiting.front().and_then(|&next| sum.with(next)) else {
                break;
            };
            sum = both;
            self.waiting.pop_front();
        }
        Some(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVE: Pointing = Pointing::Move(1.0, 2.0);
    const SCROLL: Pointing = Pointing::Scroll(0.0, 1.0);

    #[tokio::test(start_paused = true)]
    async fn a_move_that_comes_in_time_does_not_wait() {
        let mut glide = Glide::new();
        assert_eq!(glide.due(), None);
        for _ in 0..5 {
            glide.add(MOVE);
            assert!(glide.due().unwrap() <= Instant::now());
            assert_eq!(glide.step(), Some(MOVE));
            assert_eq!(glide.due(), None);
            tokio::time::advance(Duration::from_millis(12)).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn many_at_once_become_small_steps_that_catch_up_soon() {
        let mut glide = Glide::new();
        for _ in 0..20 {
            glide.add(MOVE);
        }
        let start = Instant::now();
        let mut far = Vec::new();
        while let Some(due) = glide.due() {
            tokio::time::sleep_until(due).await;
            let Some(Pointing::Move(x, _)) = glide.step() else {
                panic!("it moves");
            };
            far.push(x);
        }
        assert!((far.iter().sum::<f64>() - 20.0).abs() < 0.001);
        assert!(far.iter().all(|&x| x <= 3.0));
        assert!(start.elapsed() < Duration::from_millis(110));
    }

    #[test]
    fn the_rest_keeps_its_order_and_adds_up_only_what_is_alike() {
        let mut glide = Glide::new();
        for pointing in [MOVE, MOVE, SCROLL, MOVE] {
            glide.add(pointing);
        }
        let rest: Vec<_> = std::iter::from_fn(|| glide.rest()).collect();
        assert_eq!(rest, [Pointing::Move(2.0, 4.0), SCROLL, MOVE]);
        assert_eq!(glide.due(), None);
    }
}
