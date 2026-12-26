//! A desktop without the desktop, to try phones with: opens pairing, says yes to whatever digits
//! a phone shows, and prints what happens. Remembers nothing.
//!
//! `cargo run -p temoto-link --example desktop -- [SERIAL...]` with the phones to use over USB.

use temoto_link::hub::{Config, Event, Hub, usb_phones};
use temoto_link::identity::Identity;
use temoto_link::network::DEFAULT_PORT;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    println!("on USB: {:?}", usb_phones().await?);
    let (identity, _) = Identity::generate()?;
    let (hub, mut events) = Hub::start(Config {
        identity,
        name: "Example desktop".into(),
        app: env!("CARGO_PKG_VERSION").into(),
        port: DEFAULT_PORT,
        announce: true,
        paired: [].into(),
        usb: std::env::args().skip(1).collect(),
    })
    .await?;
    let offer = hub.open_pairing()?;
    println!("listening at {:?}, port {}", offer.addresses, offer.port);
    loop {
        let event = tokio::select! {
            Some(event) = events.recv() => event,
            _ = tokio::signal::ctrl_c() => break,
        };
        println!("{event:?}");
        if let Event::Compare { digits, .. } = event {
            hub.answer(digits, true);
        }
    }
    println!("giving the phones back to file transfer");
    hub.shut_down().await;
    Ok(())
}
