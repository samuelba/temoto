//! Where the sound goes, how loud it is as a whole and for each app, and the default microphone.
//!
//! Speaks PulseAudio's protocol, which `PipeWire` understands too.

mod chime;
mod devices;
mod pulse;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pulseaudio::protocol::{Command, SubscriptionMask};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};
use tokio_util::task::AbortOnDropHandle;

use devices::Devices;
use pulse::{Pulse, PulseError};

const RECONNECT: Duration = Duration::from_secs(2);
/// When devices come and go, `PipeWire` sometimes keeps telling a connection the old default for
/// good, though new connections hear the right one. So we compare with a new one afterwards.
const SETTLED: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    /// 1 is 100 %, as every mixer shows it. Amplified devices go beyond.
    pub volume: f32,
    pub muted: bool,
}

/// Something that plays sound, such as speakers or headphones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    /// What the sound server calls it.
    pub id: String,
    /// Short, such as the name of the monitor.
    pub name: String,
    /// As every mixer shows it.
    pub description: String,
}

/// Something is missing when there is no such device, or no sound server.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sound {
    pub output: Option<Level>,
    pub microphone: Option<Level>,
    pub outputs: Vec<Output>,
    /// The ID of the output that is used.
    pub used: Option<String>,
    /// The apps that play something, by the name they give themselves.
    pub apps: BTreeMap<String, Level>,
}

impl Sound {
    pub fn has_output(&self, id: &str) -> bool {
        self.outputs.iter().any(|output| output.id == id)
    }

    pub fn used_output(&self) -> Option<&Output> {
        let used = self.used.as_ref()?;
        self.outputs.iter().find(|output| output.id == *used)
    }
}

/// What a volume belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The output that is used.
    Output,
    Microphone,
    /// Everything that the app with this name plays.
    App(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Up to 100 %. Also turns the sound on, unless set to 0.
    SetVolume(Source, f32),
    /// Louder or quieter by this much, up to 100 %.
    StepVolume(Source, f32),
    Toggle(Source),
    /// Lets the sound go to the output with this ID, or to the next one.
    UseOutput(Option<String>),
}

impl Change {
    /// Whether it decides how well the computer can listen.
    pub fn is_for_microphone(&self) -> bool {
        match self {
            Self::SetVolume(source, _) | Self::StepVolume(source, _) | Self::Toggle(source) => {
                *source == Source::Microphone
            }
            Self::UseOutput(_) => false,
        }
    }
}

/// Follows the sound server, and connects again when it restarts.
#[derive(Debug)]
pub struct Audio {
    changes: mpsc::UnboundedSender<Change>,
    sound: watch::Receiver<Sound>,
    _task: AbortOnDropHandle<()>,
}

impl Audio {
    pub fn start() -> Self {
        Self::follow(pulseaudio::socket_path_from_env)
    }

    /// Follows another sound server than the user's.
    pub fn at(socket: PathBuf) -> Self {
        Self::follow(move || Some(socket.clone()))
    }

    fn follow(socket: impl Fn() -> Option<PathBuf> + Send + 'static) -> Self {
        let (changes, wanted) = mpsc::unbounded_channel();
        let (publish, sound) = watch::channel(Sound::default());
        let task = tokio::spawn(run(socket, wanted, publish));
        Self {
            changes,
            sound,
            _task: AbortOnDropHandle::new(task),
        }
    }

    pub fn sound(&self) -> watch::Receiver<Sound> {
        self.sound.clone()
    }

    pub fn change(&self, change: Change) {
        if self.changes.send(change).is_err() {
            tracing::error!("the sound control has stopped");
        }
    }
}

/// Plays the sound of a countdown that ended, and returns when it is over.
pub async fn chime() -> std::io::Result<()> {
    let played = match pulseaudio::socket_path_from_env() {
        Some(socket) => chime::play(&socket).await,
        None => Err(PulseError::Missing),
    };
    played.map_err(std::io::Error::other)
}

async fn run(
    socket: impl Fn() -> Option<PathBuf>,
    mut wanted: mpsc::UnboundedReceiver<Change>,
    publish: watch::Sender<Sound>,
) {
    let mut reported = false;
    loop {
        let error = match socket() {
            Some(path) => match follow(path, &mut wanted, &publish, &mut reported).await {
                Ok(()) => return,
                Err(error) => error,
            },
            None => PulseError::Missing,
        };
        if !reported {
            tracing::warn!(%error, "no sound server");
            reported = true;
        }
        publish.send_replace(Sound::default());
        tokio::time::sleep(RECONNECT).await;
        // What was asked of a sound server that was not there is of no use any more.
        while wanted.try_recv().is_ok() {}
    }
}

/// Runs until nobody can ask for changes any more.
async fn follow(
    socket: PathBuf,
    wanted: &mut mpsc::UnboundedReceiver<Change>,
    publish: &watch::Sender<Sound>,
    reported: &mut bool,
) -> Result<(), PulseError> {
    let mut pulse = subscribed(&socket).await?;
    *reported = false;
    let mut compare_at = Some(Instant::now() + SETTLED);
    loop {
        let mut devices = Devices::read(&mut pulse).await?;
        publish.send_if_modified(|sound| {
            let now = devices.sound();
            let changed = *sound != now;
            *sound = now;
            changed
        });
        if pulse.take_devices_changed() {
            compare_at = Some(Instant::now() + SETTLED);
        }
        let first = match wanted.try_recv() {
            Ok(change) => change,
            Err(_) if pulse.take_changed() => continue,
            Err(_) => tokio::select! {
                change = wanted.recv() => match change {
                    Some(change) => change,
                    None => return Ok(()),
                },
                changed = pulse.changed() => {
                    changed?;
                    continue;
                }
                () = sleep_until(compare_at.unwrap_or_else(Instant::now)), if compare_at.is_some() => {
                    compare_at = None;
                    if let Some(better) = better_informed(&socket, &devices).await {
                        pulse = better;
                    }
                    continue;
                }
            },
        };
        let more = std::iter::from_fn(|| wanted.try_recv().ok());
        for change in latest(std::iter::once(first).chain(more)) {
            devices.apply(&mut pulse, &change).await?;
        }
    }
}

async fn subscribed(socket: &Path) -> Result<Pulse, PulseError> {
    let mut pulse = Pulse::connect(socket).await?;
    let mask = SubscriptionMask::SINK
        | SubscriptionMask::SOURCE
        | SubscriptionMask::SINK_INPUT
        | SubscriptionMask::SERVER;
    pulse.order(&Command::Subscribe(mask)).await?;
    Ok(pulse)
}

/// A new connection, if it knows other devices than the one we have.
async fn better_informed(socket: &Path, known: &Devices) -> Option<Pulse> {
    let compared = async {
        let mut pulse = subscribed(socket).await?;
        let devices = Devices::read(&mut pulse).await?;
        Ok::<_, PulseError>((devices.defaults() != known.defaults()).then_some(pulse))
    };
    compared.await.unwrap_or_else(|error| {
        tracing::debug!(%error, "cannot compare with a new connection");
        None
    })
}

/// Leaves out what a slider passed through while the sound server was busy, and adds steps up.
fn latest(changes: impl Iterator<Item = Change>) -> Vec<Change> {
    changes.fold(Vec::new(), |mut kept, change| {
        match (kept.last_mut(), change) {
            (Some(Change::SetVolume(last, set)), Change::SetVolume(source, volume))
                if *last == source =>
            {
                *set = volume;
            }
            (Some(Change::StepVolume(last, sum)), Change::StepVolume(source, step))
                if *last == source =>
            {
                *sum += step;
            }
            (_, change) => kept.push(change),
        }
        kept
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_slider_jumps_to_where_it_is() {
        let set = |volume| Change::SetVolume(Source::Output, volume);
        let step = |step| Change::StepVolume(Source::Output, step);
        let app = |volume| Change::SetVolume(Source::App("Player".to_owned()), volume);
        let toggle = || Change::Toggle(Source::Output);
        let changes = [
            set(0.1),
            set(0.2),
            toggle(),
            step(0.25),
            step(0.25),
            app(0.6),
            app(0.7),
            set(0.3),
        ];
        assert_eq!(
            latest(changes.into_iter()),
            [set(0.2), toggle(), step(0.5), app(0.7), set(0.3)]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_sound_server_there_is_no_sound() {
        let audio = Audio::at("/nonexistent/pulse".into());
        audio.change(Change::Toggle(Source::Output));
        let mut sound = audio.sound();
        for _ in 0..3 {
            sound.changed().await.expect("it keeps trying");
            assert_eq!(*sound.borrow_and_update(), Sound::default());
        }
    }
}
