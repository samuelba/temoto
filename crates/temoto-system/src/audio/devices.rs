//! The devices and the apps that the sound server knows, and changes to them.

use std::collections::BTreeMap;
use std::ffi::{CStr, CString};

use pulseaudio::protocol::port_info::PortAvailable;
use pulseaudio::protocol::{
    ChannelVolume, Command, GetSinkInfo, GetSourceInfo, Prop, Props, ServerInfo,
    SetDeviceMuteParams, SetDeviceVolumeParams, SetStreamMuteParams, SetStreamVolumeParams,
    SinkInfo, SinkInfoList, SinkInputInfo, SinkInputInfoList, SourceInfo, Volume,
};

use super::pulse::{Pulse, PulseError};
use super::{Change, Level, Output, Sound, Source};

/// A short name, which only `PipeWire` has.
const NICK: &CStr = c"node.nick";
/// What Temoto calls itself. Its own chime is no app to control.
const OURSELVES: &str = "Temoto";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Sink,
    Source,
    Stream,
}

#[derive(Debug)]
struct Device {
    what: What,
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

    /// Keeps what was changed, for the next change to build on.
    async fn set_volume(&mut self, pulse: &mut Pulse, volume: f32) -> Result<(), PulseError> {
        let volume = scaled(&self.volume, volume);
        let device = || SetDeviceVolumeParams {
            device_index: Some(self.index),
            device_name: None,
            volume,
        };
        let order = match self.what {
            What::Sink => Command::SetSinkVolume(device()),
            What::Source => Command::SetSourceVolume(device()),
            What::Stream => Command::SetSinkInputVolume(SetStreamVolumeParams {
                index: self.index,
                volume,
            }),
        };
        if accepted(pulse.order(&order).await)? {
            self.volume = volume;
        }
        Ok(())
    }

    async fn set_muted(&mut self, pulse: &mut Pulse, mute: bool) -> Result<(), PulseError> {
        let device = || SetDeviceMuteParams {
            device_index: Some(self.index),
            device_name: None,
            mute,
        };
        let order = match self.what {
            What::Sink => Command::SetSinkMute(device()),
            What::Source => Command::SetSourceMute(device()),
            What::Stream => Command::SetSinkInputMute(SetStreamMuteParams {
                index: self.index,
                mute,
            }),
        };
        if accepted(pulse.order(&order).await)? {
            self.muted = mute;
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Sink {
    device: Device,
    output: Output,
    /// Whether something seems to be plugged in.
    is_plugged: bool,
}

/// Something that an app plays.
#[derive(Debug)]
struct Stream {
    app: String,
    device: Device,
}

#[derive(Debug)]
pub(super) struct Devices {
    sinks: Vec<Sink>,
    /// The index of the sink that is the default.
    used: Option<u32>,
    microphone: Option<Device>,
    streams: Vec<Stream>,
}

impl Devices {
    pub(super) async fn read(pulse: &mut Pulse) -> Result<Self, PulseError> {
        let server: ServerInfo = pulse.ask(&Command::GetServerInfo).await?;
        let list = pulse.ask::<SinkInfoList>(&Command::GetSinkInfoList).await;
        let sinks = if let Some(list) = read_or_nothing(list)? {
            list
        } else {
            let name = server.default_sink_name.clone();
            let used = Command::GetSinkInfo(GetSinkInfo { index: None, name });
            let used = read_or_nothing(pulse.ask::<SinkInfo>(&used).await)?;
            used.into_iter().collect()
        };
        let mut sinks: Vec<Sink> = sinks
            .into_iter()
            .filter(|sink| real(Some(sink.name.clone())).is_some())
            .map(sink)
            .collect();
        sinks.sort_by_key(|sink| sink.device.index);
        let used = real(server.default_sink_name).and_then(|name| {
            let name = name.to_string_lossy();
            let used = sinks.iter().find(|sink| sink.output.id == name)?;
            Some(used.device.index)
        });
        let microphone = match real(server.default_source_name) {
            None => None,
            name => {
                let command = Command::GetSourceInfo(GetSourceInfo { index: None, name });
                read_or_nothing(pulse.ask::<SourceInfo>(&command).await)?
                    // Without a microphone, the default is what the speakers play.
                    .filter(|source| source.monitor_of_sink_index.is_none())
                    .map(|source| Device {
                        what: What::Source,
                        index: source.index,
                        volume: source.cvolume,
                        muted: source.muted,
                    })
            }
        };
        let streams = Command::GetSinkInputInfoList;
        let streams = read_or_nothing(pulse.ask::<SinkInputInfoList>(&streams).await)?;
        let streams = streams.into_iter().flatten();
        let streams = streams.filter_map(|info| stream(&info)).collect();
        Ok(Self {
            sinks,
            used,
            microphone,
            streams,
        })
    }

    pub(super) fn defaults(&self) -> [Option<u32>; 2] {
        let microphone = self.microphone.as_ref().map(|device| device.index);
        [self.used, microphone]
    }

    fn used(&self) -> Option<&Sink> {
        let used = self.used?;
        self.sinks.iter().find(|sink| sink.device.index == used)
    }

    pub(super) fn sound(&self) -> Sound {
        let used = self.used();
        let mut apps = BTreeMap::<String, Level>::new();
        for stream in &self.streams {
            let level = stream.device.level();
            apps.entry(stream.app.clone())
                .and_modify(|app| *app = together(*app, level))
                .or_insert(level);
        }
        Sound {
            output: used.map(|sink| sink.device.level()),
            microphone: self.microphone.as_ref().map(Device::level),
            outputs: self.sinks.iter().map(|sink| sink.output.clone()).collect(),
            used: used.map(|sink| sink.output.id.clone()),
            apps,
        }
    }

    /// The sink with this name, or the next one that can be heard.
    fn wanted(&self, id: Option<&str>) -> Option<&Sink> {
        if let Some(id) = id {
            return self.sinks.iter().find(|sink| sink.output.id == id);
        }
        let plugged = self.sinks.iter().filter(|sink| sink.is_plugged);
        let others = || {
            plugged
                .clone()
                .filter(|sink| Some(sink.device.index) != self.used)
        };
        others()
            .find(|sink| Some(sink.device.index) > self.used)
            .or_else(|| others().next())
    }

    fn of(&mut self, source: &Source) -> Vec<&mut Device> {
        match source {
            Source::Output => {
                let used = self.used;
                let sinks = self.sinks.iter_mut().map(|sink| &mut sink.device);
                sinks.filter(|sink| Some(sink.index) == used).collect()
            }
            Source::Microphone => self.microphone.iter_mut().collect(),
            Source::App(name) => self
                .streams
                .iter_mut()
                .filter(|stream| stream.app == *name)
                .map(|stream| &mut stream.device)
                .collect(),
        }
    }

    pub(super) async fn apply(
        &mut self,
        pulse: &mut Pulse,
        change: &Change,
    ) -> Result<(), PulseError> {
        let source = match change {
            Change::SetVolume(source, _)
            | Change::StepVolume(source, _)
            | Change::Toggle(source) => source,
            Change::UseOutput(id) => return self.use_output(pulse, id.as_deref()).await,
        };
        let devices = self.of(source);
        let Some(now) = devices.iter().map(|device| device.level()).reduce(together) else {
            return Ok(());
        };
        let next = after(now, change);
        for device in devices {
            if !matches!(change, Change::Toggle(_)) {
                device.set_volume(pulse, next.volume).await?;
            }
            if device.muted != next.muted {
                device.set_muted(pulse, next.muted).await?;
            }
        }
        Ok(())
    }

    async fn use_output(&mut self, pulse: &mut Pulse, id: Option<&str>) -> Result<(), PulseError> {
        let Some(sink) = self.wanted(id) else {
            return Ok(());
        };
        let Ok(name) = CString::new(sink.output.id.as_str()) else {
            return Ok(());
        };
        let index = sink.device.index;
        if accepted(pulse.order(&Command::SetDefaultSink(name)).await)? {
            self.used = Some(index);
        }
        Ok(())
    }
}

fn sink(info: SinkInfo) -> Sink {
    let id = info.name.to_string_lossy().into_owned();
    let description = info
        .description
        .map(|text| text.to_string_lossy().into_owned())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| id.clone());
    let name = text_of(&info.props, NICK).unwrap_or_else(|| description.clone());
    let port = info.ports.get(info.active_port);
    Sink {
        device: Device {
            what: What::Sink,
            index: info.index,
            volume: info.cvolume,
            muted: info.muted,
        },
        output: Output {
            id,
            name,
            description,
        },
        is_plugged: port.is_none_or(|port| port.available != PortAvailable::No),
    }
}

/// Nothing for what has no volume of its own or tells no name.
fn stream(info: &SinkInputInfo) -> Option<Stream> {
    let app = text_of(&info.props, Prop::ApplicationName.to_c_str())
        .or_else(|| text_of(&info.props, Prop::ApplicationProcessBinary.to_c_str()))
        .filter(|app| app != OURSELVES)?;
    let device = Device {
        what: What::Stream,
        index: info.index,
        volume: info.cvolume,
        muted: info.muted,
    };
    info.has_volume.then_some(Stream { app, device })
}

fn text_of(properties: &Props, key: &CStr) -> Option<String> {
    let text = CStr::from_bytes_until_nul(properties.get_bytes(key)?).ok()?;
    let text = text.to_string_lossy();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// How several sounds of one app look as one.
fn together(one: Level, other: Level) -> Level {
    Level {
        volume: one.volume.max(other.volume),
        muted: one.muted && other.muted,
    }
}

/// A device can be gone by the time we ask about it. And what cannot be understood of one thing
/// must not take the others away.
fn read_or_nothing<T>(answer: Result<T, PulseError>) -> Result<Option<T>, PulseError> {
    match answer {
        Ok(read) => Ok(Some(read)),
        Err(PulseError::Refused(_)) => Ok(None),
        Err(PulseError::Nonsense(error)) => {
            tracing::warn!(error, "cannot read a part of the sound");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// How a device should be after a change.
fn after(now: Level, change: &Change) -> Level {
    let volume = match *change {
        Change::Toggle(_) => {
            return Level {
                muted: !now.muted,
                ..now
            };
        }
        Change::SetVolume(_, volume) if volume.is_finite() => volume.clamp(0.0, 1.0),
        // A device that is amplified already does not jump back to 100 %.
        Change::StepVolume(_, step) if step.is_finite() => {
            (now.volume + step).clamp(0.0, now.volume.max(1.0))
        }
        Change::SetVolume(..) | Change::StepVolume(..) | Change::UseOutput(_) => return now,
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
    fn changes_build_on_each_other() {
        let set = |volume| Change::SetVolume(Source::Output, volume);
        let step = |step| Change::StepVolume(Source::Output, step);
        let level = |volume, muted| Level { volume, muted };
        let muted = level(0.5, true);
        assert_eq!(after(muted, &set(0.3)), level(0.3, false));
        assert_eq!(after(muted, &set(0.0)), level(0.0, true));
        assert_eq!(after(muted, &set(4.0)), level(1.0, false));
        assert_eq!(
            after(muted, &Change::Toggle(Source::Output)),
            level(0.5, false)
        );
        assert_eq!(after(muted, &step(-0.75)), level(0.0, true));
        let amplified = level(1.5, false);
        assert_eq!(after(amplified, &step(0.5)), amplified);
        assert_eq!(after(amplified, &step(-0.5)), level(1.0, false));
    }

    #[test]
    fn nonsense_changes_nothing() {
        let now = Level {
            volume: 0.5,
            muted: true,
        };
        let set = |volume| Change::SetVolume(Source::Output, volume);
        let step = |step| Change::StepVolume(Source::Output, step);
        for change in [set(f32::NAN), step(f32::NAN), step(f32::INFINITY)] {
            assert_eq!(after(now, &change), now, "{change:?}");
        }
        assert_eq!(after(now, &set(-1.0)).volume, 0.0);
    }

    #[test]
    fn placeholders_are_no_devices() {
        let name = |name: &str| real(Some(CString::new(name).unwrap()));
        assert_eq!(name("@DEFAULT_SINK@"), None);
        assert_eq!(name("auto_null"), None);
        assert!(name("alsa_output.pci").is_some());
    }

    #[test]
    fn the_next_output_is_one_that_can_be_heard() {
        let sink = |index, is_plugged| Sink {
            device: Device {
                what: What::Sink,
                index,
                volume: channels(&[0.5]),
                muted: false,
            },
            output: Output {
                id: format!("sink-{index}"),
                name: String::new(),
                description: String::new(),
            },
            is_plugged,
        };
        let mut devices = Devices {
            sinks: vec![sink(1, true), sink(2, false), sink(5, true)],
            used: Some(1),
            microphone: None,
            streams: Vec::new(),
        };
        let next = |devices: &Devices| devices.wanted(None).map(|sink| sink.device.index);
        assert_eq!(next(&devices), Some(5));
        devices.used = Some(5);
        assert_eq!(next(&devices), Some(1), "around");
        devices.used = None;
        assert_eq!(next(&devices), Some(1));
        let chosen = devices.wanted(Some("sink-2")).unwrap();
        assert_eq!(chosen.device.index, 2, "also if nothing seems plugged in");
        assert!(devices.wanted(Some("gone")).is_none());
        devices.sinks.truncate(1);
        devices.used = Some(1);
        assert_eq!(next(&devices), None, "there is no other");
    }

    #[test]
    fn an_app_is_as_loud_as_its_loudest_sound() {
        let stream = |app: &str, volume, muted| Stream {
            app: app.to_owned(),
            device: Device {
                what: What::Stream,
                index: 0,
                volume: channels(&[volume]),
                muted,
            },
        };
        let devices = Devices {
            sinks: Vec::new(),
            used: None,
            microphone: None,
            streams: vec![
                stream("Player", 0.5, true),
                stream("Player", 0.25, false),
                stream("Game", 1.0, true),
            ],
        };
        let apps = devices.sound().apps;
        let level = |volume, muted| Level { volume, muted };
        assert_eq!(apps["Player"], level(0.5, false));
        assert_eq!(apps["Game"], level(1.0, true));
    }
}
