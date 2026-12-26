//! Encrypted connections between the desktop and its phones, over whatever carries bytes.
//!
//! The desktop is always the TLS server and the phone the client, so on every transport the
//! phone speaks first.

pub mod aoa;
pub mod identity;
pub mod tls;

use tokio::io::{AsyncRead, AsyncWrite};

/// A connection's bytes, from Wi-Fi or USB.
pub trait ByteStream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> ByteStream for T {}
