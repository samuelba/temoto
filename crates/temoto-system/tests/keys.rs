//! Presses keys and moves the pointer through a portal made up here.

mod portal;

use std::time::Duration;

use portal::{Bus, Known, Portal};
use temoto_system::keys::{Button, Devices, End, Session, available};
use tokio::time::timeout;

#[tokio::test]
async fn keys_go_down_and_up_in_order() {
    let bus = Bus::start();
    let connection = bus.connect().await;
    assert!(available(&connection).await.is_err(), "no portal yet");
    let portal = Portal::start(&bus).await;
    let devices = available(&connection).await.unwrap();
    assert_eq!(devices, Some(Devices::KeyboardAndPointer));

    let opened = Session::open(&connection, Devices::Keyboard, None)
        .await
        .unwrap();
    let (session, token) = opened.unwrap();
    assert_eq!(token.as_deref(), Some("token-1"));
    session.press(&[29, 42, 20]).await.unwrap();
    assert_eq!(portal.keys(), "+29 +42 +20 -20 -42 -29");
    portal.known.lock().unwrap().keys.clear();
    session.type_text("ä\u{7}\n").await.unwrap();
    assert_eq!(portal.keys(), "+0xe4 -0xe4 +0xff0d -0xff0d");
    assert_eq!(portal.known.lock().unwrap().asked, 1);

    let opened = Session::open(&connection, Devices::Keyboard, token.as_deref())
        .await
        .unwrap();
    assert_eq!(opened.unwrap().1.as_deref(), Some("token-2"));
    assert_eq!(portal.known.lock().unwrap().asked, 1, "the token is enough");
    assert!(
        session.press(&[29]).await.is_err(),
        "another took its place"
    );
}

#[tokio::test]
async fn the_user_can_say_no() {
    let bus = Bus::start();
    let known = Known {
        refuses: true,
        ..Known::default()
    };
    let _portal = Portal::start_with(&bus, known).await;
    let connection = bus.connect().await;
    let opened = Session::open(&connection, Devices::Keyboard, Some("an old one")).await;
    assert!(opened.unwrap().is_none());
}

#[tokio::test]
async fn a_session_tells_how_it_ended() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let connection = bus.connect().await;
    let open = || async {
        Session::open(&connection, Devices::Keyboard, None)
            .await
            .unwrap()
            .unwrap()
            .0
    };
    let mut session = open().await;
    let early = timeout(Duration::from_millis(100), session.ended()).await;
    assert!(early.is_err(), "it lasts");
    portal.close_session().await;
    let end = timeout(Duration::from_secs(5), session.ended()).await;
    assert_eq!(end.unwrap(), End::Closed);

    let mut session = open().await;
    portal.quit().await;
    let end = timeout(Duration::from_secs(5), session.ended()).await;
    assert_eq!(end.unwrap(), End::Gone);
}

#[tokio::test]
async fn the_pointer_moves_clicks_and_scrolls() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let connection = bus.connect().await;
    let both = Devices::KeyboardAndPointer;
    let opened = Session::open(&connection, both, None).await.unwrap();
    let (session, _) = opened.unwrap();
    session.move_by(1.5, -2.0).await.unwrap();
    session.scroll(0.0, 12.0).await.unwrap();
    session.button(Button::Right, true).await.unwrap();
    session.button(Button::Right, false).await.unwrap();
    assert_eq!(
        portal.keys(),
        "move 1.5 -2 scroll 0 12 +button273 -button273"
    );
    portal.known.lock().unwrap().keys.clear();
    session.zoom(2).await.unwrap();
    assert_eq!(portal.keys(), "+29 wheel 0 -2 -29", "in is away from you");
}

#[tokio::test]
async fn a_token_is_only_good_for_its_devices() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let connection = bus.connect().await;
    let opened = Session::open(&connection, Devices::Keyboard, None).await;
    let (session, token) = opened.unwrap().unwrap();
    assert!(session.move_by(1.0, 1.0).await.is_err(), "only keys");
    let both = Devices::KeyboardAndPointer;
    let opened = Session::open(&connection, both, token.as_deref()).await;
    let (_, token) = opened.unwrap().unwrap();
    assert_eq!(portal.known.lock().unwrap().asked, 2, "for the pointer");
    let opened = Session::open(&connection, both, token.as_deref()).await;
    assert!(opened.unwrap().is_some());
    assert_eq!(portal.known.lock().unwrap().asked, 2, "the token is enough");
}
