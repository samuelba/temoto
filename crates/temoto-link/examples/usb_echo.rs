//! Tries TLS over USB with a real phone: lists the USB devices, or, given a phone's serial
//! number, switches it to accessory mode and echoes what the app sends.
//!
//! `cargo run -p temoto-link --example usb_echo -- [SERIAL]`

use std::time::{Duration, Instant};

use anyhow::{Context as _, bail};
use nusb::DeviceInfo;
use temoto_link::aoa;
use temoto_link::identity::Identity;
use temoto_link::tls::Acceptor;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const REAPPEARS_WITHIN: Duration = Duration::from_secs(10);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let Some(serial) = std::env::args().nth(1) else {
        for device in nusb::list_devices().await? {
            println!(
                "{:04x}:{:04x} {} {} serial={}",
                device.vendor_id(),
                device.product_id(),
                device.manufacturer_string().unwrap_or("?"),
                device.product_string().unwrap_or("?"),
                device.serial_number().unwrap_or("-"),
            );
        }
        return Ok(());
    };

    let phone = find(&serial)
        .await?
        .context("no USB device has that serial number")?;
    let phone = if is_accessory(&phone) {
        println!("already in accessory mode; plug the phone in again if the app does not start");
        phone
    } else {
        aoa::switch(&phone).await?;
        println!("asked the phone to switch");
        reappeared(&serial).await?
    };
    let stream = aoa::open(&phone).await?;
    println!("USB is open; waiting for the app");

    let (identity, _) = Identity::generate()?;
    let (mut stream, fingerprint) = Acceptor::new(&identity)?.accept(stream).await?;
    println!("TLS is up with {fingerprint}");

    let mut buffer = vec![0; 64 * 1024];
    let (mut echoed, started) = (0_usize, Instant::now());
    loop {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        stream.write_all(&buffer[..read]).await?;
        stream.flush().await?;
        echoed += read;
        println!("echoed {echoed} bytes after {:?}", started.elapsed());
    }
    Ok(())
}

fn is_accessory(device: &DeviceInfo) -> bool {
    aoa::is_accessory(device.vendor_id(), device.product_id())
}

async fn find(serial: &str) -> anyhow::Result<Option<DeviceInfo>> {
    Ok(nusb::list_devices()
        .await?
        .find(|device| device.serial_number() == Some(serial)))
}

async fn reappeared(serial: &str) -> anyhow::Result<DeviceInfo> {
    let deadline = Instant::now() + REAPPEARS_WITHIN;
    while Instant::now() < deadline {
        if let Some(device) = find(serial).await?.filter(is_accessory) {
            return Ok(device);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    bail!("the phone did not come back as an accessory");
}
