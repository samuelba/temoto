//! The icon's menu, as `com.canonical.dbusmenu`.

#![expect(
    clippy::unused_self,
    clippy::used_underscore_binding,
    reason = "the interface asks for them"
)]

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use zbus::object_server::SignalEmitter;
use zbus::{OwnedVariant, Type, Variant, fdo, interface};

use super::Clicked;

pub const PATH: &str = "/MenuBar";
const ROOT: i32 = 0;
const ENTRIES: [(i32, Entry); 5] = [
    (1, Entry::Phones),
    (2, Entry::Separator),
    (3, Entry::Open),
    (4, Entry::Pair),
    (5, Entry::Quit),
];

type Properties = HashMap<String, OwnedVariant>;

/// One entry and, for the root, those under it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, Variant, OwnedVariant)]
pub struct Layout {
    id: i32,
    properties: Properties,
    children: Vec<OwnedVariant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    /// Which phones are connected.
    Phones,
    Separator,
    Open,
    Pair,
    Quit,
}

impl Entry {
    fn click(self) -> Option<Clicked> {
        match self {
            Self::Phones | Self::Separator => None,
            Self::Open => Some(Clicked::Open),
            Self::Pair => Some(Clicked::Pair),
            Self::Quit => Some(Clicked::Quit),
        }
    }
}

#[derive(Debug)]
pub struct Menu {
    clicked: mpsc::UnboundedSender<Clicked>,
    connected: Vec<String>,
    revision: u32,
}

impl Menu {
    pub const fn new(clicked: mpsc::UnboundedSender<Clicked>) -> Self {
        Self {
            clicked,
            connected: Vec::new(),
            revision: 1,
        }
    }

    /// The menu's new revision, if this changes it.
    pub fn show(&mut self, connected: Vec<String>) -> Option<u32> {
        if self.connected == connected {
            return None;
        }
        self.connected = connected;
        self.revision += 1;
        Some(self.revision)
    }

    fn properties(&self, id: i32) -> Option<Properties> {
        if id == ROOT {
            return Some([property("children-display", "submenu")].into());
        }
        let (_, entry) = ENTRIES.iter().find(|(known, _)| *known == id)?;
        let label = |text: &str| property("label", text);
        Some(match entry {
            Entry::Phones if self.connected.is_empty() => {
                [label("No phone connected"), property("enabled", false)].into()
            }
            Entry::Phones => {
                // An underscore marks the letter to press.
                let names = self.connected.join(", ").replace('_', "__");
                let text = format!("Connected: {names}");
                [label(&text), property("enabled", false)].into()
            }
            Entry::Separator => [property("type", "separator")].into(),
            Entry::Open => [label("Open Temoto")].into(),
            Entry::Pair => [label("Pair a Phone…")].into(),
            Entry::Quit => [label("Quit")].into(),
        })
    }

    fn layout(&self, parent: i32, depth: i32) -> Option<Layout> {
        let child = |id| {
            let layout = self.layout(id, 0)?;
            OwnedVariant::try_from(Variant::from(layout)).ok()
        };
        let children = if parent == ROOT && depth != 0 {
            ENTRIES.iter().filter_map(|(id, _)| child(*id)).collect()
        } else {
            Vec::new()
        };
        Some(Layout {
            id: parent,
            properties: self.properties(parent)?,
            children,
        })
    }

    fn click(&self, id: i32, event: &str) {
        let entry = ENTRIES.iter().find(|(known, _)| *known == id);
        if event == "clicked"
            && let Some(click) = entry.and_then(|(_, entry)| entry.click())
        {
            let _ = self.clicked.send(click);
        }
    }
}

fn property<'a>(name: &str, value: impl Into<Variant<'a>>) -> (String, OwnedVariant) {
    let value = OwnedVariant::try_from(value.into()).expect("plain values have no descriptors");
    (name.to_owned(), value)
}

fn unknown(id: i32) -> fdo::Error {
    fdo::Error::InvalidArgs(format!("no menu entry {id}"))
}

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> fdo::Result<(u32, Layout)> {
        let layout = self.layout(parent_id, recursion_depth);
        Ok((self.revision, layout.ok_or_else(|| unknown(parent_id))?))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, Properties)> {
        let ids = if ids.is_empty() {
            let entries = ENTRIES.iter().map(|(id, _)| *id);
            std::iter::once(ROOT).chain(entries).collect()
        } else {
            ids
        };
        ids.into_iter()
            .filter_map(|id| Some((id, self.properties(id)?)))
            .collect()
    }

    fn get_property(&self, id: i32, name: &str) -> fdo::Result<OwnedVariant> {
        self.properties(id)
            .ok_or_else(|| unknown(id))?
            .remove(name)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("no property {name}")))
    }

    fn event(&self, id: i32, event_id: &str, _data: Variant<'_>, _timestamp: u32) {
        self.click(id, event_id);
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedVariant, u32)>) -> Vec<i32> {
        let mut missing = Vec::new();
        for (id, event, _, _) in events {
            if self.properties(id).is_none() {
                missing.push(id);
            }
            self.click(id, &event);
        }
        missing
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(signal)]
    pub async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &'static str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &'static str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> (Menu, mpsc::UnboundedReceiver<Clicked>) {
        let (clicked, clicks) = mpsc::unbounded_channel();
        (Menu::new(clicked), clicks)
    }

    #[test]
    fn the_connected_phones_are_listed() {
        let (mut menu, _clicks) = menu();
        let label = |menu: &Menu| String::try_from(menu.get_property(1, "label").unwrap()).unwrap();
        assert_eq!(label(&menu), "No phone connected");
        assert_eq!(menu.show(vec!["My_Phone".into()]), Some(2));
        assert_eq!(menu.show(vec!["My_Phone".into()]), None);
        assert_eq!(label(&menu), "Connected: My__Phone");
        let (revision, layout) = menu.get_layout(ROOT, -1, Vec::new()).unwrap();
        assert_eq!((revision, layout.children.len()), (2, ENTRIES.len()));
        assert!(menu.get_layout(99, -1, Vec::new()).is_err());
    }

    #[test]
    fn only_clicks_count() {
        let (menu, mut clicks) = menu();
        menu.click(3, "hovered");
        menu.click(1, "clicked");
        assert!(clicks.try_recv().is_err());
        menu.click(4, "clicked");
        assert_eq!(clicks.try_recv(), Ok(Clicked::Pair));
    }
}
