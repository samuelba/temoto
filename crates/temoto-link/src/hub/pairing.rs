//! Whether a new phone may pair right now. One at a time, and only one per opening.

use subtle::ConstantTimeEq as _;
use temoto_protocol::{Refusal, Secret};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::PAIRING_OPEN;
use crate::pairing::{Digits, NoRandomness, random};

#[derive(Debug, Default)]
pub(super) struct Pairing(Option<Window>);

#[derive(Debug)]
struct Window {
    secret: Secret,
    until: Instant,
    asking: Option<Asking>,
}

/// A phone whose digits the user compares.
#[derive(Debug)]
struct Asking {
    /// Missing until both nonces are known.
    digits: Option<Digits>,
    answer: oneshot::Sender<bool>,
}

impl Pairing {
    pub(super) fn open(&mut self) -> Result<Secret, NoRandomness> {
        let secret = Secret(random()?);
        self.0 = Some(Window {
            secret,
            until: Instant::now() + PAIRING_OPEN,
            asking: None,
        });
        Ok(secret)
    }

    pub(super) fn close(&mut self) {
        self.0 = None;
    }

    /// Until when a phone may pair, if at all.
    pub(super) fn until(&self) -> Option<Instant> {
        self.current().map(|window| window.until)
    }

    fn current(&self) -> Option<&Window> {
        self.0
            .as_ref()
            .filter(|window| Instant::now() < window.until)
    }

    /// Closes the window when the secret is right, so that it works only once.
    pub(super) fn redeem(&mut self, shown: Secret) -> Result<(), Refusal> {
        let right = self
            .current()
            .is_some_and(|window| window.secret.0.0.ct_eq(&shown.0.0).into());
        if !right {
            return Err(Refusal::Expired);
        }
        self.close();
        Ok(())
    }

    /// Reserves the user's attention for one phone.
    ///
    /// A phone that leaves without an answer uses the opening up. Whoever commits first also
    /// learns the digits first, so with silent retries somebody in between could go on until
    /// their digits match the ones on the victim's screen.
    pub(super) fn ask(&mut self) -> Result<oneshot::Receiver<bool>, Refusal> {
        let open = self.until().is_some();
        let window = self.0.as_mut().filter(|_| open).ok_or(Refusal::NotPaired)?;
        if let Some(asking) = &window.asking {
            return Err(if asking.answer.is_closed() {
                Refusal::Expired
            } else {
                Refusal::Busy
            });
        }
        let (answer, answered) = oneshot::channel();
        window.asking = Some(Asking {
            digits: None,
            answer,
        });
        Ok(answered)
    }

    /// The digits the user is about to see for the phone that asked.
    pub(super) fn show(&mut self, digits: Digits) {
        if let Some(asking) = self.0.as_mut().and_then(|window| window.asking.as_mut()) {
            asking.digits = Some(digits);
        }
    }

    /// Counts only for the phone with these digits. Another one may have taken its place just
    /// before the user clicked.
    pub(super) fn answer(&mut self, digits: Digits, same: bool) {
        let asking = self.0.as_mut().and_then(|window| {
            window
                .asking
                .take_if(|asking| asking.digits == Some(digits))
        });
        if asking.is_some_and(|asking| asking.answer.send(same).is_ok()) && same {
            self.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use temoto_protocol::Hex;

    use super::*;
    use crate::identity::Fingerprint;
    use crate::pairing::digits;

    fn some_digits(seed: u8) -> Digits {
        let fingerprint: Fingerprint = "a1".repeat(32).parse().unwrap();
        digits(fingerprint, fingerprint, &Hex([seed; 32]), &Hex([0; 32]))
    }

    #[tokio::test]
    async fn a_secret_works_once() {
        let mut pairing = Pairing::default();
        let secret = pairing.open().unwrap();
        assert_eq!(
            pairing.redeem(Secret(Hex([0; 16]))),
            Err(Refusal::Expired),
            "a wrong secret"
        );
        assert_eq!(pairing.redeem(secret), Ok(()));
        assert_eq!(pairing.redeem(secret), Err(Refusal::Expired));
    }

    #[tokio::test(start_paused = true)]
    async fn an_old_secret_is_refused() {
        let mut pairing = Pairing::default();
        let secret = pairing.open().unwrap();
        tokio::time::advance(PAIRING_OPEN).await;
        assert_eq!(pairing.redeem(secret), Err(Refusal::Expired));
        assert_eq!(pairing.ask().err(), Some(Refusal::NotPaired));
    }

    #[tokio::test]
    async fn one_phone_is_compared_at_a_time() {
        let mut pairing = Pairing::default();
        assert_eq!(pairing.ask().err(), Some(Refusal::NotPaired));
        pairing.open().unwrap();
        let answer = pairing.ask().unwrap();
        assert_eq!(pairing.ask().err(), Some(Refusal::Busy));
        pairing.show(some_digits(1));
        pairing.answer(some_digits(1), true);
        assert_eq!(answer.await, Ok(true));
        assert_eq!(pairing.until(), None);
    }

    #[tokio::test]
    async fn leaving_without_an_answer_uses_the_opening_up() {
        let mut pairing = Pairing::default();
        let secret = pairing.open().unwrap();
        drop(pairing.ask().unwrap());
        assert_eq!(pairing.ask().err(), Some(Refusal::Expired));
        assert_eq!(pairing.redeem(secret), Ok(()), "the QR code still works");
        pairing.open().unwrap();
        assert!(pairing.ask().is_ok());
    }

    #[tokio::test]
    async fn a_declined_phone_leaves_pairing_open() {
        let mut pairing = Pairing::default();
        pairing.open().unwrap();
        let answer = pairing.ask().unwrap();
        pairing.show(some_digits(1));
        pairing.answer(some_digits(1), false);
        assert_eq!(answer.await, Ok(false));
        assert!(pairing.until().is_some());
    }

    #[tokio::test]
    async fn opening_again_drops_the_phone_being_compared() {
        let mut pairing = Pairing::default();
        pairing.open().unwrap();
        let answer = pairing.ask().unwrap();
        pairing.show(some_digits(1));
        pairing.open().unwrap();
        pairing.answer(some_digits(1), true);
        assert!(answer.await.is_err());
    }

    #[tokio::test]
    async fn an_answer_for_other_digits_does_not_count() {
        let mut pairing = Pairing::default();
        pairing.open().unwrap();
        let mut answer = pairing.ask().unwrap();
        pairing.answer(some_digits(1), true);
        pairing.show(some_digits(2));
        pairing.answer(some_digits(1), true);
        assert!(answer.try_recv().is_err());
        pairing.answer(some_digits(2), true);
        assert_eq!(answer.await, Ok(true));
    }
}
