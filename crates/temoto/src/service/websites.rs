//! Fetches the icons of the websites in the deck, and again now and then.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use temoto_deck::{Deck, Kind, Website};
use temoto_system::favicon::FaviconError;
use tokio::sync::watch;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{Instant, sleep_until};

use crate::website_icons::WebsiteIcons;

/// Lets the user finish typing an address.
const SETTLED: Duration = Duration::from_secs(2);
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Doubles with every failure.
const AGAIN: Duration = Duration::from_secs(60);
const AGAIN_AT_MOST: Duration = Duration::from_secs(24 * 60 * 60);

type Loaded = Result<Vec<u8>, FaviconError>;

/// The part of the service that asks websites for their icons.
#[derive(Debug)]
pub struct Websites {
    wanted: watch::Sender<BTreeSet<String>>,
    changes: watch::Receiver<u64>,
}

struct Worker<L> {
    icons: WebsiteIcons,
    load: L,
    loading: JoinSet<(String, Loaded)>,
    /// By origin.
    sites: HashMap<String, Site>,
    changes: watch::Sender<u64>,
}

struct Site {
    /// Nothing while its icon is loading.
    due: Option<Instant>,
    failures: u32,
    loading: Option<AbortHandle>,
}

impl Websites {
    /// `load` gets the icon of the website at an origin.
    pub fn start<L, F>(icons: WebsiteIcons, load: L) -> Self
    where
        L: Fn(String) -> F + Send + 'static,
        F: Future<Output = Loaded> + Send + 'static,
    {
        let (wanted, wants) = watch::channel(BTreeSet::new());
        let (changed, changes) = watch::channel(0);
        let worker = Worker {
            icons,
            load,
            loading: JoinSet::new(),
            sites: HashMap::new(),
            changes: changed,
        };
        tokio::spawn(worker.run(wants));
        Self { wanted, changes }
    }

    /// Takes care of the websites that the user did not choose an icon for.
    pub fn follow(&self, deck: &Deck) {
        let components = deck.library.iter();
        let origins = components.filter_map(|component| match &component.kind {
            Kind::Website { url } if component.style.icon.is_none() => {
                Some(Website::read(url)?.origin)
            }
            _ => None,
        });
        self.wanted.send_replace(origins.collect());
    }

    /// Counts the icons that are new or different.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.clone()
    }
}

impl<L, F> Worker<L>
where
    L: Fn(String) -> F,
    F: Future<Output = Loaded> + Send + 'static,
{
    async fn run(mut self, mut wants: watch::Receiver<BTreeSet<String>>) {
        loop {
            let next = self.sites.values().filter_map(|site| site.due).min();
            tokio::select! {
                changed = wants.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    let wanted = wants.borrow_and_update().clone();
                    self.follow(wanted);
                }
                Some(loaded) = self.loading.join_next() => match loaded {
                    Ok((origin, loaded)) => self.finish(&origin, loaded),
                    Err(error) if error.is_cancelled() => {}
                    Err(error) => tracing::error!(%error, "loading an icon failed"),
                },
                () = sleep_until(next.unwrap_or_else(Instant::now)), if next.is_some() => {
                    self.load_due();
                }
            }
        }
    }

    fn follow(&mut self, wanted: BTreeSet<String>) {
        self.sites.retain(|origin, site| {
            let is_wanted = wanted.contains(origin);
            if !is_wanted && let Some(loading) = &site.loading {
                loading.abort();
            }
            is_wanted
        });
        for origin in wanted {
            let icons = &self.icons;
            self.sites.entry(origin).or_insert_with_key(|origin| {
                let left = icons.age(origin).map(|age| KEPT.saturating_sub(age));
                Site {
                    due: Some(Instant::now() + left.unwrap_or_default().max(SETTLED)),
                    failures: 0,
                    loading: None,
                }
            });
        }
    }

    fn load_due(&mut self) {
        let now = Instant::now();
        for (origin, site) in &mut self.sites {
            if site.due.take_if(|due| *due <= now).is_some() {
                let (origin, icon) = (origin.clone(), (self.load)(origin.clone()));
                let loading = async move { (origin, icon.await) };
                site.loading = Some(self.loading.spawn(loading));
            }
        }
    }

    fn finish(&mut self, origin: &str, loaded: Loaded) {
        let Some(site) = self.sites.get_mut(origin) else {
            return;
        };
        let saved = loaded.map_err(|error| error.to_string()).and_then(|png| {
            let is_new = self.icons.read(origin).as_ref() != Some(&png);
            let saved = self.icons.save(origin, &png);
            saved.map(|()| is_new).map_err(|error| error.to_string())
        });
        let wait = match saved {
            Ok(is_new) => {
                site.failures = 0;
                if is_new {
                    self.changes.send_modify(|changes| *changes += 1);
                }
                KEPT
            }
            Err(error) => {
                tracing::info!(origin, error, "no icon of the website");
                let wait = AGAIN.saturating_mul(2_u32.saturating_pow(site.failures));
                site.failures += 1;
                wait.min(AGAIN_AT_MOST)
            }
        };
        site.due = Some(Instant::now() + wait);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use temoto_deck::{Grid, IconSource, Orientation, Style};
    use tokio::time::sleep;

    use super::*;

    const HOUR: Duration = Duration::from_secs(60 * 60);

    fn deck(sites: &[(&str, bool)]) -> Deck {
        let grid = Grid::new(4, 6).unwrap();
        let (deck, _) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        sites.iter().fold(deck, |deck, (url, has_icon)| {
            let style = Style {
                icon: has_icon.then(|| IconSource::Library("play".into())),
                ..Style::default()
            };
            let url = (*url).to_owned();
            deck.add_component(Kind::Website { url }, style).unwrap().0
        })
    }

    /// Websites whose icon is what `answer` says, and the origins that were asked.
    fn websites(
        folder: &Path,
        answer: impl Fn(&str) -> Option<&'static [u8]> + Send + 'static,
    ) -> (Websites, Arc<Mutex<Vec<String>>>) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let asking = asked.clone();
        let load = move |origin: String| {
            let icon = answer(&origin).map(<[u8]>::to_vec);
            asking.lock().unwrap().push(origin);
            async move { icon.ok_or(FaviconError::Missing) }
        };
        let icons = WebsiteIcons::at(folder.to_owned());
        (Websites::start(icons, load), asked)
    }

    #[tokio::test(start_paused = true)]
    async fn an_address_is_only_asked_once_it_is_typed() {
        let folder = tempfile::tempdir().unwrap();
        let (websites, asked) = websites(folder.path(), |_| Some(b"icon"));
        for url in ["a", "a.i", "a.io/private?token=1"] {
            websites.follow(&deck(&[(url, false), ("own.io", true), ("", false)]));
            sleep(SETTLED / 2).await;
        }
        assert!(asked.lock().unwrap().is_empty());
        sleep(SETTLED).await;
        assert_eq!(*asked.lock().unwrap(), ["https://a.io"]);
        assert_eq!(*websites.changes().borrow(), 1);
        let icons = WebsiteIcons::at(folder.path().to_owned());
        assert_eq!(icons.read("https://a.io").as_deref(), Some(&b"icon"[..]));

        sleep(KEPT + HOUR).await;
        assert_eq!(asked.lock().unwrap().len(), 2, "it is asked again");
        assert_eq!(*websites.changes().borrow(), 1, "but the icon is the same");
    }

    #[tokio::test(start_paused = true)]
    async fn a_kept_icon_is_not_fetched_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let icons = WebsiteIcons::at(folder.path().to_owned());
        icons.save("https://a.io", b"icon").unwrap();
        let (websites, asked) = websites(folder.path(), |_| Some(b"icon"));
        websites.follow(&deck(&[("a.io", false)]));
        sleep(HOUR).await;
        assert!(asked.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_website_without_an_icon_is_asked_less_and_less() {
        let folder = tempfile::tempdir().unwrap();
        let (websites, asked) = websites(folder.path(), |_| None);
        websites.follow(&deck(&[("a.io", false)]));
        sleep(HOUR).await;
        let first_hour = asked.lock().unwrap().len();
        assert_eq!(first_hour, 6);
        sleep(HOUR * 24 * 30).await;
        let month = asked.lock().unwrap().len();
        assert!((30..45).contains(&month), "{month}");
        assert_eq!(*websites.changes().borrow(), 0);
        websites.follow(&deck(&[]));
        sleep(HOUR * 24 * 30).await;
        assert_eq!(asked.lock().unwrap().len(), month);
    }

    #[tokio::test(start_paused = true)]
    async fn a_website_that_is_gone_from_the_deck_is_not_asked_any_more() {
        let folder = tempfile::tempdir().unwrap();
        let icons = WebsiteIcons::at(folder.path().to_owned());
        let websites = Websites::start(icons, |_| async {
            sleep(HOUR).await;
            Ok(b"icon".to_vec())
        });
        websites.follow(&deck(&[("a.io", false)]));
        sleep(SETTLED * 2).await;
        websites.follow(&deck(&[("a.io", true)]));
        sleep(HOUR * 2).await;
        assert_eq!(*websites.changes().borrow(), 0);
    }
}
