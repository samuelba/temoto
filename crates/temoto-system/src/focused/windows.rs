//! The open windows, as the compositor tells about them.

use std::collections::HashMap;

use wayland_client::backend::ObjectId;
use wayland_client::globals::{BindError, GlobalList, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::{
    self as listed, ExtForeignToplevelHandleV1,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::{
    self as list, ExtForeignToplevelListV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self as handle, ZwlrForeignToplevelHandleV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self as manager, ZwlrForeignToplevelManagerV1,
};

use super::cosmic::client::zcosmic_toplevel_handle_v1::{self as detail, ZcosmicToplevelHandleV1};
use super::cosmic::client::zcosmic_toplevel_info_v1::ZcosmicToplevelInfoV1;

#[derive(Debug, Default)]
struct Window {
    app: String,
    title: String,
    is_active: bool,
    is_minimized: bool,
    /// Higher the later it came to the front.
    turn: u64,
    detail: Option<ZcosmicToplevelHandleV1>,
}

/// What the window in front calls its app, and its own title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Front {
    pub app: String,
    pub title: String,
}

#[derive(Debug, Default)]
pub struct Windows {
    open: HashMap<ObjectId, Window>,
    turns: u64,
    /// Tells more about the windows of the standard list on COSMIC.
    info: Option<ZcosmicToplevelInfoV1>,
}

impl Windows {
    pub fn bind(globals: &GlobalList, queue: &QueueHandle<Self>) -> Result<Self, BindError> {
        // The first version has a list of its own.
        let info = globals.bind::<ZcosmicToplevelInfoV1, _, _>(queue, 2..=2, ());
        let info = if let Ok(info) = info {
            globals.bind::<ExtForeignToplevelListV1, _, _>(queue, 1..=1, ())?;
            Some(info)
        } else {
            globals.bind::<ZwlrForeignToplevelManagerV1, _, _>(queue, 1..=3, ())?;
            None
        };
        Ok(Self {
            info,
            ..Self::default()
        })
    }

    /// A window stays in front while a panel or a launcher has the keyboard.
    pub fn front(&self) -> Option<Front> {
        let last = self
            .open
            .values()
            .filter(|window| window.turn > 0 && !window.app.is_empty())
            .max_by_key(|window| (window.is_active, window.turn))?;
        (last.is_active || !last.is_minimized).then(|| Front {
            app: last.app.clone(),
            title: last.title.clone(),
        })
    }

    fn change(&mut self, id: &ObjectId, change: impl FnOnce(&mut Window)) {
        if let Some(window) = self.open.get_mut(id) {
            change(window);
        }
    }

    fn set_state(&mut self, id: &ObjectId, is_active: bool, is_minimized: bool) {
        self.turns += 1;
        let turn = self.turns;
        self.change(id, |window| {
            if is_active && !window.is_active {
                window.turn = turn;
            }
            window.is_active = is_active;
            window.is_minimized = is_minimized;
        });
    }

    fn close(&mut self, id: &ObjectId) {
        if let Some(detail) = self.open.remove(id).and_then(|window| window.detail) {
            detail.destroy();
        }
    }
}

/// Whether a list of states, as numbers of four bytes, has this one.
fn has(states: &[u8], wanted: u32) -> bool {
    let (states, _) = states.as_chunks();
    states
        .iter()
        .any(|state| u32::from_ne_bytes(*state) == wanted)
}

impl Dispatch<WlRegistry, GlobalListContents> for Windows {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Windows {
    fn event(
        windows: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: manager::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            windows.open.insert(toplevel.id(), Window::default());
        }
    }

    event_created_child!(Self, ZwlrForeignToplevelManagerV1, [
        manager::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Windows {
    fn event(
        windows: &mut Self,
        window: &ZwlrForeignToplevelHandleV1,
        event: handle::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = window.id();
        match event {
            handle::Event::AppId { app_id } => windows.change(&id, |window| window.app = app_id),
            handle::Event::Title { title } => windows.change(&id, |window| window.title = title),
            handle::Event::State { state } => {
                let is_active = has(&state, handle::State::Activated.into());
                let is_minimized = has(&state, handle::State::Minimized.into());
                windows.set_state(&id, is_active, is_minimized);
            }
            handle::Event::Closed => {
                windows.close(&id);
                window.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Windows {
    fn event(
        windows: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: list::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let list::Event::Toplevel { toplevel } = event
            && let Some(info) = &windows.info
        {
            let id = toplevel.id();
            let detail = Some(info.get_cosmic_toplevel(&toplevel, queue, id.clone()));
            let window = Window {
                detail,
                ..Window::default()
            };
            windows.open.insert(id, window);
        }
    }

    event_created_child!(Self, ExtForeignToplevelListV1, [
        list::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Windows {
    fn event(
        windows: &mut Self,
        window: &ExtForeignToplevelHandleV1,
        event: listed::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = window.id();
        match event {
            listed::Event::AppId { app_id } => windows.change(&id, |window| window.app = app_id),
            listed::Event::Title { title } => windows.change(&id, |window| window.title = title),
            listed::Event::Closed => {
                windows.close(&id);
                window.destroy();
            }
            _ => {}
        }
    }
}

/// It knows the window of the standard list that it is about.
impl Dispatch<ZcosmicToplevelHandleV1, ObjectId> for Windows {
    fn event(
        windows: &mut Self,
        _: &ZcosmicToplevelHandleV1,
        event: detail::Event,
        id: &ObjectId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let detail::Event::State { state } = event {
            let is_active = has(&state, detail::State::Activated.into());
            let is_minimized = has(&state, detail::State::Minimized.into());
            windows.set_state(id, is_active, is_minimized);
        }
    }
}

// Its events with windows are only sent to the first version.
wayland_client::delegate_noop!(Windows: ignore ZcosmicToplevelInfoV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_are_found_in_their_list() {
        let states: Vec<u8> = [0_u32, 2].into_iter().flat_map(u32::to_ne_bytes).collect();
        assert!(has(&states, 2));
        assert!(!has(&states, 1));
        assert!(!has(&[], 0));
    }
}
