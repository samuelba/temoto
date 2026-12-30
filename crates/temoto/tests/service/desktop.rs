//! The service without a computer around it, and what a made-up phone says and hears.

use std::path::Path;
use std::time::Duration;

use temoto::service::countdowns::Alert;
use temoto::service::keyboard::Keyboard;
use temoto::service::request::{Request, Status};
use temoto::service::running::{Parts, run};
use temoto::service::updates::Updates;
use temoto::service::websites::Websites;
use temoto::storage::Storage;
use temoto_deck::{Area, ComponentId, Deck, Grid, Kind, Orientation, PageId, Shell, Style};
use temoto_link::hub::{Config, Event, Hub};
use temoto_link::identity::{Fingerprint, Identity};
use temoto_link::phone::{Greeting, TestPhone};
use temoto_protocol::{
    ActionStatus, ComponentState, FromDesktop, FromPhone, Gesture, Layout, Secret, State,
};
use temoto_system::audio::Audio;
use temoto_system::favicon::FaviconError;
use temoto_system::focused::Focused;
use temoto_system::media::Media;
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::portal::Bus;

/// What the website at example.com shows for itself.
pub const ICON: &[u8] = b"a picture";

pub struct Desktop {
    pub requests: mpsc::Sender<Request>,
    pub status: watch::Receiver<Status>,
    pub port: u16,
    pub fingerprint: Fingerprint,
    served: JoinHandle<()>,
    /// Holds back what phones do while it is closed.
    pub gate: watch::Sender<bool>,
    /// Tells the service what no hub without a cable would.
    pub events: mpsc::Sender<Event>,
    pub alerts: mpsc::Receiver<Alert>,
    pub locked: watch::Sender<bool>,
    pub focused: watch::Sender<Focused>,
}

impl Desktop {
    pub async fn start(folder: &Path, deck: Deck) -> Self {
        Self::start_without(folder, deck, None).await
    }

    pub async fn start_on(bus: &Bus, folder: &Path, deck: Deck) -> Self {
        Self::start_with(folder, deck, None, bus.address.clone()).await
    }

    /// `lost` is where a deck is that could not be read.
    pub async fn start_without(folder: &Path, deck: Deck, lost: Option<&str>) -> Self {
        let no_bus = format!("unix:path={}/no-bus", folder.display());
        Self::start_with(folder, deck, lost, no_bus).await
    }

    pub async fn start_with(folder: &Path, deck: Deck, lost: Option<&str>, bus: String) -> Self {
        let storage = Storage::at(folder);
        let identity = storage.identity().unwrap();
        let devices = storage.devices().unwrap();
        let fingerprint = identity.fingerprint();
        let (hub, mut heard) = Hub::start(Config {
            identity,
            name: "Test".into(),
            app: "0".into(),
            port: 0,
            announce: false,
            paired: devices.paired(),
            usb: [].into(),
        })
        .await
        .unwrap();
        let port = hub.port();
        let (gate, mut open) = watch::channel(true);
        let (pass, events) = mpsc::channel(8);
        let tell = pass.clone();
        tokio::spawn(async move {
            while let Some(event) = heard.recv().await {
                let is_open = open.wait_for(|open| *open).await.is_ok();
                if !is_open || pass.send(event).await.is_err() {
                    return;
                }
            }
        });
        let (requests, asked) = mpsc::channel(8);
        let (changes, status) = watch::channel(Status::default());
        let (alert, alerts) = mpsc::channel(8);
        let (locked, is_locked) = watch::channel(false);
        let (focused, in_front) = watch::channel(Focused::Unknown);
        let updates = Updates::start(storage.clone(), alert.clone(), || async { Ok(None) });
        let websites = Websites::start(storage.website_icons(), |origin| async move {
            (origin == "https://example.com")
                .then(|| ICON.to_vec())
                .ok_or(FaviconError::Missing)
        });
        let connect = async move {
            let builder = zbus::connection::Builder::address(bus.as_str());
            builder.build().await
        };
        let keyboard = Keyboard::start(connect, storage.clone(), is_locked.clone());
        let parts = Parts {
            storage,
            deck,
            deck_lost: lost.map(str::to_owned),
            devices,
            hub,
            events,
            audio: Audio::at(folder.join("no-sound")),
            media: Media::at(format!("unix:path={}/no-bus", folder.display())),
            locked: is_locked,
            focused: in_front,
            requests: asked,
            changes,
            alerts: alert,
            updates,
            websites,
            keyboard,
        };
        let served = tokio::spawn(run(parts, std::future::pending()));
        Self {
            requests,
            status,
            port,
            fingerprint,
            served,
            gate,
            events: tell,
            alerts,
            locked,
            focused,
        }
    }

    pub async fn ask<T>(
        &self,
        request: impl FnOnce(oneshot::Sender<Result<T, String>>) -> Request,
    ) -> Result<T, String> {
        let (answer, answered) = oneshot::channel();
        self.requests.send(request(answer)).await.unwrap();
        answered.await.unwrap()
    }

    pub async fn until(&mut self, right: impl Fn(&Status) -> bool) {
        timeout(
            Duration::from_secs(5),
            self.status.wait_for(|now| right(now)),
        )
        .await
        .expect("in time")
        .unwrap();
    }

    pub async fn quit(self) {
        self.requests.send(Request::Quit).await.unwrap();
        timeout(Duration::from_secs(5), self.served)
            .await
            .expect("in time")
            .unwrap();
    }
}

pub async fn connect(desktop: &Desktop, identity: &Identity) -> (TestPhone<TcpStream>, Greeting) {
    connect_with(desktop, identity, &[]).await
}

pub async fn connect_with(
    desktop: &Desktop,
    identity: &Identity,
    knows: &[&str],
) -> (TestPhone<TcpStream>, Greeting) {
    let stream = TcpStream::connect(("127.0.0.1", desktop.port))
        .await
        .unwrap();
    let mut phone = TestPhone::connect(stream, identity, Some(desktop.fingerprint))
        .await
        .unwrap();
    phone.knows = knows.iter().map(|name| (*name).to_owned()).collect();
    let greeting = phone.greet().await.unwrap();
    (phone, greeting)
}

pub async fn pair(desktop: &Desktop, identity: &Identity) -> TestPhone<TcpStream> {
    let uri = desktop.ask(Request::OpenPairing).await.unwrap();
    let secret = uri
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("secret="))
        .unwrap();
    let (mut phone, greeting) = connect(desktop, identity).await;
    assert_eq!(greeting, Greeting::PairFirst);
    let secret = Secret(secret.parse().unwrap());
    phone.pair_with_secret(secret).await.unwrap();
    phone
}

pub async fn hear(phone: &mut TestPhone<TcpStream>) -> FromDesktop {
    loop {
        let heard = timeout(Duration::from_secs(5), phone.hear())
            .await
            .expect("in time")
            .unwrap();
        if heard != FromDesktop::Alive {
            return heard;
        }
    }
}

pub async fn layout(phone: &mut TestPhone<TcpStream>) -> Layout {
    loop {
        if let FromDesktop::Layout(layout) = hear(phone).await {
            return layout;
        }
    }
}

pub async fn state(phone: &mut TestPhone<TcpStream>, id: ComponentId) -> State {
    loop {
        if let FromDesktop::States { states, .. } = hear(phone).await
            && let Some(ComponentState { state, .. }) =
                states.into_iter().find(|state| state.component == id.0)
        {
            return state;
        }
    }
}

/// The page that the computer turns the phone to next.
pub async fn turned(phone: &mut TestPhone<TcpStream>) -> PageId {
    loop {
        if let FromDesktop::States {
            page: Some(page), ..
        } = hear(phone).await
        {
            return PageId(page);
        }
    }
}

pub async fn locked(phone: &mut TestPhone<TcpStream>) -> bool {
    loop {
        if let FromDesktop::States {
            locked: Some(locked),
            ..
        } = hear(phone).await
        {
            return locked;
        }
    }
}

pub fn tap(id: ComponentId) -> FromPhone {
    FromPhone::Touched {
        component: id.0,
        gesture: Gesture::Tap,
    }
}

pub fn empty() -> Deck {
    let grid = Grid::new(4, 6).unwrap();
    Deck::new("Phone", grid, Orientation::Portrait).unwrap().0
}

pub fn add(deck: &Deck, kind: Kind, column: u8) -> (Deck, ComponentId) {
    let (deck, id) = deck.add_component(kind, Style::default()).unwrap();
    let profile = &deck.profiles[0];
    let area = Area::new(column, 0, 1, 1);
    let deck = deck
        .place(profile.id, profile.pages[0].id, id, area)
        .unwrap();
    (deck, id)
}

pub fn command(script: String) -> Kind {
    Kind::Command {
        script,
        confirm: false,
        shell: Shell::Plain,
        status: None,
    }
}

pub fn done(status: ActionStatus) -> State {
    State::Action {
        status,
        on: None,
        text: None,
    }
}
