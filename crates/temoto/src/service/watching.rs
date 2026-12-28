//! Runs the commands whose outcome is on some phone's screen, again and again.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use temoto_deck::{ComponentId, Kind, Shell};
use temoto_system::launch::{Found, look};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep_until};

const AT_MOST_EVERY: Duration = Duration::from_secs(1);

/// What to run, and how often.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watch {
    script: String,
    shell: Shell,
    every: Duration,
}

impl Watch {
    pub fn of(kind: &Kind) -> Option<Self> {
        let Kind::Command {
            shell,
            status: Some(status),
            ..
        } = kind
        else {
            return None;
        };
        (!status.script.trim().is_empty()).then(|| Self {
            script: status.script.clone(),
            shell: *shell,
            every: Duration::from_secs(status.every.into()).max(AT_MOST_EVERY),
        })
    }
}

#[derive(Debug, Default)]
pub struct Watching {
    wanted: HashMap<ComponentId, Watch>,
    due: HashMap<ComponentId, Instant>,
    running: HashSet<ComponentId>,
    work: JoinSet<(ComponentId, Watch, Option<Found>)>,
}

impl Watching {
    /// Runs what is new at once, and what is left out not again.
    pub fn want(&mut self, wanted: HashMap<ComponentId, Watch>) {
        if wanted == self.wanted {
            return;
        }
        self.due.retain(|id, _| wanted.contains_key(id));
        for (id, watch) in &wanted {
            if self.wanted.get(id) != Some(watch) {
                self.due.insert(*id, Instant::now());
            }
        }
        self.wanted = wanted;
    }

    /// Runs it now, as something may have changed.
    pub fn again(&mut self, id: ComponentId) {
        if self.wanted.contains_key(&id) {
            self.due.insert(id, Instant::now());
        }
    }

    /// The next outcome, or nothing if there was none in time. Waits forever while nothing is
    /// wanted.
    pub async fn next(&mut self) -> (ComponentId, Option<Found>) {
        loop {
            self.start_due();
            let waiting = self.due.iter().filter(|(id, _)| !self.running.contains(id));
            let next = waiting.map(|(_, at)| *at).min();
            tokio::select! {
                Some(ended) = self.work.join_next() => match ended {
                    Ok((id, watch, found)) => {
                        self.running.remove(&id);
                        if self.wanted.get(&id) != Some(&watch) {
                            continue;
                        }
                        self.due.entry(id).or_insert_with(|| Instant::now() + watch.every);
                        return (id, found);
                    }
                    Err(error) => tracing::error!(%error, "a status command is no longer followed"),
                },
                () = until(next) => {}
            }
        }
    }

    fn start_due(&mut self) {
        let now = Instant::now();
        for (id, watch) in &self.wanted {
            let is_due = self.due.get(id).is_some_and(|at| *at <= now);
            if !is_due || !self.running.insert(*id) {
                continue;
            }
            self.due.remove(id);
            let (id, watch) = (*id, watch.clone());
            self.work.spawn(async move {
                let found = look(&watch.script, watch.shell).await;
                let found = found.unwrap_or_else(|error| {
                    tracing::warn!(?id, %error, "cannot run a status command");
                    None
                });
                (id, watch, found)
            });
        }
    }
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use tokio::time::timeout;

    use super::*;

    const ID: ComponentId = ComponentId(1);

    fn watch(script: &str) -> HashMap<ComponentId, Watch> {
        let watch = Watch {
            script: script.to_owned(),
            shell: Shell::Plain,
            every: Duration::from_secs(60),
        };
        [(ID, watch)].into()
    }

    async fn line(watching: &mut Watching) -> String {
        let next = timeout(Duration::from_secs(5), watching.next()).await;
        next.expect("in time").1.unwrap().line
    }

    async fn is_quiet(watching: &mut Watching) -> bool {
        let next = timeout(Duration::from_millis(300), watching.next());
        next.await.is_err()
    }

    #[tokio::test]
    async fn a_command_runs_while_it_is_wanted_and_after_a_press() {
        let mut watching = Watching::default();
        assert!(is_quiet(&mut watching).await);
        watching.want(watch("echo one"));
        assert_eq!(line(&mut watching).await, "one");
        assert!(is_quiet(&mut watching).await, "it waits for its next time");
        watching.want(watch("echo one"));
        assert!(is_quiet(&mut watching).await, "nothing is new");
        watching.again(ID);
        assert_eq!(line(&mut watching).await, "one");
        watching.want(HashMap::new());
        watching.again(ID);
        assert!(is_quiet(&mut watching).await, "nobody looks");
    }

    #[tokio::test]
    async fn what_an_earlier_command_found_does_not_count() {
        let mut watching = Watching::default();
        watching.want(watch("sleep 0.3; echo old"));
        assert!(
            timeout(Duration::from_millis(50), watching.next())
                .await
                .is_err()
        );
        watching.want(watch("echo new"));
        assert_eq!(line(&mut watching).await, "new");
    }

    #[tokio::test]
    async fn a_press_while_it_runs_makes_it_run_once_more() {
        let mut watching = Watching::default();
        watching.want(watch("sleep 0.2; echo seen"));
        let early = timeout(Duration::from_millis(50), watching.next()).await;
        assert!(early.is_err());
        watching.again(ID);
        assert_eq!(line(&mut watching).await, "seen");
        assert_eq!(line(&mut watching).await, "seen");
        assert!(is_quiet(&mut watching).await);
    }
}
