//! Phones that turn to the page of the app in front.

use std::time::Duration;

use temoto_deck::{Deck, PageId};
use temoto_link::identity::Identity;
use temoto_protocol::{ActionStatus, FromPhone};
use temoto_system::focused::Focused;
use tokio::time::sleep;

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
        deck.set_page_apps(profile, page, &[app.to_owned()])
            .unwrap()
    };
    let deck = follow(&follow(&deck, media, "vlc"), code, "zed");
    let (deck, button) = add(&deck, command("true".into()), 0);
    let mut desktop = Desktop::start(folder.path(), deck).await;
    let front = |app: &str| {
        let app = Focused::App(app.to_owned());
        desktop.focused.send(app).unwrap();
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
