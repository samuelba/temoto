//! What is playing, and the buttons for it, through MPRIS.

mod progress;

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt as _;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use tokio_util::task::AbortOnDropHandle;
use zbus::fdo::{DBusProxy, PropertiesProxy};
use zbus::names::{BusName, InterfaceName};
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedVariant, Variant};

pub use progress::Progress;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
/// Stands in for whichever player was used last, so it would only show that one twice.
const PLAYERCTL: &str = "playerctld";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const ANSWERS_WITHIN: Duration = Duration::from_secs(2);
/// A player can show up on the bus before it is ready to answer.
const TRIES: u32 = 5;
const TRY_AGAIN: Duration = Duration::from_secs(1);
/// Between two questions to a player that changes all the time.
const PAUSE: Duration = Duration::from_millis(100);
const RECONNECT: Duration = Duration::from_secs(2);
/// Web pages choose their titles and covers.
const MAX_TEXT: usize = 300;
const MAX_URL: usize = 4096;

type Presses = mpsc::UnboundedReceiver<(Option<String>, Button)>;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub playing: bool,
    pub title: String,
    pub artist: String,
    /// Where the cover is; see [`crate::art`].
    pub art: Option<String>,
    pub can_previous: bool,
    pub can_next: bool,
    /// Nothing for streams, and for players that do not tell.
    pub progress: Option<Progress>,
}

impl Track {
    /// Whether it is the same, however far it has got.
    fn is_same(&self, other: &Self) -> bool {
        let without = |track: &Self| Self {
            progress: None,
            ..track.clone()
        };
        without(self) == without(other)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// Such as `spotify` or `firefox.instance_1_23`.
    pub name: String,
    pub track: Track,
}

/// The players, the one used last first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Players(Vec<Player>);

impl FromIterator<Player> for Players {
    fn from_iter<I: IntoIterator<Item = Player>>(players: I) -> Self {
        Self(players.into_iter().collect())
    }
}

impl Players {
    /// The wanted player, also when it is one of several instances, or the one used last.
    pub fn pick(&self, wanted: Option<&str>) -> Option<&Player> {
        self.0.iter().find(|player| {
            wanted.is_none_or(|wanted| {
                player
                    .name
                    .strip_prefix(wanted)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
        })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|player| player.name.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
    /// Goes to a share of the whole length, from 0 to 1.
    Seek(f32),
}

/// Follows all players on the session bus, and connects again when that restarts.
#[derive(Debug)]
pub struct Media {
    pressed: mpsc::UnboundedSender<(Option<String>, Button)>,
    players: watch::Receiver<Players>,
    _task: AbortOnDropHandle<()>,
}

impl Media {
    pub fn start() -> Self {
        Self::follow(None)
    }

    /// Follows the players on another bus than the user's.
    pub fn at(address: String) -> Self {
        Self::follow(Some(address))
    }

    fn follow(address: Option<String>) -> Self {
        let (pressed, presses) = mpsc::unbounded_channel();
        let (publish, players) = watch::channel(Players::default());
        let task = tokio::spawn(run(address, presses, publish));
        Self {
            pressed,
            players,
            _task: AbortOnDropHandle::new(task),
        }
    }

    pub fn players(&self) -> watch::Receiver<Players> {
        self.players.clone()
    }

    /// Presses a button of the wanted player, or of the one used last.
    pub fn press(&self, player: Option<String>, button: Button) {
        if self.pressed.send((player, button)).is_err() {
            tracing::warn!("the media control has stopped");
        }
    }
}

struct Known {
    /// The unique bus name, which signals come from. A bus never gives it out twice.
    owner: String,
    /// Nothing until the player answered.
    track: Option<Track>,
    /// Higher when it was used more recently.
    used: u64,
    /// Whether a question is on its way, and whether something changed since it was asked.
    asked: bool,
    outdated: bool,
}

#[derive(Default)]
struct Following {
    players: HashMap<String, Known>,
    uses: u64,
}

impl Following {
    fn add(&mut self, name: &str, owner: &str) {
        let known = Known {
            owner: owner.to_owned(),
            track: None,
            used: 0,
            asked: false,
            outdated: true,
        };
        self.players.insert(name.to_owned(), known);
    }

    /// The players of this owner may show something else now.
    fn outdate(&mut self, owner: &str) {
        for known in self.players.values_mut() {
            known.outdated |= known.owner == owner;
        }
    }

    /// The names and owners of the players to ask now, each only once at a time.
    fn take_questions(&mut self) -> Vec<(String, String)> {
        self.players
            .iter_mut()
            .filter(|(_, known)| known.outdated && !known.asked)
            .map(|(name, known)| {
                known.outdated = false;
                known.asked = true;
                (name.clone(), known.owner.clone())
            })
            .collect()
    }

    fn answered(&mut self, name: &str, owner: &str, track: Option<Track>) {
        let Some(known) = self.players.get_mut(name) else {
            return;
        };
        if known.owner != owner {
            return;
        }
        known.asked = false;
        let Some(mut track) = track else {
            return;
        };
        let before = known.track.as_ref();
        track.progress = track.progress.map(|progress| {
            let before = before.filter(|before| before.title == track.title);
            progress.or_before(before.and_then(|before| before.progress))
        });
        // Some players say where the next track is only after they said that there is one.
        known.outdated |= before.is_some_and(|before| before.title != track.title);
        let was_playing = known.track.as_ref().is_some_and(|track| track.playing);
        let is_same = before.is_some_and(|before| before.is_same(&track));
        if !is_same && (track.playing || was_playing) {
            self.uses += 1;
            known.used = self.uses;
        }
        known.track = Some(track);
    }

    fn sorted(&self) -> Players {
        let mut all: Vec<_> = self.players.iter().collect();
        all.sort_by_key(|(name, known)| (std::cmp::Reverse(known.used), *name));
        Players(
            all.into_iter()
                .filter_map(|(name, known)| {
                    Some(Player {
                        name: name.clone(),
                        track: known.track.clone()?,
                    })
                })
                .collect(),
        )
    }
}

async fn run(address: Option<String>, mut presses: Presses, publish: watch::Sender<Players>) {
    let mut reported = false;
    loop {
        let connected = match &address {
            Some(address) => {
                zbus::connection::Builder::address(address.as_str())
                    .build()
                    .await
            }
            None => Connection::session().await,
        };
        let ended = match connected {
            Ok(bus) => {
                reported = false;
                follow(&bus, &mut presses, &publish).await
            }
            Err(error) => Err(error),
        };
        match ended {
            Ok(()) => return,
            Err(error) if !reported => {
                tracing::warn!(%error, "cannot follow what is playing");
                reported = true;
            }
            Err(_) => {}
        }
        publish.send_replace(Players::default());
        sleep(RECONNECT).await;
        while presses.try_recv().is_ok() {}
    }
}

enum Answer {
    /// The names and owners of the players that were there first.
    Found(Vec<(String, String)>),
    Track {
        name: String,
        owner: String,
        track: Option<Track>,
    },
    /// Somebody went elsewhere in the track of this owner, which not all players tell.
    Sought(String),
}

/// Runs until nobody can press a button any more. Never waits for an answer without taking
/// signals too: those that pile up would hold back the answer.
async fn follow(
    bus: &Connection,
    presses: &mut Presses,
    publish: &watch::Sender<Players>,
) -> zbus::Result<()> {
    let owners = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg0ns("org.mpris.MediaPlayer2")
        .build()?;
    let changes = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .path(PATH)
        .arg(0, PLAYER)
        .build()?;
    let seeks = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(PLAYER)
        .member("Seeked")
        .path(PATH)
        .build()?;
    let mut owners = MessageStream::for_match_rule(owners, bus, None).await?;
    let changes = MessageStream::for_match_rule(changes, bus, None).await?;
    let seeks = MessageStream::for_match_rule(seeks, bus, None).await?;
    let mut changes = futures_util::stream::select(changes, seeks);

    let mut following = Following::default();
    let mut answers = JoinSet::new();
    answers.spawn(find(bus.clone()));
    loop {
        for (name, owner) in following.take_questions() {
            answers.spawn(ask(bus.clone(), name, owner));
        }
        let players = following.sorted();
        publish.send_if_modified(|published| {
            let changed = *published != players;
            *published = players;
            changed
        });
        tokio::select! {
            change = owners.next() => {
                let change = change.ok_or_else(closed)??;
                owner_changed(&mut following, &change);
            }
            change = changes.next() => {
                let change = change.ok_or_else(closed)??;
                if let Some(owner) = change.header().sender() {
                    following.outdate(owner.as_str());
                }
            }
            Some(answer) = answers.join_next() => match answer {
                Ok(Answer::Found(found)) => {
                    for (name, owner) in found {
                        if !following.players.contains_key(&name) {
                            following.add(&name, &owner);
                        }
                    }
                }
                Ok(Answer::Track { name, owner, track }) => {
                    following.answered(&name, &owner, track);
                }
                Ok(Answer::Sought(owner)) => following.outdate(&owner),
                Err(error) => tracing::error!(%error, "asking a player failed"),
            },
            pressed = presses.recv() => {
                let Some((wanted, button)) = pressed else {
                    return Ok(());
                };
                if let Some(player) = following.sorted().pick(wanted.as_deref()) {
                    let owner = following.players[&player.name].owner.clone();
                    answers.spawn(press(bus.clone(), player.name.clone(), owner, button));
                } else {
                    tracing::debug!(?wanted, "no player to control");
                }
            }
        }
    }
}

fn closed() -> zbus::Error {
    zbus::Error::InputOutput(Arc::new(io::ErrorKind::ConnectionReset.into()))
}

fn owner_changed(following: &mut Following, change: &Message) {
    let body = change.body();
    let Ok((name, _, owner)) = body.deserialize::<(&str, &str, &str)>() else {
        return;
    };
    let Some(player) = player_name(name) else {
        return;
    };
    if owner.is_empty() {
        following.players.remove(player);
    } else {
        following.add(player, owner);
    }
}

async fn find(bus: Connection) -> Answer {
    let found = async {
        let names = DBusProxy::new(&bus).await?;
        let mut found = Vec::new();
        for name in names.list_names().await? {
            let Some(player) = player_name(&name) else {
                continue;
            };
            // It may be gone already.
            let bus_name = BusName::try_from(name.as_str())?;
            if let Ok(owner) = names.get_name_owner(bus_name).await {
                found.push((player.to_owned(), owner.to_string()));
            }
        }
        zbus::Result::Ok(found)
    };
    Answer::Found(found.await.unwrap_or_else(|error| {
        tracing::warn!(%error, "cannot tell which players there are");
        Vec::new()
    }))
}

async fn ask(bus: Connection, name: String, owner: String) -> Answer {
    let mut track = None;
    for _ in 0..TRIES {
        match timeout(ANSWERS_WITHIN, read_track(&bus, &owner)).await {
            Ok(Ok(answer)) => {
                track = Some(answer);
                sleep(PAUSE).await;
                break;
            }
            Ok(Err(error)) => tracing::debug!(name, %error, "a player tells nothing"),
            Err(_) => tracing::debug!(name, "a player does not answer"),
        }
        sleep(TRY_AGAIN).await;
    }
    Answer::Track { name, owner, track }
}

/// The players that run now, once each however many windows they have.
pub async fn running(bus: &Connection) -> zbus::Result<Vec<String>> {
    let names = DBusProxy::new(bus).await?.list_names().await?;
    let mut players: Vec<String> = names
        .iter()
        .filter_map(|name| player_name(name.as_str()))
        .map(|name| without_instance(name).to_owned())
        .collect();
    players.sort();
    players.dedup();
    Ok(players)
}

fn without_instance(player: &str) -> &str {
    player
        .split_once(".instance")
        .map_or(player, |(name, _)| name)
}

fn player_name(bus_name: &str) -> Option<&str> {
    bus_name
        .strip_prefix(PREFIX)
        .filter(|name| *name != PLAYERCTL)
}

async fn press(bus: Connection, player: String, owner: String, button: Button) -> Answer {
    let pressed = async {
        let method = match button {
            Button::Previous => "Previous",
            Button::PlayPause => "PlayPause",
            Button::Next => "Next",
            Button::Seek(share) => return progress::seek(&bus, &owner, share).await,
        };
        bus.call_method(Some(owner.as_str()), PATH, Some(PLAYER), method, &())
            .await
            .map(drop)
    };
    match timeout(ANSWERS_WITHIN, pressed).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!(player, %error, "a player refused"),
        Err(_) => tracing::warn!(player, "a player does not answer"),
    }
    sleep(PAUSE).await;
    Answer::Sought(owner)
}

async fn read_track(bus: &Connection, owner: &str) -> zbus::Result<Track> {
    Ok(read(&all_properties(bus, owner).await?))
}

async fn all_properties(
    bus: &Connection,
    owner: &str,
) -> zbus::Result<HashMap<String, OwnedVariant>> {
    let properties = PropertiesProxy::builder(bus)
        .destination(owner)
        .path(PATH)
        .build()
        .await?;
    let all = properties.get_all(InterfaceName::from_static_str(PLAYER)?);
    Ok(all.await?)
}

fn metadata(properties: &HashMap<String, OwnedVariant>) -> HashMap<String, OwnedVariant> {
    properties
        .get("Metadata")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| value.try_into().ok())
        .unwrap_or_default()
}

fn read(properties: &HashMap<String, OwnedVariant>) -> Track {
    let is = |name: &str| {
        matches!(
            properties.get(name).map(|value| &**value),
            Some(Variant::Bool(true))
        )
    };
    let metadata = metadata(properties);
    let tell = |name: &str| {
        metadata
            .get(name)
            .map(|value| text(value))
            .unwrap_or_default()
    };
    let playing = properties
        .get("PlaybackStatus")
        .is_some_and(|status| text(status) == "Playing");
    Track {
        playing,
        title: tell("xesam:title").chars().take(MAX_TEXT).collect(),
        artist: tell("xesam:artist").chars().take(MAX_TEXT).collect(),
        art: Some(tell("mpris:artUrl")).filter(|url| (1..=MAX_URL).contains(&url.len())),
        can_previous: is("CanGoPrevious"),
        can_next: is("CanGoNext"),
        progress: Progress::read(properties, playing),
    }
}

/// Text, or a list of it: some players send one artist where there should be a list. Also a path.
fn text(value: &Variant<'_>) -> String {
    match value {
        Variant::Str(text) => text.to_string(),
        Variant::ObjectPath(path) => path.to_string(),
        Variant::Array(all) => all
            .iter()
            .map(text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        Variant::Variant(inner) => text(inner),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, playing: bool) -> Track {
        Track {
            playing,
            title: title.into(),
            ..Track::default()
        }
    }

    /// As if the player had been asked and answered.
    fn hear(following: &mut Following, name: &str, track: Track) {
        if !following.players.contains_key(name) {
            following.add(name, name);
        }
        following.answered(name, name, Some(track));
    }

    fn names(following: &Following) -> Vec<String> {
        following.sorted().names().map(str::to_owned).collect()
    }

    #[test]
    fn the_windows_of_a_player_are_one() {
        assert_eq!(without_instance("firefox.instance_1_23"), "firefox");
        assert_eq!(without_instance("vlc.instance4711"), "vlc");
        assert_eq!(without_instance("spotify"), "spotify");
    }

    #[test]
    fn the_player_used_last_comes_first() {
        let mut following = Following::default();
        hear(&mut following, "a", track("", false));
        hear(&mut following, "b", track("", true));
        assert_eq!(names(&following), ["b", "a"]);
        hear(&mut following, "a", track("", true));
        assert_eq!(names(&following), ["a", "b"]);
        hear(&mut following, "b", track("next", true));
        assert_eq!(names(&following), ["b", "a"]);
        hear(&mut following, "a", track("", false));
        assert_eq!(names(&following), ["a", "b"], "pausing is using, too");
        hear(&mut following, "b", track("next", true));
        assert_eq!(names(&following), ["a", "b"], "nothing changed");
    }

    #[test]
    fn a_paused_player_does_not_push_itself_forward() {
        let mut following = Following::default();
        hear(&mut following, "a", track("", true));
        hear(&mut following, "b", track("one", false));
        hear(&mut following, "b", track("two", false));
        assert_eq!(names(&following), ["a", "b"]);
    }

    #[test]
    fn a_player_is_asked_once_at_a_time() {
        let mut following = Following::default();
        following.add("a", ":1");
        let question = [("a".to_owned(), ":1".to_owned())];
        assert_eq!(following.take_questions(), question);
        following.outdate(":1");
        following.outdate(":1");
        assert_eq!(following.take_questions(), []);
        assert!(names(&following).is_empty(), "it did not answer yet");
        following.answered("a", ":1", Some(track("one", true)));
        assert_eq!(following.take_questions(), question);
        following.answered("a", ":1", None);
        assert_eq!(names(&following), ["a"], "keeps the last answer");
        assert_eq!(following.take_questions(), []);
    }

    #[test]
    fn the_answer_of_a_player_that_was_replaced_does_not_count() {
        let mut following = Following::default();
        following.add("a", ":1");
        following.take_questions();
        following.add("a", ":2");
        assert_eq!(following.take_questions().len(), 1);
        following.answered("a", ":1", Some(track("old", true)));
        assert!(names(&following).is_empty());
        following.answered("a", ":2", Some(track("new", true)));
        assert_eq!(names(&following), ["a"]);
    }

    #[test]
    fn long_texts_are_cut() {
        let value = |text: &str| Variant::from(text.repeat(MAX_URL));
        let metadata = HashMap::from([("xesam:title", value("é")), ("mpris:artUrl", value("ab"))]);
        let metadata = OwnedVariant::try_from(Variant::from(metadata)).unwrap();
        let track = read(&HashMap::from([("Metadata".into(), metadata)]));
        assert_eq!(track.title.chars().count(), MAX_TEXT);
        assert_eq!(track.art, None);
    }

    #[test]
    fn an_instance_counts_as_its_player() {
        let player = |name: &str| Player {
            name: name.into(),
            track: Track::default(),
        };
        let players = Players(vec![player("firefoxy"), player("firefox.instance_1")]);
        let pick = |wanted| players.pick(wanted).map(|player| player.name.as_str());
        assert_eq!(pick(Some("firefox")), Some("firefox.instance_1"));
        assert_eq!(pick(None), Some("firefoxy"));
        assert_eq!(pick(Some("vlc")), None);
    }

    #[test]
    fn only_players_count() {
        assert_eq!(player_name("org.mpris.MediaPlayer2.vlc"), Some("vlc"));
        assert_eq!(player_name("org.mpris.MediaPlayer2.playerctld"), None);
        assert_eq!(player_name("org.freedesktop.DBus"), None);
    }
}
