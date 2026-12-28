//! Doing several things one after the other for one press.

use std::time::Duration;

use temoto_deck::{Component, ComponentId, Step, Style};
use temoto_link::hub::ConnectionId;
use temoto_protocol::Gesture;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{sleep, timeout};

use super::keyboard::Keyboard;
use super::programs::{WATCHED, started};
use super::request::Answer;
use super::touch::{Action, meaning};

pub const LOCKED: &str = "the screen is locked";
const QUITTING: &str = "Temoto is quitting";

/// A step with what it means, and its place in the list of the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    number: usize,
    does: Does,
}

#[derive(Debug, Clone, PartialEq)]
enum Does {
    Act(Action),
    Wait(Duration),
}

/// Something that only the loop of the service can do.
#[derive(Debug)]
pub struct Ask {
    pub component: ComponentId,
    pub action: Action,
    pub phone: Option<ConnectionId>,
    pub answer: Answer<()>,
}

/// What the steps mean, without those that are not set up yet.
pub fn stages(steps: &[Step]) -> Vec<Stage> {
    let meant = |step: &Step| match step {
        Step::Wait { tenths } => Some(Does::Wait(Duration::from_millis(u64::from(*tenths) * 100))),
        Step::Page { page } => page.map(|page| Does::Act(Action::Turn(page))),
        step => {
            let alone = Component {
                id: ComponentId(0),
                kind: step.as_kind()?,
                style: Style::default(),
                hold: Vec::new(),
            };
            meaning(&alone, Gesture::Tap).map(Does::Act)
        }
    };
    (1..)
        .zip(steps)
        .filter_map(|(number, step)| {
            let does = meant(step)?;
            Some(Stage { number, does })
        })
        .collect()
}

/// Whoever pressed, and what the steps need.
#[derive(Debug)]
pub struct Runner {
    pub component: ComponentId,
    /// Nothing if it was pressed on the computer.
    pub phone: Option<ConnectionId>,
    pub keyboard: Keyboard,
    pub locked: watch::Receiver<bool>,
    pub asks: mpsc::Sender<Ask>,
}

impl Runner {
    /// Stops at the first step that fails, also because the screen was locked meanwhile.
    pub async fn run(self, stages: Vec<Stage>) -> Result<(), String> {
        for Stage { number, does } in stages {
            let done = if *self.locked.borrow() {
                Err(LOCKED.to_owned())
            } else {
                self.go(does).await
            };
            done.map_err(|error| format!("step {number} failed: {error}"))?;
        }
        Ok(())
    }

    async fn go(&self, does: Does) -> Result<(), String> {
        match does {
            Does::Wait(time) => {
                sleep(time).await;
                Ok(())
            }
            // One that takes longer goes on by itself.
            Does::Act(Action::Start(program)) => {
                let ended = timeout(WATCHED, started(program, &self.keyboard)).await;
                ended.unwrap_or(Ok(()))
            }
            Does::Act(action) => {
                let (answer, answered) = oneshot::channel();
                let ask = Ask {
                    component: self.component,
                    action,
                    phone: self.phone,
                    answer,
                };
                self.asks.send(ask).await.map_err(|_| QUITTING)?;
                answered.await.map_err(|_| QUITTING)?
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use temoto_deck::{PageId, Shell, Shortcut};
    use temoto_system::audio::{Change, Source};

    use super::*;

    #[test]
    fn unfinished_steps_are_left_out_and_the_others_keep_their_number() {
        let steps = [
            Step::Shortcut(Shortcut::default()),
            Step::Page { page: None },
            Step::Mute,
            Step::Wait { tenths: 5 },
            Step::Page {
                page: Some(PageId(7)),
            },
        ];
        let expected = [
            (3, Does::Act(Action::Sound(Change::Toggle(Source::Output)))),
            (4, Does::Wait(Duration::from_millis(500))),
            (5, Does::Act(Action::Turn(PageId(7)))),
        ];
        let expected = expected.map(|(number, does)| Stage { number, does });
        assert_eq!(stages(&steps), expected);
    }

    #[test]
    fn every_step_that_is_set_up_does_something() {
        let steps = [
            Step::App { id: "calc".into() },
            Step::Command {
                script: "true".into(),
                shell: Shell::Own,
            },
            Step::Website {
                url: "example.com".into(),
            },
            Step::Text {
                text: "a".into(),
                enter: false,
            },
            Step::Microphone,
            Step::PlayPause,
        ];
        assert_eq!(stages(&steps).len(), steps.len());
    }
}
