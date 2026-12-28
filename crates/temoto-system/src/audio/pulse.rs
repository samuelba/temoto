//! One connection to the sound server.

use std::ffi::CString;
use std::io;
use std::path::Path;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use pulseaudio::protocol::{
    self, AuthParams, AuthReply, Command, CommandReply, CommandTag, MAX_VERSION, Prop, Props,
    ProtocolError, SetClientNameReply,
};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::UnixStream;
use tokio::time::timeout;

const ANSWERS_WITHIN: Duration = Duration::from_secs(5);
const PLAYS_WITHIN: Duration = Duration::from_secs(15);
/// Servers do not take sound in larger pieces.
const BLOCK: usize = 32 * 1024;
const DESCRIPTOR: usize = 20;
/// Where the kind of a message and its sequence number are, each after a one-byte type.
const KIND: usize = DESCRIPTOR + 1;
const SEQUENCE: usize = KIND + 5;
/// What an event is about, and in which way it changed.
const EVENT: usize = SEQUENCE + 5;
const ABOUT: u32 = 0x0f;
const SINK_INPUT: u32 = 0x02;
const SERVER: u32 = 0x07;
const WAY: u32 = 0x30;
const CHANGE: u32 = 0x10;
const MAX_MESSAGE: usize = 4 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub(super) enum PulseError {
    #[error("there is none")]
    Missing,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("it refused: {0}")]
    Refused(String),
    #[error("it makes no sense: {0}")]
    Nonsense(String),
    #[error("it does not answer")]
    Silent,
}

impl From<ProtocolError> for PulseError {
    fn from(error: ProtocolError) -> Self {
        match error {
            ProtocolError::ServerError(error) => Self::Refused(error.to_string()),
            error => Self::Nonsense(error.to_string()),
        }
    }
}

pub(super) struct Pulse {
    socket: UnixStream,
    arrived: BytesMut,
    version: u16,
    sequence: u32,
    changed: bool,
    devices_changed: bool,
}

impl Pulse {
    pub(super) async fn connect(path: &Path) -> Result<Self, PulseError> {
        let cookie = match pulseaudio::cookie_path_from_env() {
            Some(path) => tokio::fs::read(path).await.unwrap_or_default(),
            None => Vec::new(),
        };
        let mut pulse = Self {
            socket: UnixStream::connect(path).await?,
            arrived: BytesMut::new(),
            version: MAX_VERSION,
            sequence: 0,
            changed: false,
            devices_changed: false,
        };
        let auth: AuthReply = pulse
            .ask(&Command::Auth(AuthParams {
                version: MAX_VERSION,
                supports_shm: false,
                supports_memfd: false,
                cookie,
            }))
            .await?;
        pulse.version = auth.version.min(MAX_VERSION);
        let mut properties = Props::new();
        properties.set(Prop::ApplicationName, CString::from(c"Temoto"));
        pulse
            .ask::<SetClientNameReply>(&Command::SetClientName(properties))
            .await?;
        Ok(pulse)
    }

    /// Asks for something and returns it.
    pub(super) async fn ask<R: CommandReply>(
        &mut self,
        command: &Command,
    ) -> Result<R, PulseError> {
        let answer = self.request(command, ANSWERS_WITHIN).await?;
        Ok(protocol::read_reply_message(&mut &answer[..], self.version)?.1)
    }

    /// Asks for something that is only confirmed.
    pub(super) async fn order(&mut self, command: &Command) -> Result<(), PulseError> {
        let answer = self.request(command, ANSWERS_WITHIN).await?;
        protocol::read_ack_message(&mut &answer[..])?;
        Ok(())
    }

    /// Sends sound for a stream whose buffer has room for all of it.
    pub(super) async fn play(&mut self, stream: u32, sound: &[u8]) -> Result<(), PulseError> {
        let mut message = Vec::with_capacity(sound.len() + DESCRIPTOR);
        for part in sound.chunks(BLOCK) {
            protocol::write_memblock(&mut message, stream, part, 0)?;
        }
        Ok(self.socket.write_all(&message).await?)
    }

    /// Waits until a stream has played all it was sent.
    pub(super) async fn finish(&mut self, stream: u32) -> Result<(), PulseError> {
        let drain = Command::DrainPlaybackStream(stream);
        let answer = self.request(&drain, PLAYS_WITHIN).await?;
        protocol::read_ack_message(&mut &answer[..])?;
        Ok(())
    }

    /// Waits until the server says that something changed. Can be cancelled.
    pub(super) async fn changed(&mut self) -> Result<(), PulseError> {
        while !self.take_changed() {
            let message = self.message().await?;
            self.note(&message);
        }
        Ok(())
    }

    /// Whether something changed since the last time.
    pub(super) fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Whether devices came, went or became the default since the last time, rather than only
    /// getting louder or quieter.
    pub(super) fn take_devices_changed(&mut self) -> bool {
        std::mem::take(&mut self.devices_changed)
    }

    async fn request(&mut self, command: &Command, within: Duration) -> Result<Bytes, PulseError> {
        self.sequence = self.sequence.wrapping_add(1);
        let mut message = Vec::new();
        protocol::write_command_message(&mut message, self.sequence, command, self.version)?;
        let answered = async {
            self.socket.write_all(&message).await?;
            loop {
                let message = self.message().await?;
                self.note(&message);
                let answers = [CommandTag::Reply as u32, CommandTag::Error as u32];
                if answers.contains(&number(&message, KIND))
                    && number(&message, SEQUENCE) == self.sequence
                {
                    return Ok(message);
                }
            }
        };
        timeout(within, answered)
            .await
            .unwrap_or(Err(PulseError::Silent))
    }

    fn note(&mut self, message: &[u8]) {
        if number(message, KIND) == CommandTag::SubscribeEvent as u32 {
            let event = number(message, EVENT);
            self.changed = true;
            self.devices_changed |= match event & ABOUT {
                SERVER => true,
                // Apps start and stop playing all the time.
                SINK_INPUT => false,
                _ => event & WAY != CHANGE,
            };
        }
    }

    /// The next whole message. Can be cancelled without losing anything.
    async fn message(&mut self) -> Result<Bytes, PulseError> {
        loop {
            if self.arrived.len() >= DESCRIPTOR {
                let whole = DESCRIPTOR + number(&self.arrived, 0) as usize;
                if !(SEQUENCE + 4..=MAX_MESSAGE).contains(&whole) {
                    return Err(PulseError::Nonsense(format!("a message of {whole} bytes")));
                }
                if self.arrived.len() >= whole {
                    return Ok(self.arrived.split_to(whole).freeze());
                }
            }
            if self.socket.read_buf(&mut self.arrived).await? == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
            }
        }
    }
}

fn number(bytes: &[u8], at: usize) -> u32 {
    bytes
        .get(at..at + 4)
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0, u32::from_be_bytes)
}
