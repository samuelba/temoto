//! Messages over an encrypted stream.

use bytes::Bytes;
use futures_util::{SinkExt as _, StreamExt as _};
use temoto_protocol::{Codec, Frame, FrameError, Message};
use tokio::io::{AsyncWriteExt as _, ReadHalf, WriteHalf};
use tokio_util::codec::{FramedRead, FramedWrite};

use crate::ByteStream;

#[derive(Debug, thiserror::Error)]
pub enum WireError {
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error("a message makes no sense: {0}")]
    Message(#[from] serde_json::Error),
    #[error("a message came at the wrong time")]
    Unexpected,
}

/// What arrived: a message or a picture.
#[derive(Debug, PartialEq)]
pub enum Heard<M> {
    Message(M),
    Blob(temoto_protocol::BlobId, Bytes),
}

#[derive(Debug)]
pub struct Wire<S> {
    pub(crate) ear: Ear<S>,
    pub(crate) mouth: Mouth<S>,
}

/// The half of a [`Wire`] that listens.
#[derive(Debug)]
pub struct Ear<S>(FramedRead<ReadHalf<S>, Codec>);

/// The half of a [`Wire`] that speaks.
#[derive(Debug)]
pub struct Mouth<S>(FramedWrite<WriteHalf<S>, Codec>);

impl<S: ByteStream> Wire<S> {
    pub fn new(stream: S, codec: Codec) -> Self {
        let (read, write) = tokio::io::split(stream);
        Self {
            ear: Ear(FramedRead::new(read, codec)),
            mouth: Mouth(FramedWrite::new(write, codec)),
        }
    }

    pub async fn hear<M: Message>(&mut self) -> Result<Option<Heard<M>>, WireError> {
        self.ear.hear().await
    }

    pub async fn say(&mut self, message: &impl Message) -> Result<(), WireError> {
        self.mouth.say(message).await
    }

    pub async fn send(&mut self, frames: impl IntoIterator<Item = Frame>) -> Result<(), WireError> {
        self.mouth.send(frames).await
    }

    /// Tells the other side that nothing more comes.
    pub async fn close(&mut self) -> Result<(), WireError> {
        let stream = self.mouth.0.get_mut();
        Ok(stream.shutdown().await.map_err(FrameError::from)?)
    }
}

impl<S: ByteStream> Ear<S> {
    /// The next thing the other side says, or nothing once it closed the connection. Can be
    /// cancelled without losing anything.
    pub async fn hear<M: Message>(&mut self) -> Result<Option<Heard<M>>, WireError> {
        match self.0.next().await.transpose()? {
            None => Ok(None),
            Some(Frame::Message(json)) => Ok(Some(Heard::Message(M::from_json(&json)?))),
            Some(Frame::Blob(id, bytes)) => Ok(Some(Heard::Blob(id, bytes))),
        }
    }
}

impl<S: ByteStream> Mouth<S> {
    pub async fn say(&mut self, message: &impl Message) -> Result<(), WireError> {
        self.send([message.to_frame()?]).await
    }

    pub async fn send(&mut self, frames: impl IntoIterator<Item = Frame>) -> Result<(), WireError> {
        for frame in frames {
            self.0.feed(frame).await?;
        }
        Ok(self.0.flush().await?)
    }
}
