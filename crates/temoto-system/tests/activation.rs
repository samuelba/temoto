//! Asks made-up compositors for activation tokens.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use temoto_system::activation::{ActivationError, Way, token_at};
use tempfile::TempDir;
use wayland_protocols::xdg::activation::v1::server::xdg_activation_token_v1::{
    self as token, XdgActivationTokenV1,
};
use wayland_protocols::xdg::activation::v1::server::xdg_activation_v1::{
    self as activation, XdgActivationV1,
};
use wayland_server::backend::ClientData;
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, ListeningSocket, New,
};

use gtk::server::gtk_shell1::{self, GtkShell1};

#[allow(
    clippy::all,
    clippy::pedantic,
    dead_code,
    non_camel_case_types,
    unsafe_code,
    unused,
    reason = "generated"
)]
mod gtk {
    pub mod server {
        use wayland_server;
        use wayland_server::protocol::*;

        pub mod __interfaces {
            use wayland_server::protocol::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocols/gtk-shell.xml");
        }
        use self::__interfaces::*;

        wayland_scanner::generate_server_code!("protocols/gtk-shell.xml");
    }
}

type Launches = Arc<Mutex<Vec<String>>>;

#[derive(Default)]
struct Desktop {
    given: u32,
    launches: Launches,
}

struct NoData;

impl ClientData for NoData {}

/// Ends with the test's process.
fn compositor(way: Option<Way>) -> (TempDir, PathBuf, Launches) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("wayland");
    let socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
    let launches = Launches::default();
    let mut desktop = Desktop {
        launches: launches.clone(),
        ..Desktop::default()
    };
    thread::spawn(move || {
        let mut display = Display::<Desktop>::new().unwrap();
        let mut handle = display.handle();
        match way {
            Some(Way::Ask) => {
                handle.create_global::<Desktop, XdgActivationV1, _>(1, ());
            }
            Some(Way::Announce) => {
                handle.create_global::<Desktop, GtkShell1, _>(3, ());
            }
            None => {}
        }
        loop {
            if let Some(stream) = socket.accept().unwrap() {
                handle.insert_client(stream, Arc::new(NoData)).unwrap();
            }
            display.dispatch_clients(&mut desktop).unwrap();
            display.flush_clients().unwrap();
            thread::sleep(Duration::from_millis(2));
        }
    });
    (folder, path, launches)
}

impl GlobalDispatch<XdgActivationV1, ()> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        activation: New<XdgActivationV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(activation, ());
    }
}

impl Dispatch<XdgActivationV1, ()> for Desktop {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &XdgActivationV1,
        request: activation::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let activation::Request::GetActivationToken { id } = request {
            init.init(id, ());
        }
    }
}

impl Dispatch<XdgActivationTokenV1, ()> for Desktop {
    fn request(
        desktop: &mut Self,
        _: &Client,
        asked: &XdgActivationTokenV1,
        request: token::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, token::Request::Commit) {
            desktop.given += 1;
            asked.done(format!("token {}", desktop.given));
        }
    }
}

impl GlobalDispatch<GtkShell1, ()> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        shell: New<GtkShell1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(shell, ());
    }
}

impl Dispatch<GtkShell1, ()> for Desktop {
    fn request(
        desktop: &mut Self,
        _: &Client,
        _: &GtkShell1,
        request: gtk_shell1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let gtk_shell1::Request::NotifyLaunch { startup_id } = request {
            desktop.launches.lock().unwrap().push(startup_id);
        }
    }
}

#[tokio::test]
async fn every_app_gets_a_token_of_its_own() {
    let (_folder, socket, _) = compositor(Some(Way::Ask));
    let token = || token_at(Way::Ask, socket.clone());
    assert_eq!(token().await.unwrap(), "token 1");
    assert_eq!(token().await.unwrap(), "token 2");
}

#[tokio::test]
async fn gnome_knows_of_a_launch_before_the_app_starts() {
    let (_folder, socket, launches) = compositor(Some(Way::Announce));
    let first = token_at(Way::Announce, socket.clone()).await.unwrap();
    assert_eq!(*launches.lock().unwrap(), std::slice::from_ref(&first));
    let second = token_at(Way::Announce, socket).await.unwrap();
    assert_ne!(first, second);
    assert_eq!(*launches.lock().unwrap(), [first, second]);
}

#[tokio::test]
async fn a_desktop_without_tokens_gives_none() {
    let (_folder, socket, _) = compositor(None);
    for way in [Way::Ask, Way::Announce] {
        let asked = token_at(way, socket.clone()).await;
        assert!(
            matches!(asked, Err(ActivationError::Missing(_))),
            "{way:?}: {asked:?}"
        );
    }
}

#[tokio::test]
async fn a_desktop_that_does_not_answer_holds_nothing_up() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("wayland");
    let _socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
    let asked = token_at(Way::Ask, path).await;
    assert!(matches!(asked, Err(ActivationError::TooSlow)), "{asked:?}");
}
