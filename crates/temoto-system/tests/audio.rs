//! Controls a real `PipeWire`, but one of its own without any hardware, so that nobody's volume
//! changes. Needs the programs of `PipeWire` and `WirePlumber`: run with `--ignored`.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use temoto_system::audio::{Audio, Change, Sound, Source};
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

    audio.change(Change::SetVolume(Source::Output, 0.5));
    until(&mut sound, "set", |now| is_at(now, 0.5, false)).await;
    audio.change(Change::StepVolume(Source::Output, 0.05));
    until(&mut sound, "a step", |now| is_at(now, 0.55, false)).await;
    audio.change(Change::Toggle(Source::Output));
    until(&mut sound, "muted", |now| is_at(now, 0.55, true)).await;
    audio.change(Change::SetVolume(Source::Output, 0.3));
    until(&mut sound, "set while muted", |now| is_at(now, 0.3, false)).await;
    audio.change(Change::StepVolume(Source::Output, 5.0));
    until(&mut sound, "no louder than 100 %", |now| {
        is_at(now, 1.0, false)
    })
    .await;
    for change in [
        Change::SetVolume(Source::Output, 0.2),
        Change::Toggle(Source::Output),
        Change::Toggle(Source::Output),
        Change::StepVolume(Source::Output, 0.05),
    ] {
        audio.change(change);
    }
    until(&mut sound, "all at once", |now| is_at(now, 0.25, false)).await;
    audio.change(Change::Toggle(Source::Microphone));
    until(&mut sound, "microphone off", |now| {
        is_heard(now) == Some(false)
    })
    .await;
    audio.change(Change::Toggle(Source::Microphone));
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

/// Plays silence as an app would, until it is dropped.
struct Player(Child);

impl Player {
    fn start(folder: &Path, name: &str) -> Self {
        let child = Command::new("pacat")
            .arg(format!("--server=unix:{}/pulse/native", folder.display()))
            .args(["--playback", "--client-name", name, "/dev/zero"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("pacat is installed");
        Self(child)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
#[ignore = "starts a sound server"]
async fn outputs_apps_and_the_microphone_level_are_controlled() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_owned();
    let _server = started(&path).await;
    let audio = Audio::at(path.join("pulse/native"));
    let mut sound = audio.sound();
    let sinks = [
        &["sink_name=speakers", "sink_properties=node.nick=Desk"][..],
        &["sink_name=headphones"],
        &["sink_name=mic", "media.class=Audio/Source/Virtual"],
    ];
    for options in sinks {
        let load = ["load-module", "module-null-sink"];
        assert!(pactl(&path, &[&load, options].concat()));
    }
    eventually(&path, &["set-default-sink", "speakers"]).await;
    eventually(&path, &["set-default-source", "mic"]).await;
    let is_used = |now: &Sound, id: &str| now.used_output().is_some_and(|used| used.id == id);
    until(&mut sound, "two outputs", |now| {
        now.outputs.len() == 2 && is_used(now, "speakers") && now.microphone.is_some()
    })
    .await;
    assert_eq!(sound.borrow().used_output().unwrap().name, "Desk");

    audio.change(Change::UseOutput(None));
    until(&mut sound, "next", |now| is_used(now, "headphones")).await;
    audio.change(Change::UseOutput(None));
    until(&mut sound, "around", |now| is_used(now, "speakers")).await;
    audio.change(Change::UseOutput(Some("headphones".to_owned())));
    until(&mut sound, "chosen", |now| is_used(now, "headphones")).await;
    audio.change(Change::UseOutput(Some("gone".to_owned())));

    audio.change(Change::SetVolume(Source::Microphone, 0.4));
    until(&mut sound, "microphone level", |now| {
        now.microphone
            .is_some_and(|now| (now.volume - 0.4).abs() < 0.005 && !now.muted)
    })
    .await;
    assert!(is_used(&sound.borrow(), "headphones"));

    let app = |now: &Sound, name: &str, volume: f32, muted: bool| {
        now.apps
            .get(name)
            .is_some_and(|now| (now.volume - volume).abs() < 0.005 && now.muted == muted)
    };
    let radio = || Source::App("Radio".to_owned());
    let (_one, two) = (Player::start(&path, "Radio"), Player::start(&path, "Radio"));
    let game = Player::start(&path, "Game");
    until(&mut sound, "apps", |now| now.apps.len() == 2).await;
    // WirePlumber first gives new streams the volume that it remembers.
    sleep(Duration::from_secs(1)).await;
    audio.change(Change::SetVolume(radio(), 0.3));
    until(&mut sound, "an app", |now| app(now, "Radio", 0.3, false)).await;
    audio.change(Change::Toggle(radio()));
    until(&mut sound, "an app off", |now| app(now, "Radio", 0.3, true)).await;
    assert!(app(&sound.borrow(), "Game", 1.0, false), "left alone");
    drop(two);
    drop(game);
    until(&mut sound, "gone", |now| !now.apps.contains_key("Game")).await;
    assert!(app(&sound.borrow(), "Radio", 0.3, true), "one still plays");
}
