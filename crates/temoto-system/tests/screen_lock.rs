//! Follows a logind made up here, on a message bus of its own.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use temoto_system::screen_lock;
use tokio::sync::watch;
use tokio::time::timeout;
use zbus::{Connection, ObjectPath, OwnedObjectPath, connection, interface};

const USER: &str = "/org/freedesktop/login1/user/self";

struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    fn start() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is installed");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
        }
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

struct User {
    session: &'static str,
}

#[interface(name = "org.freedesktop.login1.User")]
impl User {
    #[zbus(property)]
    fn display(&self) -> (String, OwnedObjectPath) {
        (self.session.to_owned(), path(self.session))
    }
}

struct Session {
    locked: bool,
}

#[interface(name = "org.freedesktop.login1.Session")]
impl Session {
    #[zbus(property)]
    fn locked_hint(&self) -> bool {
        self.locked
    }
}

fn path(session: &str) -> OwnedObjectPath {
    let path = format!("/org/freedesktop/login1/session/{session}");
    ObjectPath::try_from(path).unwrap().into()
}

async fn logind(bus: &Bus) -> Connection {
    connection::Builder::address(bus.address.as_str())
        .name("org.freedesktop.login1")
        .serve_at(USER, User { session: "a" })
        .serve_at(path("a"), Session { locked: false })
        .serve_at(path("b"), Session { locked: true })
        .build()
        .await
        .unwrap()
}

async fn becomes(locked: &mut watch::Receiver<bool>, wanted: bool) {
    timeout(
        Duration::from_secs(10),
        locked.wait_for(|now| *now == wanted),
    )
    .await
    .expect("in time")
    .unwrap();
}

#[tokio::test]
async fn follows_what_logind_says_also_into_the_next_session() {
    let (bus, folder) = (Bus::start(), tempfile::tempdir().unwrap());
    let logind = logind(&bus).await;
    let mut locked = screen_lock::follow_at(bus.address.clone(), folder.path().to_owned());
    let session = logind
        .object_server()
        .interface::<_, Session>(path("a"))
        .await
        .unwrap();
    for wanted in [true, false] {
        // It must have found the session before a change of it is seen.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(*locked.borrow(), !wanted);
        let mut now = session.get_mut().await;
        now.locked = wanted;
        now.locked_hint_changed(session.signal_emitter())
            .await
            .unwrap();
        drop(now);
        becomes(&mut locked, wanted).await;
    }

    let server = logind.object_server();
    let user = server.interface::<_, User>(USER).await.unwrap();
    user.get_mut().await.session = "b";
    becomes(&mut locked, true).await;
}

#[tokio::test]
async fn sees_the_lock_screen_of_cosmic() {
    let (bus, folder) = (Bus::start(), tempfile::tempdir().unwrap());
    let _logind = logind(&bus).await;
    let other = folder.path().join("cosmic-greeter-other.lock");
    std::fs::write(other, "").unwrap();
    let mut locked = screen_lock::follow_at(bus.address.clone(), folder.path().to_owned());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!*locked.borrow(), "that is another session");
    let marker = folder.path().join("cosmic-greeter-a.lock");
    std::fs::write(&marker, "").unwrap();
    becomes(&mut locked, true).await;
    std::fs::remove_file(&marker).unwrap();
    becomes(&mut locked, false).await;
}

#[tokio::test]
async fn without_logind_nothing_counts_as_locked() {
    let (bus, folder) = (Bus::start(), tempfile::tempdir().unwrap());
    let locked = screen_lock::follow_at(bus.address.clone(), folder.path().to_owned());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!*locked.borrow());
}
