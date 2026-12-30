//! Touchpads, with a phone and a portal made up here.

use std::path::Path;
use std::time::Duration;

use temoto::service::request::{KeyAccess, Request};
use temoto_deck::{ComponentId, Kind, Modifier, Shortcut, Touchpad};
use temoto_link::identity::Identity;
use temoto_link::phone::TestPhone;
use temoto_protocol::{ActionStatus, FromPhone, Gesture, PointerButton, State};
use tokio::net::TcpStream;
use tokio::time::{Instant, sleep, timeout};

use crate::desktop::{Desktop, add, done, empty, pair, state, tap};
use crate::portal::{Bus, Portal};

fn moved(x: f32, y: f32) -> Gesture {
    Gesture::Move {
        x: x.into(),
        y: y.into(),
    }
}

const PATIENCE: Duration = Duration::from_secs(5);

const HOLD: Gesture = Gesture::Press {
    button: PointerButton::Left,
};

async fn say(phone: &mut TestPhone<TcpStream>, id: ComponentId, gesture: Gesture) {
    let component = id.0;
    let touched = FromPhone::Touched { component, gesture };
    phone.say(&touched).await.unwrap();
}

async fn until(portal: &Portal, wanted: &str) {
    for _ in 0..250 {
        if portal.keys() == wanted {
            return;
        }
        sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(portal.keys(), wanted);
}

async fn allowed(bus: &Bus, folder: &Path) -> (Desktop, TestPhone<TcpStream>, ComponentId) {
    let touchpad = Kind::Touchpad(Touchpad::default());
    let (deck, id) = add(&empty(), touchpad, 0);
    let mut desktop = Desktop::start_on(bus, folder, deck).await;
    desktop
        .until(|now| now.pointer == KeyAccess::NotAllowed)
        .await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;
    assert_eq!(state(&mut phone, id).await, State::Unavailable);
    desktop.ask(Request::AllowPointer).await.unwrap();
    desktop.until(|now| now.pointer == KeyAccess::Allowed).await;
    assert_eq!(state(&mut phone, id).await, done(ActionStatus::Idle));
    (desktop, phone, id)
}

#[tokio::test]
async fn a_touchpad_moves_the_pointer_unless_the_screen_is_locked() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let (desktop, mut phone, id) = allowed(&bus, folder.path()).await;

    say(&mut phone, id, moved(3.0, 4.0)).await;
    until(&portal, "move 3 4").await;
    let button = PointerButton::Right;
    say(&mut phone, id, Gesture::Click { button }).await;
    let clicked = "move 3 4 +button273 -button273";
    until(&portal, clicked).await;

    say(&mut phone, id, HOLD).await;
    let held = format!("{clicked} +button272");
    until(&portal, &held).await;
    desktop.locked.send(true).unwrap();
    let released = format!("{held} -button272");
    until(&portal, &released).await;
    say(&mut phone, id, moved(1.0, 1.0)).await;
    say(&mut phone, id, HOLD).await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(portal.keys(), released, "not while the screen is locked");
    desktop.quit().await;
}

/// How far each step of the pointer went to the right.
fn steps(portal: &Portal) -> Vec<f64> {
    let keys = portal.keys();
    let words: Vec<_> = keys.split(' ').collect();
    let moves = words.windows(2).filter(|pair| pair[0] == "move");
    moves.map(|pair| pair[1].parse().unwrap()).collect()
}

#[tokio::test]
async fn moves_that_come_late_and_all_at_once_do_not_make_the_pointer_jump() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let (desktop, mut phone, id) = allowed(&bus, folder.path()).await;
    let start = Instant::now();
    for _ in 0..12 {
        say(&mut phone, id, moved(1.0, 0.0)).await;
    }
    let arrived = async {
        while steps(&portal).iter().sum::<f64>() < 12.0 {
            sleep(Duration::from_millis(1)).await;
        }
    };
    timeout(PATIENCE, arrived).await.unwrap();
    let took = start.elapsed();
    let pauses = u32::try_from(steps(&portal).len() - 1).unwrap();
    assert!(took >= pauses * Duration::from_millis(8), "it glides");
    assert!(steps(&portal).iter().all(|&step| step <= 2.0));

    let button = PointerButton::Left;
    for _ in 0..12 {
        say(&mut phone, id, moved(1.0, 0.0)).await;
    }
    say(&mut phone, id, Gesture::Click { button }).await;
    let clicked = async {
        while !portal.keys().ends_with("-button272") {
            sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(PATIENCE, clicked).await.unwrap();
    let total: f64 = steps(&portal).iter().sum();
    assert!(
        (total - 24.0).abs() < 0.001,
        "the click waits for the pointer"
    );
    desktop.quit().await;
}

#[tokio::test]
async fn a_phone_that_leaves_lets_go_of_the_button() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let (desktop, mut phone, id) = allowed(&bus, folder.path()).await;
    say(&mut phone, id, HOLD).await;
    until(&portal, "+button272").await;
    drop(phone);
    until(&portal, "+button272 -button272").await;
    desktop.quit().await;
}

#[tokio::test]
async fn a_touchpad_that_is_taken_away_lets_go_and_moves_nothing() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let (desktop, mut phone, id) = allowed(&bus, folder.path()).await;
    say(&mut phone, id, HOLD).await;
    until(&portal, "+button272").await;
    let without = |answer| Request::SetDeck(Box::new(empty()), answer);
    desktop.ask(without).await.unwrap();
    until(&portal, "+button272 -button272").await;
    say(&mut phone, id, moved(1.0, 1.0)).await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(portal.keys(), "+button272 -button272");
    desktop.quit().await;
}

#[tokio::test]
async fn a_tap_right_after_the_portal_restarted_does_not_leave_the_button_down() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let (desktop, mut phone, id) = allowed(&bus, folder.path()).await;
    let known = portal.quit().await;
    let portal = Portal::start_with(&bus, known).await;
    sleep(Duration::from_millis(100)).await;
    say(&mut phone, id, HOLD).await;
    sleep(Duration::from_millis(50)).await;
    say(&mut phone, id, Gesture::Release).await;
    until(&portal, "+button272 -button272").await;
    desktop.quit().await;
}

#[tokio::test]
async fn a_phone_does_not_let_go_of_what_another_one_holds() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let (desktop, mut phone, id) = allowed(&bus, folder.path()).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut other = pair(&desktop, &identity).await;
    say(&mut other, id, Gesture::Release).await;
    say(&mut phone, id, HOLD).await;
    until(&portal, "+button272").await;
    say(&mut other, id, Gesture::Release).await;
    say(&mut other, id, moved(1.0, 1.0)).await;
    until(&portal, "+button272 move 1 1").await;
    say(&mut phone, id, Gesture::Release).await;
    until(&portal, "+button272 move 1 1 -button272").await;
    desktop.quit().await;
}

#[tokio::test]
async fn what_waits_when_the_screen_locks_is_not_done() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let (deck, id) = add(&empty(), Kind::Touchpad(Touchpad::default()), 0);
    let text = Kind::Text {
        text: "a".repeat(400),
        enter: false,
    };
    let (deck, long) = add(&deck, text, 3);
    let mut desktop = Desktop::start_on(&bus, folder.path(), deck).await;
    desktop
        .until(|now| now.pointer == KeyAccess::NotAllowed)
        .await;
    desktop.ask(Request::AllowPointer).await.unwrap();
    desktop.until(|now| now.pointer == KeyAccess::Allowed).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;

    phone.say(&tap(long)).await.unwrap();
    while portal.keys().is_empty() {
        sleep(Duration::from_millis(1)).await;
    }
    say(&mut phone, id, moved(1.0, 1.0)).await;
    say(&mut phone, id, HOLD).await;
    sleep(Duration::from_millis(50)).await;
    let typed = || portal.known.lock().unwrap().keys.len();
    assert!(typed() < 800, "it still types");
    desktop.locked.send(true).unwrap();
    while typed() < 800 {
        sleep(Duration::from_millis(10)).await;
    }
    sleep(Duration::from_millis(200)).await;
    let keys = portal.keys();
    assert!(!keys.contains("move") && !keys.contains("button"));
    desktop.quit().await;
}

#[tokio::test]
async fn a_finger_that_moves_does_not_open_what_the_user_closed() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let (mut desktop, mut phone, id) = allowed(&bus, folder.path()).await;
    let sessions = portal.known.lock().unwrap().sessions;
    let closing = portal.close_session_and_say_so(Duration::from_millis(40));
    let moving = async {
        for _ in 0..10 {
            say(&mut phone, id, moved(1.0, 1.0)).await;
            sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::join!(closing, moving);
    desktop
        .until(|now| now.pointer == KeyAccess::NotAllowed)
        .await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(portal.known.lock().unwrap().sessions, sessions);
    desktop.quit().await;
}

#[tokio::test]
async fn a_no_to_the_pointer_leaves_the_keys_as_they_are() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let shortcut = Shortcut::default().toggled(Modifier::Super);
    let (deck, menu) = add(&empty(), Kind::Shortcut(shortcut), 0);
    let press = |answer| Request::Press(menu, answer);

    let mut desktop = Desktop::start_on(&bus, folder.path(), deck.clone()).await;
    desktop.until(|now| now.keys == KeyAccess::NotAllowed).await;
    desktop.ask(Request::AllowKeys).await.unwrap();
    desktop
        .until(|now| now.keys == KeyAccess::Allowed && now.pointer == KeyAccess::NotAllowed)
        .await;
    desktop.quit().await;

    let mut desktop = Desktop::start_on(&bus, folder.path(), deck.clone()).await;
    desktop.until(|now| now.keys == KeyAccess::Allowed).await;
    assert_eq!(portal.known.lock().unwrap().asked, 1, "not for the pointer");
    portal.known.lock().unwrap().refuses = true;
    desktop.ask(Request::AllowPointer).await.unwrap();
    desktop
        .until(|now| now.keys == KeyAccess::Allowed && now.pointer == KeyAccess::NotAllowed)
        .await;
    portal.known.lock().unwrap().refuses = false;
    desktop.ask(Request::AllowPointer).await.unwrap();
    desktop.until(|now| now.pointer == KeyAccess::Allowed).await;
    desktop.ask(press).await.unwrap();
    assert_eq!(portal.keys(), "+125 -125", "keys work as well");
    let asked = portal.known.lock().unwrap().asked;
    desktop.quit().await;

    let mut desktop = Desktop::start_on(&bus, folder.path(), deck).await;
    desktop.until(|now| now.pointer == KeyAccess::Allowed).await;
    assert_eq!(portal.known.lock().unwrap().asked, asked, "not asked again");
    desktop.quit().await;
}
