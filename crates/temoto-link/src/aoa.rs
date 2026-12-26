//! USB through the Android Open Accessory protocol: the desktop asks a plugged-in phone to treat
//! it as an accessory, the phone reconnects under Google's vendor ID, and two bulk endpoints
//! carry bytes both ways. The phone needs no USB debugging.
//!
//! <https://source.android.com/docs/core/interaction/accessories/aoa>

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use nusb::descriptors::TransferType;
use nusb::io::{EndpointRead, EndpointWrite};
use nusb::transfer::{Bulk, ControlIn, ControlOut, ControlType, Direction, In, Out, Recipient};
use nusb::{Device, DeviceInfo, ErrorKind};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Instant;

const GOOGLE: u16 = 0x18d1;
/// Accessory mode, alone and together with USB debugging.
const ACCESSORY_PRODUCTS: [u16; 2] = [0x2d00, 0x2d01];

const GET_PROTOCOL: u8 = 51;
const SEND_STRING: u8 = 52;
const START: u8 = 53;

/// What the phone matches against its `accessory_filter.xml`, by string index.
const STRINGS: [(u16, &str); 5] = [
    (0, "Samuel Bachmann"),
    (1, "Temoto"),
    // Android asks "Open Temoto to handle your desktop?"
    (2, "your desktop"),
    (3, "1"),
    (4, "https://samuelba.dev/temoto"),
];

const CONTROL_TIMEOUT: Duration = Duration::from_secs(1);
/// How long udev may take to let the user at a phone that just reappeared.
const ALLOWED_WITHIN: Duration = Duration::from_secs(3);
const ALLOWED_POLL: Duration = Duration::from_millis(50);
const WRITE_SIZE: usize = 16 * 1024;
const READS_IN_FLIGHT: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum AoaError {
    #[error("Linux does not let Temoto use this phone over USB yet")]
    NotAllowed,
    #[error("this device does not support Android accessories")]
    Unsupported,
    #[error("the phone was unplugged")]
    Gone,
    #[error("USB: {0}")]
    Usb(String),
}

impl From<nusb::Error> for AoaError {
    fn from(error: nusb::Error) -> Self {
        match error.kind() {
            ErrorKind::PermissionDenied => Self::NotAllowed,
            ErrorKind::Disconnected | ErrorKind::NotFound => Self::Gone,
            _ => Self::Usb(error.to_string()),
        }
    }
}

impl From<io::Error> for AoaError {
    fn from(error: io::Error) -> Self {
        Self::Usb(error.to_string())
    }
}

impl From<nusb::transfer::TransferError> for AoaError {
    fn from(error: nusb::transfer::TransferError) -> Self {
        match error {
            nusb::transfer::TransferError::Disconnected => Self::Gone,
            nusb::transfer::TransferError::Stall => Self::Unsupported,
            error => Self::Usb(error.to_string()),
        }
    }
}

/// Whether a device is a phone already in accessory mode.
pub fn is_accessory(vendor: u16, product: u16) -> bool {
    vendor == GOOGLE && ACCESSORY_PRODUCTS.contains(&product)
}

/// Asks a phone to become an accessory host. It then disconnects and comes back as another
/// device, for which [`is_accessory`] holds.
pub async fn switch(info: &DeviceInfo) -> Result<(), AoaError> {
    let device = open_once_allowed(info).await?;
    if protocol(&device).await? == 0 {
        return Err(AoaError::Unsupported);
    }
    for (index, text) in STRINGS {
        let zero_terminated: Vec<u8> = text.bytes().chain([0]).collect();
        send(&device, SEND_STRING, index, &zero_terminated).await?;
    }
    send(&device, START, 0, &[]).await
}

async fn protocol(device: &Device) -> Result<u16, AoaError> {
    let answer = device
        .control_in(
            ControlIn {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request: GET_PROTOCOL,
                value: 0,
                index: 0,
                length: 2,
            },
            CONTROL_TIMEOUT,
        )
        .await?;
    <[u8; 2]>::try_from(answer.as_slice())
        .map(u16::from_le_bytes)
        .map_err(|_| AoaError::Unsupported)
}

async fn send(device: &Device, request: u8, index: u16, data: &[u8]) -> Result<(), AoaError> {
    device
        .control_out(
            ControlOut {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request,
                value: 0,
                index,
                data,
            },
            CONTROL_TIMEOUT,
        )
        .await?;
    Ok(())
}

/// Opens the byte stream to a phone in accessory mode.
pub async fn open(info: &DeviceInfo) -> Result<AoaStream, AoaError> {
    let device = open_once_allowed(info).await?;
    // With USB debugging on, interface 1 is adb's.
    let interface = device.claim_interface(0).await?;
    let descriptor = interface.descriptor().ok_or(AoaError::Gone)?;
    let bulk = |direction| {
        descriptor
            .endpoints()
            .find(|endpoint| {
                endpoint.transfer_type() == TransferType::Bulk && endpoint.direction() == direction
            })
            .map(|endpoint| endpoint.address())
            .ok_or(AoaError::Unsupported)
    };
    let input = interface.endpoint::<Bulk, In>(bulk(Direction::In)?)?;
    let output = interface.endpoint::<Bulk, Out>(bulk(Direction::Out)?)?;
    // One packet per transfer: older phones do not mark the end of a write that fills its last
    // packet, and a longer transfer would wait for more.
    let packet = input.max_packet_size();
    Ok(AoaStream {
        input: input.reader(packet).with_num_transfers(READS_IN_FLIGHT),
        output: output.writer(WRITE_SIZE),
        unfinished: false,
    })
}

/// Makes a phone leave accessory mode. It disconnects and comes back as itself.
pub async fn reset(info: &DeviceInfo) -> Result<(), AoaError> {
    match info.open().await?.reset().await.map_err(AoaError::from) {
        // It left before Linux could greet it again, which is the point.
        Err(AoaError::Gone) => Ok(()),
        outcome => outcome,
    }
}

async fn open_once_allowed(info: &DeviceInfo) -> Result<Device, AoaError> {
    let deadline = Instant::now() + ALLOWED_WITHIN;
    loop {
        match info.open().await.map_err(AoaError::from) {
            Err(AoaError::NotAllowed) if Instant::now() < deadline => {
                tokio::time::sleep(ALLOWED_POLL).await;
            }
            opened => return opened,
        }
    }
}

/// The bytes to and from a phone in accessory mode.
pub struct AoaStream {
    input: EndpointRead<Bulk>,
    output: EndpointWrite<Bulk>,
    /// Whether bytes were written since the last short packet.
    unfinished: bool,
}

impl AoaStream {
    /// Waits until the phone sent something, without taking it.
    pub async fn arrival(&mut self) -> io::Result<()> {
        self.input.fill_buf().await.map(|_| ())
    }

    /// Throws away what the phone sends, until it is quiet for a while.
    pub async fn drain(&mut self, quiet: Duration) -> io::Result<()> {
        while let Ok(arrived) = tokio::time::timeout(quiet, self.input.fill_buf()).await {
            let length = arrived?.len();
            self.input.consume(length);
        }
        Ok(())
    }
}

impl std::fmt::Debug for AoaStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AoaStream").finish_non_exhaustive()
    }
}

impl AsyncRead for AoaStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.input).poll_read(cx, buffer)
    }
}

impl AsyncWrite for AoaStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = ready!(Pin::new(&mut self.output).poll_write(cx, bytes))?;
        self.unfinished |= written > 0;
        Poll::Ready(Ok(written))
    }

    /// Ends with a short packet, which is what completes the phone's read.
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if std::mem::take(&mut self.unfinished) {
            self.output.submit_end();
        }
        Pin::new(&mut self.output).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.poll_flush(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_googles_accessory_ids_count() {
        assert!(is_accessory(0x18d1, 0x2d00));
        assert!(is_accessory(0x18d1, 0x2d01));
        assert!(!is_accessory(0x18d1, 0x4ee1));
        assert!(!is_accessory(0x04e8, 0x2d00));
    }

    #[test]
    fn strings_fit_the_protocol() {
        for (index, text) in STRINGS {
            assert!(index <= 5);
            assert!(text.len() < 256 && !text.contains('\0'), "{text}");
        }
    }
}
