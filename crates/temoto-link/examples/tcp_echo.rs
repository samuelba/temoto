//! Echoes over TLS on a TCP port, for the Android tests: `cargo run -p temoto-link --example
//! tcp_echo -- 127.0.0.1:47811`. Serves one connection and ends.

use anyhow::Context as _;
use temoto_link::identity::Identity;
use temoto_link::tls::Acceptor;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let address = std::env::args().nth(1).context("give an address")?;
    let listener = tokio::net::TcpListener::bind(&address).await?;
    let (identity, _) = Identity::generate()?;
    let (stream, _) = listener.accept().await?;
    let (mut stream, phone) = Acceptor::new(&identity)?.accept(stream).await?;
    println!("phone {phone}");
    let (mut buffer, mut echoed) = (vec![0; 64 * 1024], 0_usize);
    loop {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        stream.write_all(&buffer[..read]).await?;
        stream.flush().await?;
        echoed += read;
    }
    println!("echoed {echoed} bytes");
    Ok(())
}
