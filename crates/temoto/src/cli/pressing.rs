//! Pressing components from the command line.

use std::io::{self, Write as _};

use anyhow::{Context as _, bail};
use temoto_deck::{ComponentId, Deck};
use temoto_system::apps;

use crate::desktop::ipc::Client;
use crate::editor::catalog;
use crate::service::touch;

#[derive(Debug, PartialEq, Eq)]
struct Named {
    id: ComponentId,
    title: String,
    kind: &'static str,
}

pub async fn press(client: &Client, wanted: &str) -> anyhow::Result<()> {
    let id = find(&named(&client.deck().await?), wanted)?;
    Ok(client.press(id).await?)
}

pub async fn list(client: &Client) -> anyhow::Result<()> {
    let mut out = io::stdout().lock();
    for Named { id, title, kind } in named(&client.deck().await?) {
        let line = if title == kind {
            format!("{:>4}  {title}", id.0)
        } else {
            format!("{:>4}  {title} ({kind})", id.0)
        };
        writeln!(out, "{line}")?;
    }
    Ok(())
}

/// What can be pressed, as the editor calls it.
fn named(deck: &Deck) -> Vec<Named> {
    let page_name = |id| {
        let mut profiles = deck.profiles.iter();
        profiles.find_map(|profile| profile.page_name(id))
    };
    let app_name = |id: &str| apps::find(id).map(|app| app.name);
    deck.library
        .iter()
        .filter(|component| touch::press(deck, component.id).is_some())
        .map(|component| Named {
            id: component.id,
            title: catalog::title(component, app_name, page_name),
            kind: catalog::name(&component.kind),
        })
        .collect()
}

fn find(all: &[Named], wanted: &str) -> anyhow::Result<ComponentId> {
    let wanted = wanted.trim();
    let is_called = |named: &&Named| named.title.to_lowercase() == wanted.to_lowercase();
    let called: Vec<&Named> = all.iter().filter(is_called).collect();
    match called[..] {
        [one] => Ok(one.id),
        [] => {
            let id = wanted.parse().ok().map(ComponentId);
            let mut ids = all.iter().map(|named| named.id);
            ids.find(|each| Some(*each) == id).with_context(|| {
                format!("nothing to press is called {wanted}; see `temoto press --list`")
            })
        }
        _ => {
            let ids: Vec<String> = called.iter().map(|named| named.id.0.to_string()).collect();
            bail!(
                "several are called {wanted}; use one of these IDs: {}",
                ids.join(", ")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Grid, Kind, Orientation, Style};

    use super::*;

    fn deck() -> Deck {
        let grid = Grid::new(4, 6).unwrap();
        let (deck, _) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let website = || Kind::Website {
            url: "a.io".to_owned(),
        };
        let parts = [
            (Kind::Microphone, None),
            (Kind::Stopwatch, None),
            (website(), Some("Docs")),
            (website(), None),
            (website(), None),
        ];
        parts.into_iter().fold(deck, |deck, (kind, label)| {
            let style = Style {
                label: label.map(str::to_owned),
                ..Style::default()
            };
            deck.add_component(kind, style).unwrap().0
        })
    }

    #[test]
    fn components_are_found_by_what_the_editor_calls_them() {
        let deck = deck();
        let all = named(&deck);
        assert_eq!(all.len(), 4, "only the phone runs the stopwatch");
        let id = |index: usize| deck.library[index].id;
        assert_eq!(find(&all, "microphone").unwrap(), id(0));
        assert_eq!(find(&all, " Docs").unwrap(), id(2));
        assert_eq!(find(&all, &id(3).0.to_string()).unwrap(), id(3));
        let error = |wanted: &str| find(&all, wanted).unwrap_err().to_string();
        let both = format!("{}, {}", id(3).0, id(4).0);
        assert!(error("a.io").ends_with(&both), "{}", error("a.io"));
        assert!(error("Lamp").contains("--list"));
        assert!(error(&id(1).0.to_string()).contains("--list"));
    }
}
