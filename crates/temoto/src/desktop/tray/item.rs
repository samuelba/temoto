//! The icon itself, as `org.kde.StatusNotifierItem`.

#![expect(
    clippy::unused_self,
    clippy::used_underscore_binding,
    reason = "the interface asks for them"
)]

use tokio::sync::mpsc;
use zbus::{ObjectPath, interface};

use super::Clicked;
use crate::desktop::APP_ID;

pub const PATH: &str = "/StatusNotifierItem";

type Pixmap = (i32, i32, Vec<u8>);

#[derive(Debug)]
pub struct Item {
    clicked: mpsc::UnboundedSender<Clicked>,
}

impl Item {
    pub const fn new(clicked: mpsc::UnboundedSender<Clicked>) -> Self {
        Self { clicked }
    }
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    /// A click, where the panel does not open the menu for it.
    fn activate(&self, _x: i32, _y: i32) {
        let _ = self.clicked.send(Clicked::Open);
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {}

    fn context_menu(&self, _x: i32, _y: i32) {}

    fn scroll(&self, _delta: i32, _orientation: &str) {}

    fn provide_xdg_activation_token(&self, token: String) {
        let _ = self.clicked.send(Clicked::Token(token));
    }

    #[zbus(property)]
    fn category(&self) -> &'static str {
        "Hardware"
    }

    #[zbus(property)]
    fn id(&self) -> &'static str {
        "temoto"
    }

    #[zbus(property)]
    fn title(&self) -> &'static str {
        "Temoto"
    }

    #[zbus(property)]
    fn status(&self) -> &'static str {
        "Active"
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_name(&self) -> String {
        format!("{APP_ID}-symbolic")
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<Pixmap> {
        Vec::new()
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<Pixmap>, String, String) {
        (String::new(), Vec::new(), "Temoto".into(), String::new())
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(super::menu::PATH)
    }
}
