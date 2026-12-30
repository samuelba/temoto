//! A message bus with a made-up portal that writes down what it was asked to press and move.
#![expect(
    clippy::needless_pass_by_value,
    clippy::unused_self,
    clippy::used_underscore_binding,
    reason = "D-Bus methods take all their arguments by value"
)]

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tempfile::NamedTempFile;
use zbus::message::Header;
use zbus::{Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Variant, fdo, interface};

const NAME: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const KEYBOARD: u32 = 1;
const POINTER: u32 = 2;
const YES: u32 = 0;
const NO: u32 = 1;

type Options = HashMap<String, OwnedVariant>;

/// Knows no services to start, as the desktop's own portal would answer otherwise.
const CONFIG: &str = r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>"#;

pub struct Bus {
    daemon: Child,
    pub address: String,
    _config: NamedTempFile,
}

impl Bus {
    pub fn start() -> Self {
        let config = NamedTempFile::new().unwrap();
        std::fs::write(&config, CONFIG).unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.path().display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is installed");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        Self {
            daemon,
            address,
            _config: config,
        }
    }

    pub async fn connect(&self) -> Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

#[derive(Debug, Default)]
pub struct Known {
    /// Whether the user says no.
    pub refuses: bool,
    /// How often the user was asked.
    pub asked: u32,
    /// The token that opens the next session without asking.
    pub token: Option<String>,
    /// The app that got the token, as it is worth nothing to any other.
    pub token_of: Option<String>,
    /// What programs said they are, by their name on the bus.
    pub apps: HashMap<String, String>,
    /// The devices that the token is for, as another choice is another question.
    pub token_for: u32,
    /// The devices that the last session asked for.
    pub devices: u32,
    /// Such as `+29` for a key that went down, or `-0x61` for a letter that went up. The pointer
    /// is in here too, as the order matters: `move 1 2`, `scroll 1 2`, `wheel 0 1` or `+button272`.
    pub keys: Vec<String>,
    pub session: Option<OwnedObjectPath>,
    pub sessions: u32,
}

impl Known {
    /// Every connection that does not say what it is counts as another app.
    fn app(&self, header: &Header<'_>) -> String {
        let sender = header.sender().unwrap().to_string();
        self.apps.get(&sender).cloned().unwrap_or(sender)
    }
}

/// The portal while it runs.
pub struct Portal {
    pub known: Arc<Mutex<Known>>,
    connection: Connection,
}

impl Portal {
    pub async fn start(bus: &Bus) -> Self {
        Self::start_with(bus, Known::default()).await
    }

    pub async fn start_with(bus: &Bus, known: Known) -> Self {
        let known = Arc::new(Mutex::new(known));
        let connection = bus.connect().await;
        let desktop = RemoteDesktop(known.clone());
        connection.object_server().at(PATH, desktop).await.unwrap();
        let registry = Registry(known.clone());
        connection.object_server().at(PATH, registry).await.unwrap();
        connection.request_name(NAME).await.unwrap();
        Self { known, connection }
    }

    pub fn keys(&self) -> String {
        self.known.lock().unwrap().keys.join(" ")
    }

    /// As when the user ends the session in the panel.
    pub async fn close_session(&self) {
        self.close_session_and_say_so(Duration::ZERO).await;
    }

    /// The session takes nothing any more, which programs only hear some time `later`.
    pub async fn close_session_and_say_so(&self, later: Duration) {
        let session = self.known.lock().unwrap().session.take().unwrap();
        tokio::time::sleep(later).await;
        let nothing: HashMap<&str, Variant<'_>> = HashMap::new();
        self.connection
            .emit_signal(
                None::<&str>,
                &session,
                "org.freedesktop.portal.Session",
                "Closed",
                &(nothing,),
            )
            .await
            .unwrap();
    }

    /// Quits, and gives what it knew except for who is who.
    pub async fn quit(self) -> Known {
        self.connection.release_name(NAME).await.unwrap();
        self.connection
            .object_server()
            .remove::<RemoteDesktop, _>(PATH)
            .await
            .unwrap();
        Known {
            apps: HashMap::new(),
            ..std::mem::take(&mut *self.known.lock().unwrap())
        }
    }
}

struct Registry(Arc<Mutex<Known>>);

#[interface(name = "org.freedesktop.host.portal.Registry")]
impl Registry {
    fn register(
        &self,
        app: String,
        _options: Options,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        let sender = header.sender().unwrap().to_string();
        let mut known = self.0.lock().unwrap();
        if known.apps.contains_key(&sender) {
            return Err(fdo::Error::Failed("it said so already".into()));
        }
        known.apps.insert(sender, app);
        Ok(())
    }
}

struct RemoteDesktop(Arc<Mutex<Known>>);

impl RemoteDesktop {
    fn press(
        &self,
        session: &ObjectPath<'_>,
        key: impl std::fmt::Display,
        state: u32,
    ) -> fdo::Result<()> {
        let sign = if state == 1 { '+' } else { '-' };
        self.write(session, KEYBOARD, format!("{sign}{key}"))
    }

    fn write(&self, session: &ObjectPath<'_>, device: u32, what: String) -> fdo::Result<()> {
        let mut known = self.0.lock().unwrap();
        if known.session.as_ref().map(|path| path.as_str()) != Some(session.as_str()) {
            return Err(fdo::Error::AccessDenied("no such session".into()));
        }
        if known.devices & device == 0 {
            return Err(fdo::Error::AccessDenied("not for this device".into()));
        }
        known.keys.push(what);
        Ok(())
    }
}

/// Answers a request the way the real one does: with a signal of an object named by the caller.
async fn respond(
    bus: &Connection,
    header: &Header<'_>,
    options: &Options,
    response: u32,
    results: HashMap<&str, Variant<'_>>,
) -> OwnedObjectPath {
    let sender = header.sender().unwrap().trim_start_matches(':');
    let token = text(options, "handle_token").unwrap();
    let path = format!("{PATH}/request/{}/{token}", sender.replace('.', "_"));
    let path = OwnedObjectPath::try_from(path).unwrap();
    bus.emit_signal(
        header.sender(),
        &path,
        "org.freedesktop.portal.Request",
        "Response",
        &(response, results),
    )
    .await
    .unwrap();
    path
}

fn text(options: &Options, name: &str) -> Option<String> {
    String::try_from(options.get(name)?.clone()).ok()
}

#[interface(name = "org.freedesktop.portal.RemoteDesktop")]
impl RemoteDesktop {
    #[zbus(property)]
    fn available_device_types(&self) -> u32 {
        7
    }

    async fn create_session(
        &self,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        let path = {
            let mut known = self.0.lock().unwrap();
            known.sessions += 1;
            format!("{PATH}/session/{}", known.sessions)
        };
        let session = OwnedObjectPath::try_from(path.clone()).unwrap();
        self.0.lock().unwrap().session = Some(session);
        let results = HashMap::from([("session_handle", Variant::from(path))]);
        respond(bus, &header, &options, YES, results).await
    }

    async fn select_devices(
        &self,
        _session: ObjectPath<'_>,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        {
            let mut known = self.0.lock().unwrap();
            let token = text(&options, "restore_token");
            let is_same_app = known.token_of.take() == Some(known.app(&header));
            known.devices = u32::try_from(options.get("types").unwrap().clone()).unwrap();
            let is_same = is_same_app && known.token_for == known.devices;
            // A token works once.
            if token.is_none() || known.token.take() != token || !is_same {
                known.asked += 1;
                known.token = None;
            } else {
                known.token = token;
            }
        }
        respond(bus, &header, &options, YES, HashMap::new()).await
    }

    async fn start(
        &self,
        _session: ObjectPath<'_>,
        _window: String,
        options: Options,
        #[zbus(connection)] bus: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        let token = {
            let mut known = self.0.lock().unwrap();
            let is_allowed = known.token.is_some() || !known.refuses;
            let token = is_allowed.then(|| format!("token-{}", known.sessions));
            known.token.clone_from(&token);
            known.token_of = Some(known.app(&header));
            known.token_for = known.devices;
            token
        };
        let devices = self.0.lock().unwrap().devices;
        let Some(token) = token else {
            return respond(bus, &header, &options, NO, HashMap::new()).await;
        };
        let results = HashMap::from([
            ("devices", Variant::from(devices)),
            ("restore_token", Variant::from(token)),
        ]);
        respond(bus, &header, &options, YES, results).await
    }

    fn notify_keyboard_keycode(
        &self,
        session: ObjectPath<'_>,
        _options: Options,
        code: i32,
        state: u32,
    ) -> fdo::Result<()> {
        self.press(&session, code, state)
    }

    fn notify_keyboard_keysym(
        &self,
        session: ObjectPath<'_>,
        _options: Options,
        keysym: i32,
        state: u32,
    ) -> fdo::Result<()> {
        self.press(&session, format!("{keysym:#x}"), state)
    }

    fn notify_pointer_motion(
        &self,
        session: ObjectPath<'_>,
        _options: Options,
        dx: f64,
        dy: f64,
    ) -> fdo::Result<()> {
        self.write(&session, POINTER, format!("move {dx} {dy}"))
    }

    fn notify_pointer_axis(
        &self,
        session: ObjectPath<'_>,
        _options: Options,
        dx: f64,
        dy: f64,
    ) -> fdo::Result<()> {
        self.write(&session, POINTER, format!("scroll {dx} {dy}"))
    }

    fn notify_pointer_axis_discrete(
        &self,
        session: ObjectPath<'_>,
        _options: Options,
        axis: u32,
        steps: i32,
    ) -> fdo::Result<()> {
        self.write(&session, POINTER, format!("wheel {axis} {steps}"))
    }

    fn notify_pointer_button(
        &self,
        session: ObjectPath<'_>,
        _options: Options,
        button: i32,
        state: u32,
    ) -> fdo::Result<()> {
        let sign = if state == 1 { '+' } else { '-' };
        self.write(&session, POINTER, format!("{sign}button{button}"))
    }
}
