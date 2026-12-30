//! Asks made-up compositors for activation tokens.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use temoto_system::activation::{ActivationError, token_at};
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

#[derive(Default)]
struct Desktop {
    given: u32,
}

struct NoData;

impl ClientData for NoData {}

/// Ends with the test's process.
fn compositor(has_tokens: bool) -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("wayland");
    let socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
    thread::spawn(move || {
        let mut display = Display::<Desktop>::new().unwrap();
        let mut handle = display.handle();
        if has_tokens {
            handle.create_global::<Desktop, XdgActivationV1, _>(1, ());
        }
        let mut desktop = Desktop::default();
        loop {
            if let Some(stream) = socket.accept().unwrap() {
                handle.insert_client(stream, Arc::new(NoData)).unwrap();
            }
            display.dispatch_clients(&mut desktop).unwrap();
            display.flush_clients().unwrap();
            thread::sleep(Duration::from_millis(2));
        }
    });
    (folder, path)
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

#[tokio::test]
async fn every_app_gets_a_token_of_its_own() {
    let (_folder, socket) = compositor(true);
    assert_eq!(token_at(socket.clone()).await.unwrap(), "token 1");
    assert_eq!(token_at(socket).await.unwrap(), "token 2");
}

#[tokio::test]
async fn a_desktop_without_tokens_gives_none() {
    let (_folder, socket) = compositor(false);
    let asked = token_at(socket).await;
    assert!(
        matches!(asked, Err(ActivationError::Missing(_))),
        "{asked:?}"
    );
}

#[tokio::test]
async fn a_desktop_that_does_not_answer_holds_nothing_up() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("wayland");
    let _socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
    let asked = token_at(path).await;
    assert!(matches!(asked, Err(ActivationError::TooSlow)), "{asked:?}");
}
