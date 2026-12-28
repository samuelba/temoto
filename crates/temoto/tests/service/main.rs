//! The whole service with a phone made up here: everything but the sound, the players and a
//! real phone.

mod desktop;
#[path = "../../../temoto-system/tests/portal/mod.rs"]
mod portal;
mod steps;

use std::time::Duration;

use desktop::{
    Desktop, ICON, add, command, connect, connect_with, done, empty, hear, layout, locked, pair,
    state, tap,
};
use portal::{Bus, Known, Portal};
use temoto::service::request::{KeyAccess, Request, Way};
use temoto::storage::{Storage, StoredDeck};
use temoto_deck::{
    Component, ComponentId, Deck, Kind, Metric, MetricView, Modifier, OutputDevice, PageId, Shell,
    Shortcut, StatusCommand, StatusShown,
};
use temoto_link::hub::Event;
use temoto_link::identity::Identity;
use temoto_link::phone::Greeting;
use temoto_protocol::{ActionStatus, Control, Countdown, FromDesktop, FromPhone, Layout, State};
use tokio::time::timeout;

#[tokio::test]
async fn a_phone_pairs_and_runs_what_the_desktop_says() {
    let folder = tempfile::tempdir().unwrap();
    let proof = folder.path().join("proof");
    let (deck, id) = add(
        &empty(),
        command(format!("echo ran >> {}", proof.display())),
        0,
    );
    let (deck, failing) = add(&deck, command("exit 1".into()), 1);
    let nowhere = Kind::Website { url: String::new() };
    let (deck, nowhere) = add(&deck, nowhere, 2);
    let mut desktop = Desktop::start(folder.path(), deck).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;

    let shown = layout(&mut phone).await;
    let button = &shown.pages[0].components[0];
    assert_eq!(state(&mut phone, id).await, done(ActionStatus::Idle));
    let blob = button.face.icon.unwrap().blob;
    let want = FromPhone::WantBlobs { ids: [blob].into() };
    phone.say(&want).await.unwrap();
    assert_eq!(phone.picture().await.unwrap().0, blob);

    phone.say(&tap(id)).await.unwrap();
    for status in [
        ActionStatus::Running,
        ActionStatus::Done,
        ActionStatus::Idle,
    ] {
        assert_eq!(state(&mut phone, id).await, done(status));
    }
    assert_eq!(std::fs::read_to_string(&proof).unwrap(), "ran\n");
    for id in [failing, nowhere] {
        phone.say(&tap(id)).await.unwrap();
        for status in [ActionStatus::Running, ActionStatus::Failed] {
            assert_eq!(state(&mut phone, id).await, done(status));
        }
    }

    desktop
        .until(|now| now.phones.len() == 1 && now.phones[0].connected == Some(Way::Network))
        .await;
    assert!(!desktop.status.borrow().pairing);
    desktop.quit().await;
}

#[tokio::test]
async fn nothing_starts_while_the_screen_is_locked() {
    let folder = tempfile::tempdir().unwrap();
    let proof = folder.path().join("proof");
    let (deck, id) = add(&empty(), command(format!("touch {}", proof.display())), 0);
    let desktop = Desktop::start(folder.path(), deck).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;
    assert!(!locked(&mut phone).await);

    desktop.locked.send(true).unwrap();
    assert!(locked(&mut phone).await);
    phone.say(&tap(id)).await.unwrap();
    for status in [ActionStatus::Failed, ActionStatus::Idle] {
        assert_eq!(state(&mut phone, id).await, done(status));
    }
    assert!(!proof.exists(), "it still ran a command");

    drop(phone);
    let (mut phone, _) = connect(&desktop, &identity).await;
    assert!(locked(&mut phone).await, "a phone that comes back knows");
    desktop.locked.send(false).unwrap();
    assert!(!locked(&mut phone).await);
    phone.say(&tap(id)).await.unwrap();
    for status in [ActionStatus::Running, ActionStatus::Done] {
        assert_eq!(state(&mut phone, id).await, done(status));
    }
    assert!(proof.exists());
    desktop.quit().await;
}

#[tokio::test]
async fn a_paired_phone_comes_back_after_a_restart_until_it_is_forgotten() {
    let folder = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::generate().unwrap();
    let desktop = Desktop::start(folder.path(), empty()).await;
    drop(pair(&desktop, &identity).await);
    desktop.quit().await;

    let mut desktop = Desktop::start(folder.path(), empty()).await;
    let (mut phone, greeting) = connect(&desktop, &identity).await;
    assert_eq!(greeting, Greeting::Welcome);
    layout(&mut phone).await;
    let forget = |answer| Request::Forget(identity.fingerprint(), answer);
    desktop.ask(forget).await.unwrap();
    desktop.until(|now| now.phones.is_empty()).await;
    let gone = timeout(Duration::from_secs(5), async {
        while phone.hear().await.is_ok() {}
    });
    gone.await.expect("it is cut off");
    assert!(
        Storage::at(folder.path())
            .devices()
            .unwrap()
            .phones
            .is_empty()
    );
    desktop.quit().await;
}

#[tokio::test]
async fn a_forgotten_phone_is_not_heard_any_more() {
    let folder = tempfile::tempdir().unwrap();
    let proof = folder.path().join("proof");
    let (deck, id) = add(&empty(), command(format!("touch {}", proof.display())), 0);
    let desktop = Desktop::start(folder.path(), deck).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;
    layout(&mut phone).await;

    desktop.gate.send(false).unwrap();
    phone.say(&tap(id)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (_again, greeting) = connect(&desktop, &identity).await;
    assert_eq!(greeting, Greeting::Welcome);
    let forget = |answer| Request::Forget(identity.fingerprint(), answer);
    desktop.ask(forget).await.unwrap();
    desktop.gate.send(true).unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert!(!proof.exists(), "it still ran a command");
    let devices = Storage::at(folder.path()).devices().unwrap();
    assert!(devices.phones.is_empty(), "it is known again");
    desktop.quit().await;
}

#[tokio::test]
async fn an_edited_deck_shows_at_once_and_is_kept() {
    let folder = tempfile::tempdir().unwrap();
    let desktop = Desktop::start(folder.path(), empty()).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;
    assert!(layout(&mut phone).await.pages[0].components.is_empty());

    let gauge = Kind::System {
        metric: Metric::Memory,
        view: MetricView::Bar,
    };
    let (deck, id) = add(&empty(), gauge, 0);
    let set = |deck: Deck| |answer| Request::SetDeck(Box::new(deck), answer);
    desktop.ask(set(deck.clone())).await.unwrap();
    let shown = layout(&mut phone).await;
    assert_eq!(
        shown.pages[0].components[0].face.label.as_deref(),
        Some("RAM")
    );
    let page = shown.pages[0].id;
    phone.say(&FromPhone::PageShown { page }).await.unwrap();
    assert!(matches!(state(&mut phone, id).await, State::Gauge { .. }));

    let mut broken = deck.clone();
    broken.library.push(Component {
        id: ComponentId(999),
        ..broken.library[0].clone()
    });
    assert!(desktop.ask(set(broken)).await.is_err());
    assert_eq!(desktop.ask(Request::Deck).await.unwrap(), deck);
    let kept = Storage::at(folder.path()).deck().unwrap();
    assert_eq!(kept, StoredDeck::Read(deck));
    desktop.quit().await;
}

#[tokio::test]
async fn a_lost_deck_is_told_until_there_is_another() {
    let folder = tempfile::tempdir().unwrap();
    let lost = Some("backups/unreadable-1.ron");
    let mut desktop = Desktop::start_without(folder.path(), empty(), lost).await;
    desktop.until(|now| now.deck_lost.as_deref() == lost).await;
    let set = |answer| Request::SetDeck(Box::new(empty()), answer);
    desktop.ask(set).await.unwrap();
    desktop.until(|now| now.deck_lost.is_none()).await;
    desktop.quit().await;
}

#[tokio::test]
async fn digits_are_compared_on_the_desktop() {
    let folder = tempfile::tempdir().unwrap();
    let mut desktop = Desktop::start(folder.path(), empty()).await;
    desktop.ask(Request::OpenPairing).await.unwrap();
    let (identity, _) = Identity::generate().unwrap();
    let (mut phone, _) = connect(&desktop, &identity).await;
    let digits = phone.pair_with_code().await.unwrap().to_string();
    desktop.until(|now| now.comparing.is_some()).await;
    let asked = desktop.status.borrow().comparing.clone().unwrap();
    assert_eq!(asked.digits, digits);
    let answer = Request::AnswerDigits { digits, same: true };
    desktop.requests.send(answer).await.unwrap();
    phone.welcomed().await.unwrap();
    desktop
        .until(|now| now.phones.len() == 1 && now.comparing.is_none() && !now.pairing)
        .await;
    desktop.quit().await;
}

#[tokio::test]
async fn a_new_phone_on_usb_is_ready_once_linux_allows_it() {
    let folder = tempfile::tempdir().unwrap();
    let mut desktop = Desktop::start(folder.path(), empty()).await;
    for serial in ["new", "other"] {
        let serial = serial.to_owned();
        let blocked = Event::UsbNotAllowed { serial };
        desktop.events.send(blocked).await.unwrap();
    }
    desktop.until(|now| now.usb_blocked.len() == 2).await;

    let serial = "new".to_owned();
    desktop
        .events
        .send(Event::UsbReady { serial })
        .await
        .unwrap();
    desktop.until(|now| now.usb_blocked == ["other"]).await;
    assert!(desktop.status.borrow().phones.is_empty());
    desktop.quit().await;
}

#[tokio::test]
async fn a_countdown_ends_even_if_the_phone_is_gone() {
    let folder = tempfile::tempdir().unwrap();
    let kind = Kind::Countdown {
        seconds: 300,
        notify: true,
        sound: true,
    };
    let (deck, id) = add(&empty(), kind, 0);
    let mut desktop = Desktop::start(folder.path(), deck).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;
    layout(&mut phone).await;
    let running = vec![Countdown {
        component: id.0,
        left: 400,
        seconds: Some(90),
    }];
    phone.say(&FromPhone::Countdowns { running }).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(phone);

    let alert = timeout(Duration::from_secs(5), desktop.alerts.recv())
        .await
        .expect("in time")
        .unwrap();
    assert!(alert.notify && alert.sound);
    assert!(alert.text.contains("1:30"), "{alert:?}");
    desktop.quit().await;
}

#[tokio::test]
async fn a_button_knows_the_page_it_goes_to() {
    let folder = tempfile::tempdir().unwrap();
    let page = |page| Kind::Page {
        page: Some(PageId(page)),
    };
    let deck = empty();
    let home = deck.profiles[0].pages[0].id;
    let (deck, _) = add(&deck, page(home.0), 0);
    let (deck, _) = add(&deck, page(999), 1);
    let desktop = Desktop::start(folder.path(), deck).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;
    let shown = layout(&mut phone).await;
    let controls: Vec<&Control> = shown.pages[0]
        .components
        .iter()
        .map(|component| &component.control)
        .collect();
    let known = Control::Page { page: Some(home.0) };
    assert_eq!(controls, [&known, &Control::Page { page: None }]);
    desktop.quit().await;
}

#[tokio::test]
async fn a_website_gets_its_own_icon_when_it_is_there() {
    let folder = tempfile::tempdir().unwrap();
    let website = |url: &str| Kind::Website { url: url.into() };
    let (deck, _) = add(&empty(), website("example.com/page"), 0);
    let (deck, _) = add(&deck, website("nowhere.example"), 1);
    let mut desktop = Desktop::start(folder.path(), deck).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;

    let icons = |layout: &Layout| {
        let shown = layout.pages[0].components.iter();
        let icons: Vec<_> = shown.map(|shown| shown.face.icon.unwrap()).collect();
        icons
    };
    // Until its own is there, it shows the one for all websites.
    let after = loop {
        let icons = icons(&layout(&mut phone).await);
        assert!(icons[1].tint);
        if !icons[0].tint {
            break icons;
        }
        assert_eq!(icons[0], icons[1]);
    };
    let want = FromPhone::WantBlobs {
        ids: [after[0].blob].into(),
    };
    phone.say(&want).await.unwrap();
    assert_eq!(phone.picture().await.unwrap(), (after[0].blob, ICON.len()));
    desktop.until(|now| now.website_icons == 1).await;
    desktop.quit().await;
}

#[tokio::test]
async fn a_press_on_the_computer_tells_why_it_failed() {
    let folder = tempfile::tempdir().unwrap();
    let proof = folder.path().join("proof");
    let (deck, works) = add(&empty(), command(format!("touch {}", proof.display())), 0);
    let (deck, fails) = add(&deck, command("echo 'no such lamp' >&2; exit 3".into()), 1);
    let (deck, clock) = add(&deck, Kind::Stopwatch, 2);
    let mut desktop = Desktop::start(folder.path(), deck.clone()).await;
    let press = |id| move |answer| Request::Press(id, answer);
    desktop.ask(press(works)).await.unwrap();
    assert!(proof.exists());
    let error = desktop.ask(press(fails)).await.unwrap_err();
    assert!(error.ends_with("no such lamp"), "{error}");
    desktop
        .until(|now| now.failures.get(&fails) == Some(&error))
        .await;
    assert!(desktop.ask(press(clock)).await.is_err());
    assert!(desktop.ask(press(ComponentId(999))).await.is_err());

    desktop.locked.send(true).unwrap();
    let error = desktop.ask(press(works)).await.unwrap_err();
    assert!(error.contains("locked"), "{error}");
    let fixed = Component {
        kind: command("true".into()),
        ..deck.component(fails).unwrap().clone()
    };
    let fixed = Box::new(deck.update_component(fixed).unwrap());
    let set = |answer| Request::SetDeck(fixed, answer);
    desktop.ask(set).await.unwrap();
    desktop.until(|now| now.failures.is_empty()).await;
    desktop.quit().await;
}

#[tokio::test]
async fn the_computer_turns_the_pages_of_phones_that_can() {
    let folder = tempfile::tempdir().unwrap();
    let deck = empty();
    let (deck, media) = deck.add_page(deck.profiles[0].id, "Media").unwrap();
    let desktop = Desktop::start(folder.path(), deck).await;
    let turn = |page: &str, phone: Option<&str>| {
        let (page, phone) = (page.to_owned(), phone.map(str::to_owned));
        desktop.ask(|answer| Request::Turn {
            page,
            phone,
            answer,
        })
    };
    let error = turn("Media", None).await.unwrap_err();
    assert_eq!(error, "no phone is connected");

    let (identity, _) = Identity::generate().unwrap();
    let mut old = pair(&desktop, &identity).await;
    layout(&mut old).await;
    let error = turn("Media", None).await.unwrap_err();
    assert!(error.contains("too old"), "{error}");
    drop(old);

    let mut phone = connect_with(&desktop, &identity, &["turn"]).await.0;
    layout(&mut phone).await;
    turn("media", Some("test phone")).await.unwrap();
    loop {
        if let FromDesktop::States {
            page: Some(page), ..
        } = hear(&mut phone).await
        {
            assert_eq!(page, media.0);
            break;
        }
    }
    assert!(turn("Media", Some("Tablet")).await.is_err());
    let error = turn("Video", None).await.unwrap_err();
    assert!(error.ends_with("a page called Video"), "{error}");
    desktop.quit().await;
}

#[tokio::test]
async fn sound_that_cannot_change_says_so() {
    let folder = tempfile::tempdir().unwrap();
    let device = Some(OutputDevice {
        id: "gone".into(),
        name: "Headset".into(),
    });
    let (deck, output) = add(&empty(), Kind::Output { device }, 0);
    let (deck, level) = add(&deck, Kind::MicrophoneLevel, 1);
    let desktop = Desktop::start(folder.path(), deck).await;
    let press = |id| move |answer| Request::Press(id, answer);
    let error = desktop.ask(press(output)).await.unwrap_err();
    assert!(error.contains("not connected"), "{error}");
    desktop.ask(press(level)).await.unwrap();
    desktop.locked.send(true).unwrap();
    let error = desktop.ask(press(level)).await.unwrap_err();
    assert!(error.contains("locked"), "{error}");
    desktop.quit().await;
}

#[tokio::test]
async fn keys_are_pressed_once_the_user_allowed_it() {
    let bus = Bus::start();
    let portal = Portal::start(&bus).await;
    let folder = tempfile::tempdir().unwrap();
    let shortcut = Shortcut::default().toggled(Modifier::Super);
    let (deck, menu) = add(&empty(), Kind::Shortcut(shortcut), 0);
    let text = Kind::Text {
        text: "a".into(),
        enter: true,
    };
    let (deck, text) = add(&deck, text, 1);
    let press = |id| move |answer| Request::Press(id, answer);

    let mut desktop = Desktop::start_on(&bus, folder.path(), deck.clone()).await;
    desktop.until(|now| now.keys == KeyAccess::NotAllowed).await;
    let error = desktop.ask(press(menu)).await.unwrap_err();
    assert!(error.contains("allow"), "{error}");
    assert_eq!(portal.known.lock().unwrap().asked, 0, "a press never asks");

    portal.known.lock().unwrap().refuses = true;
    desktop.ask(Request::AllowKeys).await.unwrap();
    desktop.until(|now| now.keys == KeyAccess::NotAllowed).await;
    portal.known.lock().unwrap().refuses = false;
    desktop.ask(Request::AllowKeys).await.unwrap();
    desktop.until(|now| now.keys == KeyAccess::Allowed).await;
    desktop.ask(press(menu)).await.unwrap();
    desktop.ask(press(text)).await.unwrap();
    let typed = "+125 -125 +0x61 -0x61 +0xff0d -0xff0d";
    assert_eq!(portal.keys(), typed);

    desktop.locked.send(true).unwrap();
    assert!(desktop.ask(press(text)).await.is_err());
    assert_eq!(portal.keys(), typed, "not while the screen is locked");
    desktop.quit().await;

    let mut desktop = Desktop::start_on(&bus, folder.path(), deck).await;
    desktop.until(|now| now.keys == KeyAccess::Allowed).await;
    assert_eq!(portal.known.lock().unwrap().asked, 2, "not asked again");

    let known = portal.quit().await;
    let portal = Portal::start_with(
        &bus,
        Known {
            keys: vec![],
            ..known
        },
    )
    .await;
    desktop.until(|now| now.keys == KeyAccess::Allowed).await;
    // Its old session is gone with the portal, so it opens another, at the latest the second time.
    let first = desktop.ask(press(menu)).await;
    if first.is_err() {
        desktop.ask(press(menu)).await.unwrap();
    }
    assert_eq!(portal.keys(), "+125 -125");
    assert_eq!(portal.known.lock().unwrap().asked, 2, "not asked again");

    portal.close_session().await;
    desktop.until(|now| now.keys == KeyAccess::NotAllowed).await;
    desktop.quit().await;
}

#[tokio::test]
async fn a_button_shows_what_it_switches() {
    let folder = tempfile::tempdir().unwrap();
    let lamp = folder.path().join("lamp");
    let lamp = lamp.display();
    let toggle = Kind::Command {
        script: format!("test -e {lamp} && rm {lamp} || touch {lamp}"),
        confirm: false,
        shell: Shell::Plain,
        status: Some(StatusCommand {
            script: format!("test -e {lamp}"),
            shows: StatusShown::OnOff,
            every: 600,
        }),
    };
    let (deck, id) = add(&empty(), toggle, 0);
    let page = deck.profiles[0].pages[0].id;
    let desktop = Desktop::start(folder.path(), deck).await;
    let (identity, _) = Identity::generate().unwrap();
    let mut phone = pair(&desktop, &identity).await;
    let is_on = |state| match state {
        State::Action { on, .. } => on,
        other => panic!("{other:?}"),
    };
    assert_eq!(is_on(state(&mut phone, id).await), None, "nobody looks yet");
    let shown = FromPhone::PageShown { page: page.0 };
    phone.say(&shown).await.unwrap();
    assert_eq!(is_on(state(&mut phone, id).await), Some(false));
    phone.say(&tap(id)).await.unwrap();
    while is_on(state(&mut phone, id).await) != Some(true) {}
    desktop.quit().await;
}
