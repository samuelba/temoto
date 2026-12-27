//! The sound of a countdown that ended. It is computed, so there is no file to find or license.

use std::f32::consts::TAU;
use std::ffi::CString;
use std::path::Path;

use super::pulse::{Pulse, PulseError};
use pulseaudio::protocol::stream::BufferAttr;
use pulseaudio::protocol::{
    ChannelMap, ChannelVolume, Command, CreatePlaybackStreamReply, DEFAULT_SINK,
    PlaybackStreamParams, Prop, Props, SampleFormat, SampleSpec, Volume,
};

const RATE: u16 = 44_100;
/// When each note starts, in seconds, and its pitch.
const NOTES: [(f32, f32); 3] = [(0.0, 659.26), (0.18, 830.61), (0.36, 987.77)];
/// How often the notes are played, and how far apart.
const TIMES: u16 = 3;
const APART: f32 = 1.2;
const LOUDNESS: f32 = 0.22;

/// Plays it on the default output, at its volume.
pub(super) async fn play(socket: &Path) -> Result<(), PulseError> {
    let sound = samples();
    let length = u32::try_from(sound.len()).unwrap_or(u32::MAX);
    let mut volume = ChannelVolume::empty();
    volume.push(Volume::NORM);
    let mut properties = Props::new();
    properties.set(Prop::MediaName, CString::from(c"Countdown"));
    properties.set(Prop::MediaRole, CString::from(c"event"));
    // The whole sound fits into the buffer, so nobody has to ask for the rest of it.
    let stream = Command::CreatePlaybackStream(PlaybackStreamParams {
        sample_spec: SampleSpec {
            format: SampleFormat::S16Le,
            channels: 1,
            sample_rate: u32::from(RATE),
        },
        channel_map: ChannelMap::mono(),
        sink_name: Some(DEFAULT_SINK.to_owned()),
        buffer_attr: BufferAttr {
            max_length: length,
            target_length: length,
            pre_buffering: 0,
            minimum_request_length: u32::MAX,
            ..BufferAttr::default()
        },
        cvolume: Some(volume),
        props: properties,
        ..PlaybackStreamParams::default()
    });
    let mut pulse = Pulse::connect(socket).await?;
    let created: CreatePlaybackStreamReply = pulse.ask(&stream).await?;
    pulse.play(created.channel, &sound).await?;
    pulse.finish(created.channel).await
}

/// One channel of 16-bit samples.
fn samples() -> Vec<u8> {
    let seconds = f32::from(TIMES) * APART;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a few seconds"
    )]
    let count = (seconds * f32::from(RATE)) as u32;
    (0..count)
        .flat_map(|index| {
            #[expect(clippy::cast_precision_loss, reason = "a few seconds")]
            let at = index as f32 / f32::from(RATE) % APART;
            let sum: f32 = NOTES
                .iter()
                .map(|(from, pitch)| note(at - from, *pitch))
                .sum();
            #[expect(clippy::cast_possible_truncation, reason = "within -1 and 1")]
            let sample = (sum.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
            sample.to_le_bytes()
        })
        .collect()
}

/// A struck bell: loud at once, then fading.
fn note(at: f32, pitch: f32) -> f32 {
    if at < 0.0 {
        return 0.0;
    }
    let attack = (at / 0.005).min(1.0);
    let tone = (TAU * pitch * at).sin() + 0.3 * (TAU * 2.0 * pitch * at).sin();
    LOUDNESS * attack * (-5.0 * at).exp() * tone
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_heard_fades_and_never_clips() {
        let samples: Vec<i16> = samples()
            .as_chunks()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair))
            .collect();
        let loudest = |part: &[i16]| part.iter().map(|value| value.unsigned_abs()).max();
        let (start, end) = (&samples[..RATE.into()], &samples[samples.len() - 100..]);
        assert!(loudest(start) > Some(5_000));
        assert!(loudest(&samples) < Some(i16::MAX.unsigned_abs()));
        assert!(loudest(end) < Some(500), "it would end with a click");
    }
}
