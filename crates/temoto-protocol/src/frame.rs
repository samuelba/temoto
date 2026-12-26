//! Frames: a length, a kind, and either a JSON message or a picture.

use std::io;

use bytes::{Buf as _, BufMut as _, Bytes, BytesMut};
use tokio_util::codec::{Decoder, Encoder};

use crate::hex::Hex;

/// The largest message, in bytes. The largest layout a deck allows stays below.
pub const MAX_MESSAGE: usize = 4 * 1024 * 1024;
/// The largest picture, in bytes.
pub const MAX_BLOB: usize = 2 * 1024 * 1024;

const LENGTH: usize = 4;
const KIND: usize = 1;
const MESSAGE: u8 = 1;
const BLOB: u8 = 2;

/// Names a picture by its content, so a phone asks for each only once.
pub type BlobId = Hex<16>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// One JSON message.
    Message(Bytes),
    /// A picture as a PNG file.
    Blob(BlobId, Bytes),
}

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("the connection broke: {0}")]
    Io(#[from] io::Error),
    #[error("a frame of {0} bytes is too large")]
    TooLarge(usize),
    #[error("a frame is too short")]
    TooShort,
    #[error("a frame has the unknown kind {0}")]
    UnknownKind(u8),
}

/// Cuts a byte stream into frames and back.
#[derive(Debug, Clone, Copy)]
pub struct Codec {
    accepts: usize,
}

impl Default for Codec {
    fn default() -> Self {
        Self {
            accepts: usize::MAX,
        }
    }
}

impl Codec {
    /// Refuses incoming frames with a longer body, for a peer that is not trusted yet or has
    /// nothing large to say.
    pub const fn accepting(longest: usize) -> Self {
        Self { accepts: longest }
    }
}

/// The longest body, after the length and the kind, of a kind of frame.
fn longest(kind: u8) -> Result<usize, FrameError> {
    match kind {
        MESSAGE => Ok(MAX_MESSAGE),
        BLOB => Ok(BlobId::LEN + MAX_BLOB),
        kind => Err(FrameError::UnknownKind(kind)),
    }
}

impl Decoder for Codec {
    type Item = Frame;
    type Error = FrameError;

    fn decode(&mut self, source: &mut BytesMut) -> Result<Option<Frame>, FrameError> {
        if source.len() < LENGTH + KIND {
            return Ok(None);
        }
        let length = (&source[..LENGTH]).get_u32() as usize;
        let body = length.checked_sub(KIND).ok_or(FrameError::TooShort)?;
        // Judged before the rest arrives, so a peer cannot make us buffer without bounds.
        if body > longest(source[LENGTH])?.min(self.accepts) {
            return Err(FrameError::TooLarge(length));
        }
        let whole = LENGTH + length;
        if source.len() < whole {
            source.reserve(whole - source.len());
            return Ok(None);
        }
        let mut frame = source.split_to(whole).freeze();
        frame.advance(LENGTH);
        let kind = frame.get_u8();
        if kind == MESSAGE {
            return Ok(Some(Frame::Message(frame)));
        }
        if frame.len() < BlobId::LEN {
            return Err(FrameError::TooShort);
        }
        let mut id = [0; BlobId::LEN];
        frame.copy_to_slice(&mut id);
        Ok(Some(Frame::Blob(Hex(id), frame)))
    }
}

impl Encoder<Frame> for Codec {
    type Error = FrameError;

    fn encode(&mut self, frame: Frame, target: &mut BytesMut) -> Result<(), FrameError> {
        let (kind, id, bytes) = match &frame {
            Frame::Message(bytes) => (MESSAGE, None, bytes),
            Frame::Blob(id, bytes) => (BLOB, Some(id), bytes),
        };
        let body = bytes.len() + id.map_or(0, |_| BlobId::LEN);
        let length = KIND + body;
        if body > longest(kind)? {
            return Err(FrameError::TooLarge(length));
        }
        let prefix = u32::try_from(length).map_err(|_| FrameError::TooLarge(length))?;
        target.reserve(LENGTH + length);
        target.put_u32(prefix);
        target.put_u8(kind);
        if let Some(id) = id {
            target.put_slice(&id.0);
        }
        target.put_slice(bytes);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> [Frame; 3] {
        [
            Frame::Message(Bytes::from_static(b"{}")),
            Frame::Blob(Hex([7; 16]), Bytes::from_static(b"picture")),
            Frame::Blob(Hex([8; 16]), Bytes::new()),
        ]
    }

    #[test]
    fn frames_survive_arriving_byte_by_byte() {
        let mut wire = BytesMut::new();
        for frame in frames() {
            Codec::default().encode(frame, &mut wire).unwrap();
        }
        let (mut arrived, mut decoded) = (BytesMut::new(), Vec::new());
        for byte in wire {
            arrived.put_u8(byte);
            decoded.extend(Codec::default().decode(&mut arrived).unwrap());
        }
        assert_eq!(decoded, frames());
        assert!(arrived.is_empty());
    }

    #[test]
    fn the_layout_on_the_wire_is_fixed() {
        let mut wire = BytesMut::new();
        Codec::default()
            .encode(Frame::Message(Bytes::from_static(b"{}")), &mut wire)
            .unwrap();
        assert_eq!(&wire[..], [0, 0, 0, 3, 1, b'{', b'}']);
    }

    #[test]
    fn oversized_frames_are_refused_before_they_arrive() {
        for (kind, limit) in [(MESSAGE, MAX_MESSAGE), (BLOB, BlobId::LEN + MAX_BLOB)] {
            let mut wire = BytesMut::new();
            wire.put_u32(u32::try_from(limit + KIND + 1).unwrap());
            wire.put_u8(kind);
            assert!(matches!(
                Codec::default().decode(&mut wire),
                Err(FrameError::TooLarge(_))
            ));
        }
        let large = Frame::Message(Bytes::from(vec![0; MAX_MESSAGE + 1]));
        assert!(matches!(
            Codec::default().encode(large, &mut BytesMut::new()),
            Err(FrameError::TooLarge(_))
        ));
    }

    #[test]
    fn a_stranger_gets_a_lower_limit() {
        let mut wire = BytesMut::from(&[0, 0, 0, 12, MESSAGE][..]);
        assert!(matches!(
            Codec::accepting(10).decode(&mut wire),
            Err(FrameError::TooLarge(12))
        ));
        assert!(matches!(Codec::accepting(11).decode(&mut wire), Ok(None)));
    }

    #[test]
    fn nonsense_is_refused() {
        let decode = |bytes: &[u8]| Codec::default().decode(&mut BytesMut::from(bytes));
        assert!(matches!(
            decode(&[0, 0, 0, 0, 1]),
            Err(FrameError::TooShort)
        ));
        assert!(matches!(
            decode(&[0, 0, 0, 1, 9]),
            Err(FrameError::UnknownKind(9))
        ));
        assert!(matches!(
            decode(&[0, 0, 0, 3, BLOB, 1, 2]),
            Err(FrameError::TooShort)
        ));
        assert!(matches!(decode(&[0, 0, 0]), Ok(None)));
    }
}
