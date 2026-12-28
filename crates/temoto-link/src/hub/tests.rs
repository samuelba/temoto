use std::net::Ipv4Addr;

use temoto_protocol::{Codec, Gesture, Hex, Refusal, Secret, VERSION};
use tokio::io::{DuplexStream, duplex};
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::reception::{Ended, receive};
use super::session::SILENCE;
use super::*;
use crate::phone::{Greeting, PhoneError, TestPhone};
use crate::tls;
use crate::wire::{Heard, Wire};

type Phone = TestPhone<DuplexStream>;

struct Desktop {
    shared: Arc<Shared>,
    events: mpsc::Receiver<Event>,
}

fn identity() -> Identity {
    Identity::generate().unwrap().0
}

impl Desktop {
    fn new(paired: &[&Identity]) -> Self {
        let (events, received) = mpsc::channel(EVENTS);
        let paired = paired.iter().map(|phone| phone.fingerprint()).collect();
        let shared = Shared::new(&identity(), "desk".into(), "0".into(), paired, events);
        Self {
            shared: Arc::new(shared.unwrap()),
            events: received,
        }
    }

    fn plug(&self) -> (DuplexStream, JoinHandle<Ended>) {
        let (near, far) = duplex(64 * 1024);
        let shared = Arc::clone(&self.shared);
        let task = tokio::spawn(async move { receive(&shared, near, Transport::Usb, None).await });
        (far, task)
    }

    async fn phone(&self, identity: &Identity) -> (Phone, JoinHandle<Ended>) {
        let (stream, task) = self.plug();
        let phone = TestPhone::connect(stream, identity, Some(self.shared.desktop));
        (phone.await.unwrap(), task)
    }

    fn open(&self) -> Secret {
        self.shared.pairing().open().unwrap()
    }

    async fn event(&mut self) -> Event {
        self.events.recv().await.unwrap()
    }

    async fn link(&mut self) -> Link {
        match self.event().await {
            Event::Connected { link, .. } => link,
            other => panic!("{other:?}"),
        }
    }

    async fn compared(&mut self) -> Digits {
        match self.event().await {
            Event::Compare { digits, .. } => digits,
            other => panic!("{other:?}"),
        }
    }
}

fn refusal<T: std::fmt::Debug>(outcome: Result<T, PhoneError>) -> Refusal {
    match outcome {
        Err(PhoneError::Refused(reason)) => reason,
        other => panic!("{other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_strange_phone_is_refused_unless_pairing_is_open() {
    let desktop = Desktop::new(&[]);
    let (mut phone, task) = desktop.phone(&identity()).await;
    assert_eq!(refusal(phone.greet().await), Refusal::NotPaired);
    assert_eq!(task.await.unwrap(), Ended::Closed);
}

#[tokio::test(start_paused = true)]
async fn the_qr_code_pairs_one_phone() {
    let mut desktop = Desktop::new(&[]);
    let secret = desktop.open();
    let (first, second) = (identity(), identity());

    let (mut phone, _task) = desktop.phone(&first).await;
    let (mut late, _late_task) = desktop.phone(&second).await;
    assert_eq!(phone.greet().await.unwrap(), Greeting::PairFirst);
    assert_eq!(late.greet().await.unwrap(), Greeting::PairFirst);
    phone.pair_with_secret(secret).await.unwrap();
    assert_eq!(
        refusal(late.pair_with_secret(secret).await),
        Refusal::Expired
    );
    let Event::Paired { phone: paired } = desktop.event().await else {
        panic!("not paired");
    };
    assert_eq!(paired.fingerprint, first.fingerprint());
    assert_eq!(paired.name, "Test phone");
    desktop.link().await;

    drop(phone);
    let (mut again, _task) = desktop.phone(&first).await;
    assert_eq!(again.greet().await.unwrap(), Greeting::Welcome);
}

#[tokio::test(start_paused = true)]
async fn a_wrong_secret_is_refused() {
    let desktop = Desktop::new(&[]);
    desktop.open();
    let (mut phone, _task) = desktop.phone(&identity()).await;
    phone.greet().await.unwrap();
    let wrong = Secret(Hex([0; 16]));
    assert_eq!(
        refusal(phone.pair_with_secret(wrong).await),
        Refusal::Expired
    );
}

#[tokio::test(start_paused = true)]
async fn both_sides_show_the_same_digits() {
    let mut desktop = Desktop::new(&[]);
    desktop.open();
    let (mut phone, _task) = desktop.phone(&identity()).await;
    phone.greet().await.unwrap();
    let on_phone = phone.pair_with_code().await.unwrap();
    let on_desktop = desktop.compared().await;
    assert_eq!(on_phone, on_desktop);

    desktop.shared.pairing().answer(on_desktop, true);
    phone.welcomed().await.unwrap();
    assert!(matches!(desktop.event().await, Event::CompareEnded { .. }));
    assert!(matches!(desktop.event().await, Event::Paired { .. }));
}

#[tokio::test(start_paused = true)]
async fn different_digits_turn_the_phone_away() {
    let mut desktop = Desktop::new(&[]);
    desktop.open();
    let phone_identity = identity();
    let (mut phone, _task) = desktop.phone(&phone_identity).await;
    phone.greet().await.unwrap();
    phone.pair_with_code().await.unwrap();
    let digits = desktop.compared().await;
    desktop.shared.pairing().answer(digits, false);
    assert_eq!(refusal(phone.welcomed().await), Refusal::Declined);
    assert!(!desktop.shared.is_paired(phone_identity.fingerprint()));
}

#[tokio::test(start_paused = true)]
async fn nobody_answering_ends_the_comparison() {
    let mut desktop = Desktop::new(&[]);
    desktop.open();
    let (mut phone, _task) = desktop.phone(&identity()).await;
    phone.greet().await.unwrap();
    phone.pair_with_code().await.unwrap();
    desktop.compared().await;
    assert_eq!(refusal(phone.welcomed().await), Refusal::Expired);
    assert!(matches!(desktop.event().await, Event::CompareEnded { .. }));
}

#[tokio::test(start_paused = true)]
async fn a_phone_that_leaves_ends_the_comparison() {
    let mut desktop = Desktop::new(&[]);
    desktop.open();
    let (mut phone, task) = desktop.phone(&identity()).await;
    phone.greet().await.unwrap();
    phone.pair_with_code().await.unwrap();
    desktop.compared().await;
    phone.close().await.unwrap();
    assert!(matches!(desktop.event().await, Event::CompareEnded { .. }));
    assert_eq!(task.await.unwrap(), Ended::Closed);
}

#[tokio::test(start_paused = true)]
async fn a_nonce_other_than_the_promised_one_is_refused() {
    let desktop = Desktop::new(&[]);
    desktop.open();
    let (mut phone, _task) = desktop.phone(&identity()).await;
    phone.greet().await.unwrap();
    let commitment = Hex([1; 32]);
    phone
        .say(&FromPhone::PairWithCode { commitment })
        .await
        .unwrap();
    assert!(matches!(
        phone.hear().await.unwrap(),
        FromDesktop::PairNonce { .. }
    ));
    let nonce = Hex([2; 32]);
    phone.say(&FromPhone::PairReveal { nonce }).await.unwrap();
    assert_eq!(refusal(phone.welcomed().await), Refusal::Declined);
}

/// Somebody in between answers the phone as a desktop, and the desktop as a phone.
#[tokio::test(start_paused = true)]
async fn somebody_in_between_changes_the_digits() {
    let mut desktop = Desktop::new(&[]);
    desktop.open();
    let mut impostor = Desktop::new(&[]);
    impostor.open();
    let (stream, _task) = impostor.plug();
    let mut victim = TestPhone::connect(stream, &identity(), None).await.unwrap();
    victim.greet().await.unwrap();
    let on_phone = victim.pair_with_code().await.unwrap();
    impostor.compared().await;

    let (mut relayed, _task) = desktop.phone(&identity()).await;
    relayed.greet().await.unwrap();
    relayed.pair_with_code().await.unwrap();
    assert_ne!(desktop.compared().await, on_phone);
}

/// They would see the desktop's digits first, and try again until these match the victim's.
#[tokio::test(start_paused = true)]
async fn nobody_can_try_digits_unseen() {
    let mut desktop = Desktop::new(&[]);
    desktop.open();
    let mut refused = 0;
    for _ in 0..5 {
        let (mut attacker, task) = desktop.phone(&identity()).await;
        attacker.greet().await.unwrap();
        let commitment = Hex([1; 32]);
        attacker
            .say(&FromPhone::PairWithCode { commitment })
            .await
            .unwrap();
        match attacker.hear().await.unwrap() {
            FromDesktop::PairNonce { .. } => {}
            FromDesktop::Refused { .. } => refused += 1,
            other => panic!("{other:?}"),
        }
        drop(attacker);
        task.await.unwrap();
    }
    assert_eq!(refused, 4);
    assert!(desktop.events.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn another_version_is_refused() {
    let phone = identity();
    let desktop = Desktop::new(&[&phone]);
    let (mut phone, _task) = desktop.phone(&phone).await;
    let hello = FromPhone::Hello {
        version: VERSION + 1,
        app: String::new(),
        device: String::new(),
        width: 1,
        height: 1,
        knows: BTreeSet::new(),
    };
    phone.say(&hello).await.unwrap();
    assert_eq!(refusal(phone.welcomed().await), Refusal::Version);
}

#[tokio::test(start_paused = true)]
async fn a_newer_phone_is_understood_as_far_as_possible() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (stream, task) = desktop.plug();
    let (stream, _) = tls::connect(stream, &known, None).await.unwrap();
    let mut wire = Wire::new(stream, Codec::default());
    let say = |json: &'static str| [Frame::Message(Bytes::from_static(json.as_bytes()))];
    let hello = r#"{"type":"hello","version":2,"app":"9.0.0","device":"New","width":1,"height":1,
        "knows":["later"],"later":1}"#;
    wire.send(say(hello)).await.unwrap();
    let Some(Event::Connected { phone, .. }) = desktop.events.recv().await else {
        panic!("it was not let in");
    };
    assert_eq!(phone.knows, BTreeSet::from(["later".to_owned()]));
    wire.send(say(r#"{"type":"later","some":[1]}"#))
        .await
        .unwrap();
    wire.say(&FromPhone::PageShown { page: 3 }).await.unwrap();
    let Some(Event::Said { message, .. }) = desktop.events.recv().await else {
        panic!("it was cut off");
    };
    assert_eq!(message, FromPhone::PageShown { page: 3 });
    assert!(!task.is_finished());
}

#[tokio::test(start_paused = true)]
async fn messages_and_pictures_get_through() {
    let phone = identity();
    let mut desktop = Desktop::new(&[&phone]);
    let (mut phone, _task) = desktop.phone(&phone).await;
    phone.greet().await.unwrap();
    let link = desktop.link().await;

    let touched = FromPhone::Touched {
        component: 7,
        gesture: Gesture::Tap,
    };
    phone.say(&touched).await.unwrap();
    let Event::Said {
        connection,
        message,
    } = desktop.event().await
    else {
        panic!("nothing was said");
    };
    assert_eq!((connection, message), (link.connection(), touched));

    link.show(Hex([9; 16]), Bytes::from(vec![1; 100_000]))
        .unwrap();
    assert_eq!(phone.picture().await.unwrap(), (Hex([9; 16]), 100_000));
}

#[tokio::test(start_paused = true)]
async fn a_removed_phone_is_cut_off_and_stays_out() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (mut phone, task) = desktop.phone(&known).await;
    phone.greet().await.unwrap();
    let link = desktop.link().await;

    desktop.shared.forget(known.fingerprint());
    assert_eq!(task.await.unwrap(), Ended::Closed);
    assert!(matches!(phone.hear().await, Err(PhoneError::Closed)));
    assert!(link.say(&FromDesktop::Alive).is_err());

    let (mut phone, _task) = desktop.phone(&known).await;
    assert_eq!(refusal(phone.greet().await), Refusal::NotPaired);
}

#[tokio::test(start_paused = true)]
async fn a_newer_connection_replaces_the_older() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (mut old, old_task) = desktop.phone(&known).await;
    old.greet().await.unwrap();
    let old_link = desktop.link().await;

    let (mut new, _task) = desktop.phone(&known).await;
    new.greet().await.unwrap();
    let new_link = desktop.link().await;
    let Event::Disconnected { connection, .. } = desktop.event().await else {
        panic!("the old one stays");
    };
    assert_eq!(connection, old_link.connection());
    assert_eq!(old_task.await.unwrap(), Ended::Closed);
    new_link.say(&FromDesktop::PairFirst).unwrap();
    assert_eq!(new.hear().await.unwrap(), FromDesktop::PairFirst);
}

#[tokio::test(start_paused = true)]
async fn a_silent_phone_counts_as_gone() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (mut phone, task) = desktop.phone(&known).await;
    phone.greet().await.unwrap();
    desktop.link().await;
    let since = Instant::now();
    assert_eq!(task.await.unwrap(), Ended::Silent);
    assert_eq!(since.elapsed().as_secs(), SILENCE.as_secs());
    assert!(matches!(desktop.event().await, Event::Disconnected { .. }));
}

/// As over USB, where nothing takes the bytes once the app is gone.
#[tokio::test(start_paused = true)]
async fn a_stuck_phone_is_noticed_as_fast() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (mut phone, task) = desktop.phone(&known).await;
    phone.greet().await.unwrap();
    let since = Instant::now();
    let link = desktop.link().await;
    link.show(Hex([1; 16]), Bytes::from(vec![0; 1_000_000]))
        .unwrap();
    assert_eq!(task.await.unwrap(), Ended::Silent);
    assert_eq!(since.elapsed().as_secs(), SILENCE.as_secs());
}

/// A picture that takes longer than the time after which a silent phone counts as gone.
#[tokio::test(start_paused = true)]
async fn a_slow_phone_that_is_alive_stays() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (stream, task) = desktop.plug();
    let (stream, _) = tls::connect(stream, &known, None).await.unwrap();
    let mut wire = Wire::new(stream, Codec::default());
    let hello = FromPhone::Hello {
        version: VERSION,
        app: String::new(),
        device: String::new(),
        width: 1,
        height: 1,
        knows: BTreeSet::new(),
    };
    wire.say(&hello).await.unwrap();
    let link = desktop.link().await;
    link.show(Hex([1; 16]), Bytes::from(vec![0; 1_000_000]))
        .unwrap();
    let since = Instant::now();
    while since.elapsed() < SILENCE * 4 {
        tokio::time::sleep(Duration::from_secs(5)).await;
        wire.say(&FromPhone::Alive).await.unwrap();
    }
    assert!(!task.is_finished());
    let welcome = wire.hear::<FromDesktop>().await.unwrap();
    assert!(matches!(
        welcome,
        Some(Heard::Message(FromDesktop::Welcome { .. }))
    ));
    let picture = wire.hear::<FromDesktop>().await.unwrap();
    assert!(matches!(picture, Some(Heard::Blob(_, bytes)) if bytes.len() == 1_000_000));
}

#[tokio::test(start_paused = true)]
async fn the_desktop_says_that_it_is_alive() {
    let known = identity();
    let desktop = Desktop::new(&[&known]);
    let (mut phone, _task) = desktop.phone(&known).await;
    phone.greet().await.unwrap();
    let since = Instant::now();
    for _ in 0..2 {
        assert_eq!(phone.hear().await.unwrap(), FromDesktop::Alive);
    }
    assert!(since.elapsed() < SILENCE);
}

/// As when the service is busy: the end must still be told once there is room.
#[tokio::test(start_paused = true)]
async fn an_end_is_told_even_when_events_pile_up() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (mut phone, task) = desktop.phone(&known).await;
    phone.greet().await.unwrap();
    desktop.link().await;
    for page in 0..u32::try_from(EVENTS).unwrap() {
        phone.say(&FromPhone::PageShown { page }).await.unwrap();
    }
    phone.close().await.unwrap();
    assert_eq!(task.await.unwrap(), Ended::Closed);
    for _ in 0..EVENTS {
        assert!(matches!(desktop.event().await, Event::Said { .. }));
    }
    assert!(matches!(desktop.event().await, Event::Disconnected { .. }));
}

#[tokio::test(start_paused = true)]
async fn nonsense_ends_the_connection() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);

    let (mut phone, task) = desktop.phone(&known).await;
    phone.greet().await.unwrap();
    let secret = Secret(Hex([0; 16]));
    phone
        .say(&FromPhone::PairWithSecret { secret })
        .await
        .unwrap();
    assert_eq!(task.await.unwrap(), Ended::Broken);
    desktop.link().await;

    let (stream, task) = desktop.plug();
    let (stream, _) = tls::connect(stream, &known, None).await.unwrap();
    let mut wire = Wire::new(stream, Codec::default());
    let huge = Frame::Message(vec![b' '; 20_000].into());
    wire.send([huge]).await.unwrap();
    assert_eq!(task.await.unwrap(), Ended::Broken);

    let (stream, task) = desktop.plug();
    let mut stream = stream;
    tokio::io::AsyncWriteExt::write_all(&mut stream, b"GET / HTTP/1.1\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(task.await.unwrap(), Ended::Broken);
}

#[tokio::test(start_paused = true)]
async fn a_phone_that_falls_behind_is_cut_off() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (mut phone, task) = desktop.phone(&known).await;
    phone.greet().await.unwrap();
    let link = desktop.link().await;
    let behind = (0..=OUTGOING).any(|_| link.say(&FromDesktop::PairFirst).is_err());
    assert!(behind);
    assert_eq!(task.await.unwrap(), Ended::Closed);
}

#[tokio::test(start_paused = true)]
async fn an_aborted_connection_is_still_reported() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (mut phone, task) = desktop.phone(&known).await;
    phone.greet().await.unwrap();
    desktop.link().await;
    task.abort();
    assert!(matches!(desktop.event().await, Event::Disconnected { .. }));
}

#[tokio::test(start_paused = true)]
async fn nobody_is_let_in_after_the_end() {
    let known = identity();
    let mut desktop = Desktop::new(&[&known]);
    let (mut phone, task) = desktop.phone(&known).await;
    desktop.shared.end_all();
    assert!(matches!(phone.greet().await, Err(PhoneError::Closed)));
    assert_eq!(task.await.unwrap(), Ended::Closed);
    assert!(desktop.events.try_recv().is_err());
}

#[tokio::test]
async fn a_phone_pairs_over_the_network() {
    let (hub, mut events) = Hub::start(Config {
        identity: identity(),
        name: "desk".into(),
        app: "0".into(),
        port: 0,
        announce: false,
        paired: BTreeSet::new(),
        usb: BTreeSet::new(),
    })
    .await
    .unwrap();
    let offer = hub.open_pairing().unwrap();
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, offer.port))
        .await
        .unwrap();
    let phone = identity();
    let mut phone = TestPhone::connect(stream, &phone, Some(offer.desktop))
        .await
        .unwrap();
    phone.greet().await.unwrap();
    phone.pair_with_secret(offer.secret).await.unwrap();
    let Some(Event::Paired { phone: paired }) = events.recv().await else {
        panic!("not paired");
    };
    assert_eq!(
        paired.transport,
        Transport::Network(Ipv4Addr::LOCALHOST.into())
    );
    hub.shut_down().await;
    assert!(matches!(phone.hear().await, Err(PhoneError::Closed)));
}
