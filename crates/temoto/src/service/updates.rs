//! Looks for a new release once a day, tells the user once, and remembers what they skip.

use std::time::{Duration, SystemTime};

use temoto_update::{UpdateError, Version, is_due};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, interval_at};

use super::countdowns::Alert;
use super::request::{Answer, UpdateStatus};
use crate::storage::{KeptUpdates, Storage};

/// After the login, the network may take a while.
const FIRST: Duration = Duration::from_secs(60);
/// How often to see whether a day has passed, and to try again without a network.
const GLANCE: Duration = Duration::from_secs(60 * 60);

type Found = Result<Option<Version>, UpdateError>;

/// The part of the service that knows about releases.
#[derive(Debug)]
pub struct Updates {
    asked: mpsc::UnboundedSender<Ask>,
    status: watch::Receiver<UpdateStatus>,
}

#[derive(Debug)]
enum Ask {
    Look(Answer<Option<Version>>),
    Skip(Version, Answer<()>),
    LookDaily(bool, Answer<()>),
}

struct Worker<L> {
    storage: Storage,
    kept: KeptUpdates,
    alerts: mpsc::Sender<Alert>,
    status: watch::Sender<UpdateStatus>,
    look: L,
    looking: JoinSet<Found>,
    waiting: Vec<Answer<Option<Version>>>,
}

impl Updates {
    /// `look` asks for a release that is newer than this one.
    pub fn start<L, F>(storage: Storage, alerts: mpsc::Sender<Alert>, look: L) -> Self
    where
        L: Fn() -> F + Send + 'static,
        F: Future<Output = Found> + Send + 'static,
    {
        let kept = storage.updates().until(&temoto_update::current());
        let (status, told) = watch::channel(kept.status());
        let (asked, asks) = mpsc::unbounded_channel();
        let worker = Worker {
            storage,
            kept,
            alerts,
            status,
            look,
            looking: JoinSet::new(),
            waiting: Vec::new(),
        };
        tokio::spawn(worker.run(asks));
        Self {
            asked,
            status: told,
        }
    }

    pub fn status(&self) -> watch::Receiver<UpdateStatus> {
        self.status.clone()
    }

    pub fn look(&self, answer: Answer<Option<Version>>) {
        self.ask(Ask::Look(answer));
    }

    pub fn skip(&self, version: Version, answer: Answer<()>) {
        self.ask(Ask::Skip(version, answer));
    }

    pub fn look_daily(&self, on: bool, answer: Answer<()>) {
        self.ask(Ask::LookDaily(on, answer));
    }

    /// If the worker is gone, so is the answer, which whoever asked notices.
    fn ask(&self, ask: Ask) {
        let _ = self.asked.send(ask);
    }
}

impl KeptUpdates {
    /// Without a release that is installed meanwhile.
    fn until(self, current: &Version) -> Self {
        Self {
            found: self.found.filter(|found| found > current),
            ..self
        }
    }

    fn status(&self) -> UpdateStatus {
        UpdateStatus {
            looks_daily: !self.is_off,
            found: self
                .found
                .clone()
                .filter(|found| self.skipped.as_ref() != Some(found)),
        }
    }

    /// With what GitHub said. Who asks for it also wants to see what they skipped.
    fn looked(self, found: Option<Version>, now: SystemTime, is_asked: bool) -> Self {
        Self {
            looked: Some(now),
            skipped: self.skipped.filter(|_| !is_asked),
            told: if is_asked { found.clone() } else { self.told },
            found,
            is_off: self.is_off,
        }
    }

    /// A release that the user has not heard of.
    fn news(&self) -> Option<Version> {
        let told = self.told.as_ref();
        self.status().found.filter(|found| told != Some(found))
    }
}

impl<L, F> Worker<L>
where
    L: Fn() -> F,
    F: Future<Output = Found> + Send + 'static,
{
    async fn run(mut self, mut asks: mpsc::UnboundedReceiver<Ask>) {
        let mut glance = interval_at(Instant::now() + FIRST, GLANCE);
        glance.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                ask = asks.recv() => match ask {
                    Some(ask) => self.answer(ask),
                    None => return,
                },
                _ = glance.tick() => {
                    if !self.kept.is_off && is_due(self.kept.looked, SystemTime::now()) {
                        self.start_looking();
                    }
                }
                Some(looked) = self.looking.join_next() => {
                    self.looked(looked.unwrap_or(Err(UpdateError::Interrupted)));
                }
            }
        }
    }

    fn start_looking(&mut self) {
        if self.looking.is_empty() {
            self.looking.spawn((self.look)());
        }
    }

    fn answer(&mut self, ask: Ask) {
        match ask {
            Ask::Look(answer) => {
                self.waiting.push(answer);
                self.start_looking();
            }
            Ask::Skip(version, answer) => {
                let _ = answer.send(self.keep(KeptUpdates {
                    skipped: Some(version),
                    ..self.kept.clone()
                }));
            }
            Ask::LookDaily(on, answer) => {
                let _ = answer.send(self.keep(KeptUpdates {
                    is_off: !on,
                    ..self.kept.clone()
                }));
            }
        }
    }

    fn looked(&mut self, found: Found) {
        let waiting = std::mem::take(&mut self.waiting);
        let answer = match found {
            Ok(found) => {
                let is_asked = !waiting.is_empty();
                let now = SystemTime::now();
                let kept = self.kept.clone().looked(found.clone(), now, is_asked);
                self.remember(kept);
                self.tell();
                Ok(found)
            }
            Err(error) => {
                tracing::info!(%error, "cannot look for a new release");
                Err(error.to_string())
            }
        };
        for asked in waiting {
            let _ = asked.send(answer.clone());
        }
    }

    fn tell(&mut self) {
        let Some(news) = self.kept.news() else {
            return;
        };
        let alert = Alert {
            title: format!("Temoto {news} is out"),
            text: "Open Temoto to update.".to_owned(),
            notify: true,
            sound: false,
        };
        if self.alerts.try_send(alert).is_ok() {
            self.remember(KeptUpdates {
                told: Some(news),
                ..self.kept.clone()
            });
        }
    }

    fn remember(&mut self, kept: KeptUpdates) {
        if let Err(error) = self.keep(kept) {
            tracing::warn!(%error, "what is known about releases is not kept");
        }
    }

    fn keep(&mut self, kept: KeptUpdates) -> Result<(), String> {
        self.kept = kept;
        self.status.send_replace(self.kept.status());
        self.storage
            .save_updates(&self.kept)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::oneshot;
    use tokio::time::{sleep, timeout};

    use super::*;

    const NEW: Version = Version::new(900, 0, 0);
    const NEWER: Version = Version::new(900, 1, 0);

    struct Setup {
        updates: Updates,
        alerts: mpsc::Receiver<Alert>,
        looks: Arc<AtomicUsize>,
    }

    fn start(storage: &Storage, found: Found) -> Setup {
        let (alerts, told) = mpsc::channel(4);
        let looks = Arc::new(AtomicUsize::new(0));
        let updates = Updates::start(storage.clone(), alerts, {
            let looks = looks.clone();
            move || {
                looks.fetch_add(1, Ordering::Relaxed);
                std::future::ready(found.clone())
            }
        });
        Setup {
            updates,
            alerts: told,
            looks,
        }
    }

    async fn ask<T>(question: impl FnOnce(Answer<T>)) -> Result<T, String> {
        let (answer, answered) = oneshot::channel();
        question(answer);
        answered.await.unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn a_release_is_told_once() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        let mut first = start(&storage, Ok(Some(NEW)));
        assert_eq!(first.updates.status().borrow().found, None);
        let alert = first.alerts.recv().await.unwrap();
        assert_eq!(alert.title, "Temoto 900.0.0 is out");
        assert_eq!(first.updates.status().borrow().found, Some(NEW));
        sleep(GLANCE * 5).await;
        assert_eq!(first.looks.load(Ordering::Relaxed), 1, "once a day");
        drop(first);

        let mut again = start(&storage, Ok(Some(NEW)));
        assert_eq!(again.updates.status().borrow().found, Some(NEW));
        let kept = KeptUpdates {
            looked: None,
            ..storage.updates()
        };
        storage.save_updates(&kept).unwrap();
        let mut due = start(&storage, Ok(Some(NEW)));
        sleep(GLANCE * 2).await;
        assert_eq!(due.looks.load(Ordering::Relaxed), 1);
        assert!(due.alerts.try_recv().is_err() && again.alerts.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_skipped_release_is_quiet_until_asked_for() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        let mut setup = start(&storage, Ok(Some(NEW)));
        setup.alerts.recv().await.unwrap();
        ask(|answer| setup.updates.skip(NEW, answer)).await.unwrap();
        assert_eq!(setup.updates.status().borrow().found, None);
        let found = ask(|answer| setup.updates.look(answer)).await;
        assert_eq!(found, Ok(Some(NEW)));
        assert_eq!(setup.updates.status().borrow().found, Some(NEW));
        assert!(setup.alerts.try_recv().is_err(), "the window tells it");

        let skips = KeptUpdates {
            skipped: Some(NEW),
            looked: None,
            ..storage.updates()
        };
        storage.save_updates(&skips).unwrap();
        let mut newer = start(&storage, Ok(Some(NEWER)));
        let alert = newer.alerts.recv().await.unwrap();
        assert_eq!(alert.title, "Temoto 900.1.0 is out");
    }

    #[tokio::test(start_paused = true)]
    async fn it_only_looks_by_itself_when_it_may() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        let mut setup = start(&storage, Ok(Some(NEW)));
        ask(|answer| setup.updates.look_daily(false, answer))
            .await
            .unwrap();
        assert!(!setup.updates.status().borrow().looks_daily);
        let quiet = timeout(GLANCE * 48, setup.alerts.recv()).await;
        assert!(quiet.is_err());
        assert_eq!(setup.looks.load(Ordering::Relaxed), 0);
        let found = ask(|answer| setup.updates.look(answer)).await;
        assert_eq!(found, Ok(Some(NEW)));
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_network_it_tries_again() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        let setup = start(&storage, Err(UpdateError::Interrupted));
        let failed = ask(|answer| setup.updates.look(answer)).await;
        assert_eq!(failed, Err(UpdateError::Interrupted.to_string()));
        sleep(GLANCE * 3).await;
        assert_eq!(setup.looks.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn an_installed_release_is_no_news() {
        let kept = KeptUpdates {
            found: Some(NEW),
            ..KeptUpdates::default()
        };
        assert_eq!(kept.clone().until(&NEW).found, None);
        assert_eq!(kept.until(&Version::new(1, 0, 0)).found, Some(NEW));
    }
}
