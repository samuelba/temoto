//! Prints what Temoto sees on this computer, for a few seconds. Changes nothing.

use std::time::Duration;

use temoto_deck::{IconSource, Metric};
use temoto_system::audio::Audio;
use temoto_system::media::Media;
use temoto_system::metrics::Meter;
use temoto_system::{apps, art, battery, icons};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let audio = Audio::start();
    let media = Media::start();
    let mut meter = Meter::default();
    let rates = [Metric::Cpu, Metric::Network, Metric::DiskActivity];
    for metric in &rates {
        meter.read(&metric.clone().into());
    }
    tokio::time::sleep(Duration::from_secs(1)).await;

    println!("{:?}", *audio.sound().borrow());
    let players = media.players().borrow().clone();
    for name in players.names() {
        println!("player {name}");
    }
    if let Some(url) = players.pick(None).and_then(|now| now.track.art.clone()) {
        println!("cover: {:?}", art::load(url).await.map(|png| png.len()));
    }
    for metric in [
        Metric::Cpu,
        Metric::CpuTemperature,
        Metric::Memory,
        Metric::Gpu,
        Metric::GpuMemory,
        Metric::GpuTemperature,
        Metric::Network,
        Metric::DiskActivity,
        Metric::DiskSpace,
        Metric::Fan,
    ] {
        println!("{metric:?}: {:?}", meter.read(&metric.clone().into()));
    }
    println!("{:#?}", meter.choices());
    println!(
        "{:?}",
        battery::all(&zbus::Connection::system().await?).await?
    );

    let icons = icons::Icons::of_desktop();
    let apps = apps::installed();
    let missing: Vec<_> = apps
        .iter()
        .filter_map(|app| {
            let drawn = icons.draw(&IconSource::App(app.id.clone()));
            drawn.err().map(|error| format!("{} ({error})", app.id))
        })
        .collect();
    println!("{} apps, without an icon: {missing:?}", apps.len());
    Ok(())
}
