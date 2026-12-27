//! One editor at a time: the open one owns a name on the session bus, and a second launch asks
//! it to come to the front.

use futures_util::{SinkExt as _, Stream, StreamExt as _};
use iced::futures::channel::mpsc::{UnboundedSender, unbounded};
use zbus::{Connection, connection, fdo, interface, proxy};

const BUS_NAME: &str = "dev.samuelba.Temoto";
const PATH: &str = "/dev/samuelba/Temoto";

/// What a second launch asks of the open editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Present {
    /// The activation token of the launch, if it had one.
    pub token: Option<String>,
    /// Whether to get ready to pair a phone.
    pub pair: bool,
}

#[derive(Debug)]
struct Editor {
    presents: UnboundedSender<Present>,
}

#[interface(name = "dev.samuelba.Temoto")]
impl Editor {
    /// `token` is an XDG activation token, or empty.
    fn present(&self, token: &str, pair: bool) -> fdo::Result<()> {
        let token = (!token.is_empty()).then(|| token.to_owned());
        self.presents
            .unbounded_send(Present { token, pair })
            .map_err(|_| fdo::Error::Failed("Temoto is closing".into()))
    }
}

#[proxy(
    interface = "dev.samuelba.Temoto",
    default_service = "dev.samuelba.Temoto",
    default_path = "/dev/samuelba/Temoto"
)]
trait Open {
    fn present(&self, token: &str, pair: bool) -> zbus::Result<()>;
}

/// Asks an open editor to come to the front. False when there is none.
pub async fn hand_over(present: &Present) -> bool {
    let asked = async {
        let bus = Connection::session().await?;
        let names = fdo::DBusProxy::new(&bus).await?;
        if !names.name_has_owner(BUS_NAME.try_into()?).await? {
            return Ok::<_, zbus::Error>(false);
        }
        let token = present.token.as_deref().unwrap_or_default();
        OpenProxy::new(&bus)
            .await?
            .present(token, present.pair)
            .await?;
        Ok(true)
    };
    asked
        .await
        .inspect_err(|error| tracing::debug!(%error, "no editor to hand over to"))
        .unwrap_or(false)
}

/// Owns the bus name while it is polled, and yields what second launches ask.
pub fn presents() -> impl Stream<Item = Present> {
    iced::stream::channel(4, async |mut output| {
        let (presents, mut asked) = unbounded();
        let serving = connection::Builder::session()
            .name(BUS_NAME)
            .serve_at(PATH, Editor { presents })
            .build();
        let _serving = match serving.await {
            Ok(serving) => serving,
            Err(error) => {
                tracing::info!(%error, "a second launch opens a second editor");
                return std::future::pending().await;
            }
        };
        while let Some(present) = asked.next().await {
            if output.send(present).await.is_err() {
                return;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presents_pass_through() {
        let (presents, mut asked) = unbounded();
        let editor = Editor { presents };
        editor.present("", true).unwrap();
        editor.present("token", false).unwrap();
        let mut next = || asked.try_recv().ok();
        assert_eq!(
            next(),
            Some(Present {
                token: None,
                pair: true
            })
        );
        assert_eq!(next().unwrap().token.as_deref(), Some("token"));
    }
}
