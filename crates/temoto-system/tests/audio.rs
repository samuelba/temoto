//! Controls a real `PipeWire`, but one of its own without any hardware, so that nobody's volume
//! changes. Needs the programs of `PipeWire` and `WirePlumber`: run with `--ignored`.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use temoto_system::audio::{Audio, Change, Sound};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

struct Server(Vec<Child>);

impl Server {
    fn start(folder: &Path) -> Self {
        let run = |program: &str, options: &[&str]| {
            Command::new(program)
                .args(options)
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_DISPLAY")
                .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
                .env("XDG_RUNTIME_DIR", folder)
                .env("XDG_STATE_HOME", folder)
                .env("XDG_CONFIG_HOME", folder)
                .env("PIPEWIRE_RUNTIME_DIR", folder)
                .env("PULSE_RUNTIME_PATH", folder.join("pulse"))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("PipeWire is installed")
        };
        let mut programs = vec![run("pipewire", &[])];
        std::thread::sleep(Duration::from_millis(300));
        programs.push(run("wireplumber", &["--profile", "policy"]));
        programs.push(run("pipewire-pulse", &[]));
        Self(programs)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        for program in self.0.iter_mut().rev() {
            let _ = program.kill();
            let _ = program.wait();
        }
    }
}

fn pactl(folder: &Path, options: &[&str]) -> bool {
    Command::new("pactl")
        .arg(format!("--server=unix:{}/pulse/native", folder.display()))
        .args(options)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

async fn until(sound: &mut watch::Receiver<Sound>, what: &str, right: impl Fn(&Sound) -> bool) {
    let waited = timeout(Duration::from_secs(5), sound.wait_for(|now| right(now)))
        .await
        .map(|now| now.is_ok());
    assert_eq!(waited, Ok(true), "{what}: {:?}", *sound.borrow());
}

fn is_at(sound: &Sound, volume: f32, muted: bool) -> bool {
    sound
        .output
        .is_some_and(|now| (now.volume - volume).abs() < 0.005 && now.muted == muted)
}

fn is_heard(sound: &Sound) -> Option<bool> {
    sound.microphone.map(|now| !now.muted)
}

/// Asks until it works: a new device takes a moment to be known everywhere.
async fn eventually(folder: &Path, options: &[&str]) {
    for _ in 0..50 {
        if pactl(folder, options) {
            return;
        }
        sleep(Duration::from_millis(100)).await;
    }
    panic!("pactl {options:?} keeps failing");
}

async fn started(folder: &Path) -> Server {
    let server = Server::start(folder);
    for _ in 0..50 {
        if pactl(folder, &["info"]) {
            break;
        }
        sleep(Duration::from_millis(100)).await;
    }
    server
}

#[tokio::test]
#[ignore = "starts a sound server"]
async fn a_real_sound_server_is_controlled() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    let server = started(&path).await;
    let audio = Audio::at(path.join("pulse/native"));
    let mut sound = audio.sound();

    let sink = ["load-module", "module-null-sink", "sink_name=speakers"];
    assert!(pactl(&path, &sink));
    eventually(&path, &["set-default-sink", "speakers"]).await;
    until(&mut sound, "a new device", |now| now.output.is_some()).await;
    assert_eq!(
        sound.borrow().microphone,
        None,
        "a monitor is no microphone"
    );

    let source = [
        "load-module",
        "module-null-sink",
        "media.class=Audio/Source/Virtual",
        "sink_name=mic",
    ];
    assert!(pactl(&path, &source));
    eventually(&path, &["set-default-source", "mic"]).await;
    until(&mut sound, "a microphone", |now| {
        is_heard(now) == Some(true)
    })
    .await;

    audio.change(Change::SetVolume(0.5));
    until(&mut sound, "set", |now| is_at(now, 0.5, false)).await;
    audio.change(Change::StepVolume(0.05));
    until(&mut sound, "a step", |now| is_at(now, 0.55, false)).await;
    audio.change(Change::ToggleOutput);
    until(&mut sound, "muted", |now| is_at(now, 0.55, true)).await;
    audio.change(Change::SetVolume(0.3));
    until(&mut sound, "set while muted", |now| is_at(now, 0.3, false)).await;
    audio.change(Change::StepVolume(5.0));
    until(&mut sound, "no louder than 100 %", |now| {
        is_at(now, 1.0, false)
    })
    .await;
    for change in [
        Change::SetVolume(0.2),
        Change::ToggleOutput,
        Change::ToggleOutput,
        Change::StepVolume(0.05),
    ] {
        audio.change(change);
    }
    until(&mut sound, "all at once", |now| is_at(now, 0.25, false)).await;
    audio.change(Change::ToggleMicrophone);
    until(&mut sound, "microphone off", |now| {
        is_heard(now) == Some(false)
    })
    .await;
    audio.change(Change::ToggleMicrophone);
    until(&mut sound, "microphone on", |now| {
        is_heard(now) == Some(true)
    })
    .await;

    assert!(pactl(&path, &["set-sink-volume", "speakers", "20%"]));
    until(&mut sound, "changed elsewhere", |now| {
        is_at(now, 0.2, false)
    })
    .await;

    drop(server);
    until(&mut sound, "the server is gone", |now| {
        *now == Sound::default()
    })
    .await;

    let _server = started(&path).await;
    assert!(pactl(&path, &sink));
    eventually(&path, &["set-default-sink", "speakers"]).await;
    until(&mut sound, "back again", |now| now.output.is_some()).await;
}
