//! The service's place on the bus, on a message bus of its own.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use futures_util::StreamExt as _;
use temoto::desktop::ipc::{self, Client, ClientError};
use temoto::service::request::{Comparing, KeyAccess, Request, Status};
use temoto::starter;
use temoto_deck::ComponentId;
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;
use zbus::Connection;

struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    fn start() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon is installed");
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        Self { daemon, address }
    }

    async fn connect(&self) -> Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

#[tokio::test]
async fn the_editor_reaches_the_service() {
    let bus = Bus::start();
    let client = Client::new(&bus.connect().await).await.unwrap();
    let early = client.status().await;
    assert!(matches!(early, Err(ClientError::NotRunning)), "{early:?}");

    let (requests, mut asked) = mpsc::channel(8);
    let service = bus.connect().await;
    assert!(ipc::serve(&service, requests.clone()).await.unwrap());
    let second = bus.connect().await;
    assert!(!ipc::serve(&second, requests).await.unwrap(), "only one");

    let (changes, changed) = watch::channel(Status::default());
    tokio::spawn(ipc::announce(service.clone(), changed));
    tokio::spawn(async move {
        while let Some(request) = asked.recv().await {
            match request {
                Request::Deck(answer) => answer.send(Ok(starter::deck().unwrap())).unwrap(),
                Request::SetDeck(deck, answer) => {
                    assert_eq!(*deck, starter::deck().unwrap());
                    answer.send(Err("the disk is full".into())).unwrap();
                }
                Request::Status(answer) => {
                    answer.send(Ok(changes.borrow().clone())).unwrap();
                }
                Request::AnswerDigits { digits, same } => {
                    changes.send_modify(|status| {
                        status.pairing = same;
                        let name = "Phone".into();
                        status.comparing = Some(Comparing { name, digits });
                    });
                }
                Request::Press(id, answer) => {
                    changes.send_modify(|status| {
                        status.failures.insert(id, "no such lamp".into());
                    });
                    answer.send(Err("no such lamp".into())).unwrap();
                }
                Request::AllowKeys(answer) => {
                    changes.send_modify(|status| status.keys = KeyAccess::Allowed);
                    answer.send(Ok(())).unwrap();
                }
                Request::AllowPointer(answer) => {
                    changes.send_modify(|status| status.pointer = KeyAccess::Allowed);
                    answer.send(Ok(())).unwrap();
                }
                other => panic!("{other:?}"),
            }
        }
    });

    let deck = client.deck().await.unwrap();
    assert_eq!(deck, starter::deck().unwrap());
    let refused = client.set_deck(&deck).await.unwrap_err();
    assert_eq!(refused.to_string(), "the disk is full");
    assert!(client.forget("not a fingerprint").await.is_err());

    let mut heard = client.changes().await.unwrap();
    client.answer_digits("012345", true).await.unwrap();
    timeout(Duration::from_secs(5), heard.next())
        .await
        .expect("in time")
        .unwrap();
    let status = client.status().await.unwrap();
    assert!(status.pairing);
    assert_eq!(status.comparing.unwrap().digits, "012345");

    let failed = client.press(ComponentId(7)).await.unwrap_err();
    assert_eq!(failed.to_string(), "no such lamp");
    let failures = client.status().await.unwrap().failures;
    assert_eq!(failures[&ComponentId(7)], "no such lamp");

    client.allow_keys().await.unwrap();
    let status = client.status().await.unwrap();
    assert_eq!(status.keys, KeyAccess::Allowed);
    assert_eq!(status.pointer, KeyAccess::Missing);
    client.allow_pointer().await.unwrap();
    assert_eq!(client.status().await.unwrap().pointer, KeyAccess::Allowed);

    service.release_name(ipc::BUS_NAME).await.unwrap();
    let end = timeout(Duration::from_secs(5), async {
        while heard.next().await.is_some() {}
    });
    end.await.expect("the changes end with the service");
}
