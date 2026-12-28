//! Several things for one press.

use std::time::Duration;

use temoto::service::request::Request;
use temoto_deck::{Component, ComponentId, Kind, Shell, Step};
use temoto_link::identity::Identity;
use temoto_protocol::{Control, FromDesktop, FromPhone, Gesture};

use crate::desktop::{Desktop, add, command, connect_with, empty, hear, layout, pair};

fn run(script: String) -> Step {
    let shell = Shell::Plain;
    Step::Command { script, shell }
}

fn press(id: ComponentId) -> impl FnOnce(temoto::service::request::Answer<()>) -> Request {
    move |answer| Request::Press(id, answer)
}

#[tokio::test]
async fn steps_run_in_order_until_one_fails() {
    let folder = tempfile::tempdir().unwrap();
    let proof = folder.path().join("proof");
    let say = |word: &str| run(format!("echo {word} >> {}", proof.display()));
    let good = vec![say("one"), Step::Mute, Step::Wait { tenths: 1 }, say("two")];
    let bad = vec![say("three"), run("exit 4".into()), say("four")];
    let (deck, good) = add(&empty(), Kind::Sequence { steps: good }, 0);
    let (deck, bad) = add(&deck, Kind::Sequence { steps: bad }, 1);
    let desktop = Desktop::start(folder.path(), deck).await;
    desktop.ask(press(good)).await.unwrap();
    let error = desktop.ask(press(bad)).await.unwrap_err();
    assert!(error.starts_with("step 2 failed:"), "{error}");
    let ran = std::fs::read_to_string(&proof).unwrap();
    assert_eq!(ran, "one\ntwo\nthree\n");
    desktop.quit().await;
}

#[tokio::test]
async fn locking_the_screen_stops_the_steps_that_are_left() {
    let folder = tempfile::tempdir().unwrap();
    let (first, second) = (folder.path().join("first"), folder.path().join("second"));
    let touch = |path: &std::path::Path| run(format!("touch {}", path.display()));
    let steps = vec![touch(&first), Step::Wait { tenths: 5 }, touch(&second)];
    let (deck, id) = add(&empty(), Kind::Sequence { steps }, 0);
    let desktop = Desktop::start(folder.path(), deck).await;
    let lock = async {
        while !first.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        desktop.locked.send(true).unwrap();
    };
    let (pressed, ()) = tokio::join!(desktop.ask(press(id)), lock);
    let error = pressed.unwrap_err();
    assert!(error.ends_with("the screen is locked"), "{error}");
    assert!(!second.exists());
    desktop.quit().await;
}

#[tokio::test]
async fn a_long_press_turns_the_phone_that_was_pressed() {
    let folder = tempfile::tempdir().unwrap();
    let deck = empty();
    let (deck, media) = deck.add_page(deck.profiles[0].id, "Media").unwrap();
    let (deck, id) = add(&deck, command("exit 1".into()), 0);
    let page = Some(media);
    let holding = Component {
        hold: vec![run("true".into()), Step::Page { page }],
        ..deck.component(id).unwrap().clone()
    };
    let deck = deck.update_component(holding).unwrap();
    let desktop = Desktop::start(folder.path(), deck).await;
    let (identity, _) = Identity::generate().unwrap();
    drop(pair(&desktop, &identity).await);
    let mut phone = connect_with(&desktop, &identity, &["hold", "turn"]).await.0;
    let shown = layout(&mut phone).await;
    let button = Control::Button {
        confirm: false,
        hold: true,
    };
    assert_eq!(shown.pages[0].components[0].control, button);
    let held = FromPhone::Touched {
        component: id.0,
        gesture: Gesture::Hold,
    };
    phone.say(&held).await.unwrap();
    loop {
        if let FromDesktop::States {
            page: Some(page), ..
        } = hear(&mut phone).await
        {
            assert_eq!(page, media.0);
            break;
        }
    }
    desktop.quit().await;
}
