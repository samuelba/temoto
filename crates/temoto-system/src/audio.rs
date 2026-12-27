//! The volume of the default output and whether the default microphone is on.
//!
//! Speaks PulseAudio's protocol, which `PipeWire` understands too.

mod chime;
mod pulse;

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use pulseaudio::protocol::{
    ChannelVolume, Command, GetSinkInfo, GetSourceInfo, ServerInfo, SetDeviceMuteParams,
    SetDeviceVolumeParams, SinkInfo, SourceInfo, SubscriptionMask, Volume,
};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};
use tokio_util::task::AbortOnDropHandle;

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

/// Something is missing when there is no such device, or no sound server.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sound {
    pub output: Option<Level>,
    pub microphone: Option<Level>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// Up to 100 %. Also turns the sound on, unless set to 0.
    SetVolume(f32),
    /// Louder or quieter by this much, up to 100 %.
    StepVolume(f32),
    ToggleOutput,
    ToggleMicrophone,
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
            devices.apply(&mut pulse, change).await?;
        }
    }
}

async fn subscribed(socket: &Path) -> Result<Pulse, PulseError> {
    let mut pulse = Pulse::connect(socket).await?;
    let mask = SubscriptionMask::SINK | SubscriptionMask::SOURCE | SubscriptionMask::SERVER;
    pulse.order(&Command::Subscribe(mask)).await?;
    Ok(pulse)
}

/// A new connection, if it knows other devices than the one we have.
async fn better_informed(socket: &Path, known: &Devices) -> Option<Pulse> {
    let compared = async {
        let mut pulse = subscribed(socket).await?;
        let devices = Devices::read(&mut pulse).await?;
        Ok::<_, PulseError>((devices.indexes() != known.indexes()).then_some(pulse))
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
            (Some(last @ Change::SetVolume(_)), Change::SetVolume(_)) => *last = change,
            (Some(Change::StepVolume(sum)), Change::StepVolume(step)) => *sum += step,
            _ => kept.push(change),
        }
        kept
    })
}

struct Device {
    index: u32,
    volume: ChannelVolume,
    muted: bool,
}

impl Device {
    fn level(&self) -> Level {
        Level {
            volume: loudest(&self.volume),
            muted: self.muted,
        }
    }
}

/// The devices sound goes to and comes from by default.
struct Devices {
    output: Option<Device>,
    microphone: Option<Device>,
}

impl Devices {
    async fn read(pulse: &mut Pulse) -> Result<Self, PulseError> {
        let server: ServerInfo = pulse.ask(&Command::GetServerInfo).await?;
        let output = match real(server.default_sink_name) {
            None => None,
            name => {
                let command = Command::GetSinkInfo(GetSinkInfo { index: None, name });
                found(pulse.ask::<SinkInfo>(&command).await)?.map(|sink| Device {
                    index: sink.index,
                    volume: sink.cvolume,
                    muted: sink.muted,
                })
            }
        };
        let microphone = match real(server.default_source_name) {
            None => None,
            name => {
                let command = Command::GetSourceInfo(GetSourceInfo { index: None, name });
                found(pulse.ask::<SourceInfo>(&command).await)?
                    // Without a microphone, the default is what the speakers play.
                    .filter(|source| source.monitor_of_sink_index.is_none())
                    .map(|source| Device {
                        index: source.index,
                        volume: source.cvolume,
                        muted: source.muted,
                    })
            }
        };
        Ok(Self { output, microphone })
    }

    fn indexes(&self) -> [Option<u32>; 2] {
        [&self.output, &self.microphone].map(|device| device.as_ref().map(|device| device.index))
    }

    fn sound(&self) -> Sound {
        Sound {
            output: self.output.as_ref().map(Device::level),
            microphone: self.microphone.as_ref().map(Device::level),
        }
    }

    /// Keeps what was changed, for the next change to build on.
    async fn apply(&mut self, pulse: &mut Pulse, change: Change) -> Result<(), PulseError> {
        let is_microphone = change == Change::ToggleMicrophone;
        let device = if is_microphone {
            &mut self.microphone
        } else {
            &mut self.output
        };
        let Some(device) = device else {
            return Ok(());
        };
        let now = device.level();
        let next = after(now, change);
        if matches!(change, Change::SetVolume(_) | Change::StepVolume(_)) {
            let volume = scaled(&device.volume, next.volume);
            let order = Command::SetSinkVolume(SetDeviceVolumeParams {
                device_index: Some(device.index),
                device_name: None,
                volume,
            });
            if accepted(pulse.order(&order).await)? {
                device.volume = volume;
            }
        }
        if next.muted != now.muted {
            let mute = SetDeviceMuteParams {
                device_index: Some(device.index),
                device_name: None,
                mute: next.muted,
            };
            let order = if is_microphone {
                Command::SetSourceMute(mute)
            } else {
                Command::SetSinkMute(mute)
            };
            if accepted(pulse.order(&order).await)? {
                device.muted = next.muted;
            }
        }
        Ok(())
    }
}

/// How a device should be after a change.
fn after(now: Level, change: Change) -> Level {
    let volume = match change {
        Change::ToggleOutput | Change::ToggleMicrophone => {
            return Level {
                muted: !now.muted,
                ..now
            };
        }
        Change::SetVolume(volume) if volume.is_finite() => volume.clamp(0.0, 1.0),
        // A device that is amplified already does not jump back to 100 %.
        Change::StepVolume(step) if step.is_finite() => {
            (now.volume + step).clamp(0.0, now.volume.max(1.0))
        }
        Change::SetVolume(_) | Change::StepVolume(_) => return now,
    };
    Level {
        volume,
        muted: now.muted && volume <= 0.0,
    }
}

/// The device may have been unplugged this very moment.
fn accepted(answer: Result<(), PulseError>) -> Result<bool, PulseError> {
    match answer {
        Err(PulseError::Refused(error)) => {
            tracing::warn!(error, "the sound server refused");
            Ok(false)
        }
        answer => answer.map(|()| true),
    }
}

/// `PipeWire` names placeholders when there is no device.
fn real(name: Option<CString>) -> Option<CString> {
    name.filter(|name| {
        let name = name.as_bytes();
        !name.is_empty() && !name.starts_with(b"@") && name != b"auto_null"
    })
}

/// A device can be gone by the time we ask about it.
fn found<T>(answer: Result<T, PulseError>) -> Result<Option<T>, PulseError> {
    match answer {
        Ok(device) => Ok(Some(device)),
        Err(PulseError::Refused(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

fn loudest(volume: &ChannelVolume) -> f32 {
    let loudest = volume.channels().iter().map(Volume::as_u32).max();
    fraction(loudest.unwrap_or_default())
}

#[expect(clippy::cast_precision_loss, reason = "volumes are small")]
fn fraction(raw: u32) -> f32 {
    raw as f32 / Volume::NORM.as_u32() as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "volumes are small and positive"
)]
fn raw(volume: f32) -> Volume {
    Volume::from_u32_clamped((volume * Volume::NORM.as_u32() as f32).round() as u32)
}

/// Makes the loudest channel as loud as asked and keeps the balance between them.
fn scaled(now: &ChannelVolume, volume: f32) -> ChannelVolume {
    let loudest = loudest(now);
    now.channels()
        .iter()
        .map(|channel| {
            if loudest > 0.0 {
                raw(volume * fraction(channel.as_u32()) / loudest)
            } else {
                raw(volume)
            }
        })
        .fold(ChannelVolume::empty(), |mut all, channel| {
            all.push(channel);
            all
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channels(volumes: &[f32]) -> ChannelVolume {
        volumes
            .iter()
            .fold(ChannelVolume::empty(), |mut all, volume| {
                all.push(raw(*volume));
                all
            })
    }

    #[test]
    fn the_balance_stays() {
        assert_eq!(scaled(&channels(&[0.8, 0.4]), 0.4), channels(&[0.4, 0.2]));
        assert_eq!(scaled(&channels(&[0.0, 0.0]), 0.5), channels(&[0.5, 0.5]));
        assert_eq!(scaled(&channels(&[0.8, 0.4]), 0.0), channels(&[0.0, 0.0]));
    }

    #[test]
    fn a_dragged_slider_jumps_to_where_it_is() {
        use Change::{SetVolume, StepVolume, ToggleOutput};
        let changes = [
            SetVolume(0.1),
            SetVolume(0.2),
            ToggleOutput,
            StepVolume(0.25),
            StepVolume(0.25),
            SetVolume(0.3),
        ];
        assert_eq!(
            latest(changes.into_iter()),
            [
                SetVolume(0.2),
                ToggleOutput,
                StepVolume(0.5),
                SetVolume(0.3)
            ]
        );
    }

    #[test]
    fn changes_build_on_each_other() {
        let level = |volume, muted| Level { volume, muted };
        let muted = level(0.5, true);
        assert_eq!(after(muted, Change::SetVolume(0.3)), level(0.3, false));
        assert_eq!(after(muted, Change::SetVolume(0.0)), level(0.0, true));
        assert_eq!(after(muted, Change::SetVolume(4.0)), level(1.0, false));
        assert_eq!(after(muted, Change::ToggleOutput), level(0.5, false));
        assert_eq!(after(muted, Change::StepVolume(-0.75)), level(0.0, true));
        let amplified = level(1.5, false);
        assert_eq!(after(amplified, Change::StepVolume(0.5)), amplified);
        assert_eq!(
            after(amplified, Change::StepVolume(-0.5)),
            level(1.0, false)
        );
    }

    #[test]
    fn nonsense_changes_nothing() {
        let now = Level {
            volume: 0.5,
            muted: true,
        };
        for change in [
            Change::SetVolume(f32::NAN),
            Change::StepVolume(f32::NAN),
            Change::StepVolume(f32::INFINITY),
        ] {
            assert_eq!(after(now, change), now, "{change:?}");
        }
        assert_eq!(after(now, Change::SetVolume(-1.0)).volume, 0.0);
    }

    #[test]
    fn placeholders_are_no_devices() {
        let name = |name: &str| real(Some(CString::new(name).unwrap()));
        assert_eq!(name("@DEFAULT_SINK@"), None);
        assert_eq!(name("auto_null"), None);
        assert!(name("alsa_output.pci").is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn without_a_sound_server_there_is_no_sound() {
        let audio = Audio::at("/nonexistent/pulse".into());
        audio.change(Change::ToggleOutput);
        let mut sound = audio.sound();
        for _ in 0..3 {
            sound.changed().await.expect("it keeps trying");
            assert_eq!(*sound.borrow_and_update(), Sound::default());
        }
    }
}
