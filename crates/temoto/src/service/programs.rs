//! The programs that components start, and how they went.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use temoto_deck::ComponentId;
use temoto_protocol::ActionStatus;
use temoto_system::{apps, launch};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use super::keyboard::Keyboard;
use super::request::Answer;
use super::touch::Program;

/// How long a phone shows how a program went.
const SHOWN: Duration = Duration::from_secs(2);
/// A command that takes longer goes on by itself, and can be started again.
const WATCHED: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub struct Programs {
    keyboard: Keyboard,
    statuses: HashMap<ComponentId, ActionStatus>,
    /// Why they failed when they were last started. Phones are not told.
    failures: BTreeMap<ComponentId, String>,
    /// Tells the runs of a program apart.
    runs: HashMap<ComponentId, u64>,
    run: u64,
    work: JoinSet<Ended>,
}

#[derive(Debug)]
pub struct Ended {
    component: ComponentId,
    run: u64,
    outcome: Outcome,
}

#[derive(Debug)]
enum Outcome {
    Done,
    Failed(String),
    /// There is nothing more to show.
    GoesOn,
}

impl Programs {
    pub fn new(keyboard: Keyboard) -> Self {
        Self {
            keyboard,
            statuses: HashMap::new(),
            failures: BTreeMap::new(),
            runs: HashMap::new(),
            run: 0,
            work: JoinSet::new(),
        }
    }

    pub fn statuses(&self) -> &HashMap<ComponentId, ActionStatus> {
        &self.statuses
    }

    pub fn failures(&self) -> &BTreeMap<ComponentId, String> {
        &self.failures
    }

    /// Nothing while the component still runs.
    fn new_run(&mut self, component: ComponentId) -> Option<u64> {
        if self.statuses.get(&component) == Some(&ActionStatus::Running) {
            return None;
        }
        self.run += 1;
        self.runs.insert(component, self.run);
        Some(self.run)
    }

    /// Shows that nothing was started.
    pub fn refuse(&mut self, component: ComponentId) {
        if let Some(run) = self.new_run(component) {
            self.show(component, run, ActionStatus::Failed);
        }
    }

    pub fn start(&mut self, component: ComponentId, program: Program, answer: Option<Answer<()>>) {
        let tell = move |result| {
            if let Some(answer) = answer {
                // Whoever asked may have given up waiting.
                let _ = answer.send(result);
            }
        };
        let Some(run) = self.new_run(component) else {
            tell(Err("it still runs".to_owned()));
            return;
        };
        self.failures.remove(&component);
        self.statuses.insert(component, ActionStatus::Running);
        let keyboard = self.keyboard.clone();
        self.work.spawn(async move {
            let started = async {
                let started = match program {
                    Program::App(id) => apps::start(&id).await,
                    Program::Command(script, shell) => launch::run(&script, shell).await,
                    Program::Website(address) => launch::browse(&address).await,
                    Program::Keys(strokes) => return keyboard.press(strokes).await,
                };
                started.map_err(|error| error.to_string())
            };
            let outcome = match timeout(WATCHED, started).await {
                Ok(Ok(())) => Outcome::Done,
                Ok(Err(error)) => Outcome::Failed(error),
                Err(_) => Outcome::GoesOn,
            };
            tell(match &outcome {
                Outcome::Failed(error) => Err(error.clone()),
                Outcome::Done | Outcome::GoesOn => Ok(()),
            });
            Ended {
                component,
                run,
                outcome,
            }
        });
    }

    /// The next one that ended or is no longer shown. Only waits while there are any.
    pub async fn next(&mut self) -> Option<Ended> {
        match self.work.join_next().await? {
            Ok(ended) => Some(ended),
            Err(error) => {
                tracing::error!(%error, "a program is no longer followed");
                None
            }
        }
    }

    /// Gives the component whose program did its work, as things may be different now.
    pub fn finish(&mut self, ended: Ended) -> Option<ComponentId> {
        let Ended {
            component,
            run,
            outcome,
        } = ended;
        if self.runs.get(&component) != Some(&run) {
            return None;
        }
        match outcome {
            Outcome::GoesOn => {
                self.runs.remove(&component);
                self.statuses.remove(&component);
                return None;
            }
            Outcome::Done => self.show(component, run, ActionStatus::Done),
            Outcome::Failed(error) => {
                // The rest may hold what the user does not want in the log.
                let reason = error.lines().next().unwrap_or_default();
                tracing::warn!(?component, reason, "a program failed");
                self.failures.insert(component, error);
                self.show(component, run, ActionStatus::Failed);
            }
        }
        Some(component)
    }

    fn show(&mut self, component: ComponentId, run: u64, status: ActionStatus) {
        self.statuses.insert(component, status);
        self.work.spawn(async move {
            sleep(SHOWN).await;
            Ended {
                component,
                run,
                outcome: Outcome::GoesOn,
            }
        });
    }

    /// Why something failed no longer matters once it would do something else.
    pub fn forget_changed(&mut self, is_same: impl Fn(ComponentId) -> bool) {
        self.failures.retain(|id, _| is_same(*id));
    }
}
