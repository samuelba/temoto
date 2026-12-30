//! Follows the windows of made-up compositors.

#[path = "focused/compositor.rs"]
mod compositor;

use std::time::Duration;

use temoto_system::focused::{self, Focused};
use tokio::sync::watch;
use tokio::time::timeout;

use compositor::{Compositor, Kind, State};

async fn becomes(focused: &mut watch::Receiver<Focused>, wanted: &str) {
    let waiting = focused.wait_for(|focused| match focused {
        Focused::App { id, .. } => id == wanted,
        Focused::Nothing => wanted.is_empty(),
        Focused::Unknown => false,
    });
    timeout(Duration::from_secs(5), waiting)
        .await
        .unwrap_or_else(|_| panic!("never became {wanted:?}"))
        .unwrap();
}

async fn shows(focused: &mut watch::Receiver<Focused>, app: &str, wanted: &str) {
    let waiting = focused.wait_for(
        |focused| matches!(focused, Focused::App { id, title } if id == app && title == wanted),
    );
    timeout(Duration::from_secs(5), waiting)
        .await
        .unwrap_or_else(|_| panic!("{app} never showed {wanted:?}"))
        .unwrap();
}

async fn follows_titles(kind: Kind) {
    let compositor = Compositor::start(kind);
    compositor.open("test.First", &[State::Activated]);
    compositor.set_title("test.First", "One");
    let mut focused = focused::follow_at(compositor.socket());
    shows(&mut focused, "test.First", "One").await;
    compositor.set_title("test.First", "Two");
    shows(&mut focused, "test.First", "Two").await;

    compositor.set("test.First", &[]);
    compositor.open("test.Second", &[State::Activated]);
    shows(&mut focused, "test.Second", "").await;
    compositor.set_title("test.First", "Three");
    compositor.close("test.Second");
    shows(&mut focused, "test.First", "Three").await;
}

#[tokio::test]
async fn follows_the_titles_of_cosmic() {
    follows_titles(Kind::Cosmic).await;
}

#[tokio::test]
async fn follows_the_titles_of_wlroots() {
    follows_titles(Kind::Wlroots).await;
}

async fn follows_windows(kind: Kind) {
    let compositor = Compositor::start(kind);
    compositor.open("test.First", &[State::Activated]);
    let mut focused = focused::follow_at(compositor.socket());
    becomes(&mut focused, "test.First").await;

    compositor.set("test.First", &[]);
    compositor.open("test.Second", &[State::Maximized, State::Activated]);
    becomes(&mut focused, "test.Second").await;

    compositor.close("test.Second");
    becomes(&mut focused, "test.First").await;

    compositor.set("test.First", &[State::Minimized]);
    becomes(&mut focused, "").await;

    compositor.set("test.First", &[State::Activated]);
    becomes(&mut focused, "test.First").await;
}

#[tokio::test]
async fn follows_the_windows_of_cosmic() {
    follows_windows(Kind::Cosmic).await;
}

#[tokio::test]
async fn follows_the_windows_of_wlroots() {
    follows_windows(Kind::Wlroots).await;
}

#[tokio::test]
async fn a_panel_with_the_keyboard_does_not_count() {
    let compositor = Compositor::start(Kind::Cosmic);
    compositor.open("test.First", &[State::Activated]);
    let mut focused = focused::follow_at(compositor.socket());
    becomes(&mut focused, "test.First").await;

    compositor.set("test.First", &[]);
    let changed = timeout(Duration::from_millis(200), focused.changed()).await;
    assert!(changed.is_err(), "now {:?}", *focused.borrow());
}

#[tokio::test]
async fn other_desktops_do_not_tell() {
    let compositor = Compositor::start(Kind::Silent);
    let mut focused = focused::follow_at(compositor.socket());
    let ended = timeout(Duration::from_secs(5), focused.changed()).await;
    assert!(ended.is_ok_and(|changed| changed.is_ok()));
    assert_eq!(*focused.borrow(), Focused::Unknown);
}
