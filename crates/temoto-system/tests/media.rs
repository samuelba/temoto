//! Follows a player made up here, on a message bus of its own.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use temoto_system::media::{Button, Media, Players};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;
use zbus::{Connection, ObjectPath, Variant, interface};

struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    fn start() -> Self {
        Self::run(&[])
    }

    fn at(address: &str) -> Self {
        Self::run(&[&format!("--address={address}")])
    }

    fn run(options: &[&str]) -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .args(options)
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is installed");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
        }
    }

    async fn connect(&self) -> Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

struct FakePlayer {
    title: String,
    playing: bool,
    /// In microseconds.
    position: i64,
    pressed: mpsc::UnboundedSender<&'static str>,
}

#[expect(clippy::unused_self, reason = "properties need it")]
#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl FakePlayer {
    fn next(&self) {
        self.pressed.send("next").unwrap();
    }

    fn previous(&self) {
        self.pressed.send("previous").unwrap();
    }

    fn play_pause(&self) {
        self.pressed.send("play_pause").unwrap();
    }

    #[expect(clippy::needless_pass_by_value, reason = "the interface asks for it")]
    fn set_position(&mut self, track: ObjectPath<'_>, position: i64) {
        assert_eq!(track.as_str(), "/track/1");
        self.position = position;
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        self.position
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn playback_status(&self) -> &'static str {
        if self.playing { "Playing" } else { "Paused" }
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<&'static str, Variant<'static>> {
        HashMap::from([
            ("xesam:title", self.title.clone().into()),
            ("xesam:artist", vec!["One", "Two"].into()),
            ("mpris:artUrl", "file:///cover.png".into()),
            ("mpris:length", 200_000_000_i64.into()),
            (
                "mpris:trackid",
                ObjectPath::from_static_str_unchecked("/track/1").into(),
            ),
        ])
    }
}

const PATH: &str = "/org/mpris/MediaPlayer2";

async fn play(
    bus: &Bus,
    name: &str,
    title: &str,
    playing: bool,
) -> (Connection, mpsc::UnboundedReceiver<&'static str>) {
    let (pressed, presses) = mpsc::unbounded_channel();
    let player = FakePlayer {
        title: title.into(),
        playing,
        position: 0,
        pressed,
    };
    let connection = bus.connect().await;
    connection.object_server().at(PATH, player).await.unwrap();
    let name = format!("org.mpris.MediaPlayer2.{name}");
    connection.request_name(name).await.unwrap();
    (connection, presses)
}

async fn until(players: &mut watch::Receiver<Players>, right: impl Fn(&Players) -> bool) {
    timeout(Duration::from_secs(5), players.wait_for(|now| right(now)))
        .await
        .expect("in time")
        .unwrap();
}

fn title(players: &Players, wanted: Option<&str>) -> Option<String> {
    players
        .pick(wanted)
        .map(|player| player.track.title.clone())
}

#[tokio::test]
async fn players_are_followed_and_controlled() {
    let bus = Bus::start();
    let (first, mut first_presses) = play(&bus, "first", "A", true).await;
    let media = Media::at(bus.address.clone());
    let mut players = media.players();
    until(&mut players, |now| title(now, None).as_deref() == Some("A")).await;
    let track = players.borrow().pick(None).unwrap().track.clone();
    assert_eq!(track.artist, "One, Two");
    assert_eq!(track.art.as_deref(), Some("file:///cover.png"));
    assert!(track.playing && track.can_next && !track.can_previous);

    let (second, mut second_presses) = play(&bus, "second.instance1", "B", true).await;
    until(&mut players, |now| title(now, None).as_deref() == Some("B")).await;
    media.press(None, Button::Next);
    assert_eq!(second_presses.recv().await, Some("next"));
    media.press(Some("first".into()), Button::PlayPause);
    assert_eq!(first_presses.recv().await, Some("play_pause"));

    let player = first
        .object_server()
        .interface::<_, FakePlayer>(PATH)
        .await
        .unwrap();
    player.get_mut().await.title = "C".into();
    let now = player.get().await;
    now.metadata_changed(player.signal_emitter()).await.unwrap();
    drop(now);
    until(&mut players, |now| title(now, None).as_deref() == Some("C")).await;

    drop(player);
    first.close().await.unwrap();
    until(&mut players, |now| title(now, None).as_deref() == Some("B")).await;
    second.close().await.unwrap();
    until(&mut players, |now| title(now, None).is_none()).await;
}

#[tokio::test]
async fn a_track_is_sought_through() {
    let bus = Bus::start();
    let _playing = play(&bus, "first", "A", false).await;
    let media = Media::at(bus.address.clone());
    let mut players = media.players();
    until(&mut players, |now| title(now, None).is_some()).await;
    let progress = |now: &Players| now.pick(None).and_then(|player| player.track.progress);
    let start = progress(&players.borrow()).unwrap();
    assert!(start.can_seek);
    assert_eq!(start.length, Duration::from_secs(200));

    media.press(None, Button::Seek(0.5));
    until(&mut players, |now| {
        progress(now).is_some_and(|now| now.position == Duration::from_secs(100))
    })
    .await;
}

#[tokio::test]
async fn a_storm_of_changes_ends_with_the_last() {
    let bus = Bus::start();
    let media = Media::at(bus.address.clone());
    let mut players = media.players();
    let (connection, mut presses) = play(&bus, "page", "0", true).await;
    until(&mut players, |now| title(now, None).is_some()).await;
    let player = connection
        .object_server()
        .interface::<_, FakePlayer>(PATH)
        .await
        .unwrap();
    for number in 1..=500 {
        player.get_mut().await.title = number.to_string();
        let now = player.get().await;
        now.metadata_changed(player.signal_emitter()).await.unwrap();
    }
    media.press(None, Button::Next);
    until(&mut players, |now| {
        title(now, None).as_deref() == Some("500")
    })
    .await;
    let pressed = timeout(Duration::from_secs(1), presses.recv()).await;
    assert_eq!(pressed, Ok(Some("next")));
}

#[tokio::test]
async fn a_player_that_is_not_ready_yet_is_asked_again() {
    let bus = Bus::start();
    let media = Media::at(bus.address.clone());
    let connection = bus.connect().await;
    connection
        .request_name("org.mpris.MediaPlayer2.late")
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let player = FakePlayer {
        title: "ready".into(),
        playing: false,
        position: 0,
        pressed: mpsc::unbounded_channel().0,
    };
    connection.object_server().at(PATH, player).await.unwrap();
    until(&mut media.players(), |now| {
        title(now, None).as_deref() == Some("ready")
    })
    .await;
}

#[tokio::test]
async fn a_bus_that_restarts_is_followed_again() {
    let folder = tempfile::tempdir().unwrap();
    let address = format!("unix:path={}", folder.path().join("bus").display());
    let bus = Bus::at(&address);
    let media = Media::at(address.clone());
    let mut players = media.players();
    let playing = play(&bus, "first", "A", true).await;
    until(&mut players, |now| title(now, None).is_some()).await;
    drop((playing, bus));
    until(&mut players, |now| title(now, None).is_none()).await;

    let bus = Bus::at(&address);
    let _playing = play(&bus, "second", "B", true).await;
    until(&mut players, |now| title(now, None).as_deref() == Some("B")).await;
}
