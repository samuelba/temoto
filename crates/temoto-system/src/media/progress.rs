//! How far a player has got, and going somewhere else.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use zbus::{Connection, ObjectPath, OwnedVariant, Variant};

use super::{PATH, PLAYER, all_properties, metadata, text};

/// Longer ones are streams that say so because they never end.
const LONGEST: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const SHORTEST: Duration = Duration::from_secs(1);
/// How far apart two answers may be and still mean the same, as some players count in seconds.
const SAME: Duration = Duration::from_secs(1);
const FASTEST: f64 = 16.0;
/// Stands for no track where there should be one.
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

/// Players do not say when time passes, so it is counted on from when they were asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// Where it was when the player was asked.
    pub position: Duration,
    pub length: Duration,
    /// How fast it plays: 1 is normal, and 0 while it does not play.
    pub speed: f32,
    pub can_seek: bool,
    pub asked: Instant,
}

impl Progress {
    pub(super) fn read(properties: &HashMap<String, OwnedVariant>, playing: bool) -> Option<Self> {
        let length = metadata(properties).get("mpris:length").and_then(time)?;
        let position = properties.get("Position").and_then(time)?;
        let speed = match properties.get("Rate").map(|rate| &**rate) {
            Some(Variant::F64(rate)) if rate.is_finite() => rate.clamp(0.0, FASTEST),
            _ => 1.0,
        };
        let can_seek = matches!(
            properties.get("CanSeek").map(|value| &**value),
            Some(Variant::Bool(true))
        );
        #[expect(clippy::cast_possible_truncation, reason = "small")]
        let speed = if playing { speed as f32 } else { 0.0 };
        (SHORTEST..=LONGEST).contains(&length).then(|| Self {
            position: position.min(length),
            length,
            speed,
            can_seek,
            asked: Instant::now(),
        })
    }

    pub fn position_at(&self, now: Instant) -> Duration {
        let passed = now.saturating_duration_since(self.asked);
        (self.position + passed.mul_f32(self.speed)).min(self.length)
    }

    /// The answer before, if this one only confirms it.
    pub(super) fn or_before(self, before: Option<Self>) -> Self {
        let is_same = |before: &Self| {
            let same = Self {
                position: self.position,
                asked: self.asked,
                ..*before
            };
            let apart = before.position_at(self.asked).abs_diff(self.position);
            same == self && apart < SAME
        };
        before.filter(is_same).unwrap_or(self)
    }
}

/// Players count in microseconds, and not all with the type that they should.
fn time(value: &OwnedVariant) -> Option<Duration> {
    let micros = match &**value {
        Variant::I64(micros) => u64::try_from(*micros).ok()?,
        Variant::U64(micros) => *micros,
        Variant::I32(micros) => u64::try_from(*micros).ok()?,
        Variant::U32(micros) => u64::from(*micros),
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "stops at the largest and at zero"
        )]
        Variant::F64(micros) => *micros as u64,
        _ => return None,
    };
    Some(Duration::from_micros(micros))
}

/// Goes to a share of the whole length, from 0 to 1.
pub(super) async fn seek(bus: &Connection, player: &str, share: f32) -> zbus::Result<()> {
    let properties = all_properties(bus, player).await?;
    let Some(progress) = Progress::read(&properties, false).filter(|now| now.can_seek) else {
        return Ok(());
    };
    let micros = |time: Duration| i64::try_from(time.as_micros()).unwrap_or(i64::MAX);
    let wanted = micros(progress.length.mul_f32(share.clamp(0.0, 1.0)));
    let track = metadata(&properties)
        .get("mpris:trackid")
        .map(|id| text(id));
    let track = track.filter(|id| id != NO_TRACK);
    if let Some(track) = track.and_then(|id| ObjectPath::try_from(id).ok()) {
        let there = (track, wanted);
        bus.call_method(Some(player), PATH, Some(PLAYER), "SetPosition", &there)
            .await?;
    } else {
        let by = wanted - micros(progress.position);
        bus.call_method(Some(player), PATH, Some(PLAYER), "Seek", &by)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(position: i64, length: i64, playing: bool) -> Option<Progress> {
        let owned = |value: Variant<'static>| OwnedVariant::try_from(value).unwrap();
        let metadata = HashMap::from([("mpris:length", Variant::I64(length))]);
        let properties = HashMap::from([
            ("Metadata".to_owned(), owned(metadata.into())),
            ("Position".to_owned(), owned(position.into())),
            ("Rate".to_owned(), owned(1.5.into())),
        ]);
        Progress::read(&properties, playing)
    }

    #[test]
    fn time_passes_while_it_plays() {
        let playing = read(10_000_000, 60_000_000, true).unwrap();
        assert!(!playing.can_seek);
        let later = |seconds| playing.position_at(playing.asked + Duration::from_secs(seconds));
        assert_eq!(later(0), Duration::from_secs(10));
        assert_eq!(later(20), Duration::from_secs(40));
        assert_eq!(later(999), Duration::from_secs(60), "never beyond the end");
        let paused = read(10_000_000, 60_000_000, false).unwrap();
        let later = paused.asked + Duration::from_secs(20);
        assert_eq!(paused.position_at(later), Duration::from_secs(10));
    }

    #[test]
    fn streams_have_no_progress() {
        for length in [0, -1, i64::MAX] {
            assert_eq!(read(5, length, true), None, "{length}");
        }
    }

    #[test]
    fn an_answer_that_says_the_same_changes_nothing() {
        let first = read(10_000_000, 60_000_000, true).unwrap();
        let again = |position, length, playing| {
            let now = read(position, length, playing).unwrap();
            now.or_before(Some(first)) == first
        };
        assert!(again(10_400_000, 60_000_000, true));
        assert!(!again(30_000_000, 60_000_000, true), "someone sought");
        assert!(!again(10_400_000, 70_000_000, true), "another track");
        assert!(!again(10_400_000, 60_000_000, false), "it was paused");
    }
}
