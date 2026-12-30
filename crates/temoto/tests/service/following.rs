//! Phones that turn to the page of the app in front.

use std::time::Duration;

use temoto_deck::{Deck, FollowedApp, PageId};
use temoto_link::identity::Identity;
use temoto_protocol::{ActionStatus, FromPhone};
use temoto_system::focused::Focused;
use tokio::time::{sleep, timeout};

use crate::desktop::{
    Desktop, add, command, connect_with, done, empty, layout, locked, pair, state, tap, turned,
};

#[tokio::test]
async fn a_phone_follows_the_app_in_front() {
    let folder = tempfile::tempdir().unwrap();
    let deck = empty();
    let (profile, home) = (deck.profiles[0].id, deck.profiles[0].pages[0].id);
    let (deck, media) = deck.add_page(profile, "Media").unwrap();
    let (deck, code) = deck.add_page(profile, "Code").unwrap();
    let follow = |deck: &Deck, page, app: &str| {
        deck.set_page_apps(profile, page, &[app.to_owned().into()])
            .unwrap()
    };
    let deck = follow(&follow(&deck, media, "vlc"), code, "zed");
    let (deck, button) = add(&deck, command("true".into()), 0);
    let mut desktop = Desktop::start(folder.path(), deck).await;
    let front = |app: &str| {
        let (id, title) = (app.to_owned(), String::new());
        desktop.focused.send(Focused::App { id, title }).unwrap();
    };
    front("vlc");
    let (identity, _) = Identity::generate().unwrap();
    drop(pair(&desktop, &identity).await);

    let mut phone = connect_with(&desktop, &identity, &["turn"]).await.0;
    layout(&mut phone).await;
    let shows = |page: PageId| FromPhone::PageShown { page: page.0 };
    phone.say(&shows(home)).await.unwrap();
    assert_eq!(turned(&mut phone).await, media);
    front("zed");
    assert_eq!(turned(&mut phone).await, code);
    front("vlc");
    sleep(Duration::from_millis(100)).await;
    front("gimp");
    assert_eq!(turned(&mut phone).await, home, "not to what was on the way");

    front("vlc");
    assert_eq!(turned(&mut phone).await, media);
    phone.say(&shows(code)).await.unwrap();
    phone.say(&tap(button)).await.unwrap();
    assert_eq!(state(&mut phone, button).await, done(ActionStatus::Running));
    for (is_locked, app) in [(true, "gimp"), (false, "zed")] {
        front(app);
        sleep(Duration::from_millis(700)).await;
        desktop.locked.send(is_locked).unwrap();
        while locked(&mut phone).await != is_locked {}
    }
    front("vlc");
    assert_eq!(turned(&mut phone).await, media, "it stayed in between");

    desktop.until(|now| now.knows_front).await;
    desktop.focused.send(Focused::Unknown).unwrap();
    desktop.until(|now| !now.knows_front).await;
    desktop.quit().await;
}

#[tokio::test]
async fn a_phone_follows_the_title_of_a_window() {
    let folder = tempfile::tempdir().unwrap();
    let deck = empty();
    let (profile, home) = (deck.profiles[0].id, deck.profiles[0].pages[0].id);
    let (deck, media) = deck.add_page(profile, "Media").unwrap();
    let video = FollowedApp::from("chrome".to_owned()).with_title("YouTube".to_owned());
    let deck = deck.set_page_apps(profile, media, &[video]).unwrap();
    let desktop = Desktop::start(folder.path(), deck).await;
    let tab = |title: String| {
        let id = "chrome".to_owned();
        desktop.focused.send(Focused::App { id, title }).unwrap();
    };
    tab("News".to_owned());
    let (identity, _) = Identity::generate().unwrap();
    drop(pair(&desktop, &identity).await);
    let mut phone = connect_with(&desktop, &identity, &["turn"]).await.0;
    layout(&mut phone).await;
    let shown = FromPhone::PageShown { page: home.0 };
    phone.say(&shown).await.unwrap();

    // Sooner than a window settles, for longer than it takes.
    for second in 0..12 {
        tab(format!("({second}) A video - YouTube"));
        sleep(Duration::from_millis(60)).await;
    }
    let turning = timeout(Duration::from_millis(100), turned(&mut phone));
    assert_eq!(turning.await, Ok(media), "while the title still changes");
    tab("News".to_owned());
    assert_eq!(turned(&mut phone).await, home);
    desktop.quit().await;
}
