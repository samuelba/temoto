//! A compositor without a screen, which only tells about windows.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;
use std::time::Duration;

use tempfile::TempDir;
use wayland_protocols::ext::foreign_toplevel_list::v1::server::ext_foreign_toplevel_handle_v1::ExtForeignToplevelHandleV1;
use wayland_protocols::ext::foreign_toplevel_list::v1::server::ext_foreign_toplevel_list_v1::ExtForeignToplevelListV1;
use wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1;
use wayland_protocols_wlr::foreign_toplevel::v1::server::zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1;
use wayland_server::backend::ClientData;
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, ListeningSocket, New,
    Resource,
};

use cosmic::server::zcosmic_toplevel_handle_v1::ZcosmicToplevelHandleV1;
use cosmic::server::zcosmic_toplevel_info_v1::{self as info, ZcosmicToplevelInfoV1};

#[allow(
    clippy::all,
    clippy::pedantic,
    dead_code,
    non_camel_case_types,
    unsafe_code,
    unused,
    reason = "generated"
)]
mod cosmic {
    pub mod server {
        use wayland_protocols::ext::foreign_toplevel_list::v1::server::*;
        use wayland_protocols::ext::workspace::v1::server::*;
        use wayland_server;
        use wayland_server::protocol::*;

        pub mod __interfaces {
            use wayland_protocols::ext::foreign_toplevel_list::v1::server::__interfaces::*;
            use wayland_protocols::ext::workspace::v1::server::__interfaces::*;
            use wayland_server::protocol::__interfaces::*;
            wayland_scanner::generate_interfaces!("protocols/cosmic-toplevel-info-unstable-v1.xml");
        }
        use self::__interfaces::*;

        wayland_scanner::generate_server_code!("protocols/cosmic-toplevel-info-unstable-v1.xml");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Cosmic,
    Wlroots,
    /// Has no list of windows.
    Silent,
}

/// With the numbers that both protocols use.
#[derive(Debug, Clone, Copy)]
pub enum State {
    Maximized = 0,
    Minimized = 1,
    Activated = 2,
}

enum Order {
    Open(String, Vec<u8>),
    Set(String, Vec<u8>),
    Title(String, String),
    Close(String),
}

pub struct Compositor {
    folder: TempDir,
    orders: Sender<Order>,
}

impl Compositor {
    pub fn start(kind: Kind) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let socket = ListeningSocket::bind_absolute(folder.path().join("wayland")).unwrap();
        let (orders, received) = channel();
        thread::spawn(move || run(kind, &socket, &received));
        Self { folder, orders }
    }

    pub fn socket(&self) -> PathBuf {
        self.folder.path().join("wayland")
    }

    pub fn open(&self, app: &str, states: &[State]) {
        self.order(Order::Open(app.to_owned(), bytes(states)));
    }

    pub fn set(&self, app: &str, states: &[State]) {
        self.order(Order::Set(app.to_owned(), bytes(states)));
    }

    pub fn set_title(&self, app: &str, title: &str) {
        self.order(Order::Title(app.to_owned(), title.to_owned()));
    }

    pub fn close(&self, app: &str) {
        self.order(Order::Close(app.to_owned()));
    }

    fn order(&self, order: Order) {
        self.orders.send(order).unwrap();
    }
}

fn bytes(states: &[State]) -> Vec<u8> {
    let numbers = states.iter().map(|state| *state as u32);
    numbers.flat_map(u32::to_ne_bytes).collect()
}

struct Window {
    app: String,
    title: String,
    states: Vec<u8>,
    standard: Option<ExtForeignToplevelHandleV1>,
    cosmic: Option<ZcosmicToplevelHandleV1>,
    wlroots: Option<ZwlrForeignToplevelHandleV1>,
}

impl Window {
    fn tell_state(&self) {
        if let Some(window) = &self.cosmic {
            window.state(self.states.clone());
        }
        if let Some(window) = &self.wlroots {
            window.state(self.states.clone());
            window.done();
        }
    }

    fn tell_title(&self) {
        if let Some(window) = &self.standard {
            window.title(self.title.clone());
            window.done();
        }
        if let Some(window) = &self.wlroots {
            window.title(self.title.clone());
            window.done();
        }
    }

    fn tell_closed(&self) {
        if let Some(window) = &self.standard {
            window.closed();
        }
        if let Some(window) = &self.wlroots {
            window.closed();
        }
    }
}

#[derive(Default)]
struct Desktop {
    windows: Vec<Window>,
    standard: Option<ExtForeignToplevelListV1>,
    wlroots: Option<ZwlrForeignToplevelManagerV1>,
}

struct NoData;

impl ClientData for NoData {}

fn run(kind: Kind, socket: &ListeningSocket, orders: &Receiver<Order>) {
    let mut display = Display::<Desktop>::new().unwrap();
    let mut handle = display.handle();
    match kind {
        Kind::Cosmic => {
            handle.create_global::<Desktop, ExtForeignToplevelListV1, _>(1, ());
            handle.create_global::<Desktop, ZcosmicToplevelInfoV1, _>(3, ());
        }
        Kind::Wlroots => {
            handle.create_global::<Desktop, ZwlrForeignToplevelManagerV1, _>(3, ());
        }
        Kind::Silent => {}
    }
    let mut desktop = Desktop::default();
    loop {
        if let Some(stream) = socket.accept().unwrap() {
            handle.insert_client(stream, Arc::new(NoData)).unwrap();
        }
        match orders.try_recv() {
            Ok(order) => desktop.follow(order, &handle),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return,
        }
        display.dispatch_clients(&mut desktop).unwrap();
        display.flush_clients().unwrap();
        thread::sleep(Duration::from_millis(2));
    }
}

impl Desktop {
    fn follow(&mut self, order: Order, handle: &DisplayHandle) {
        match order {
            Order::Open(app, states) => {
                let mut window = Window {
                    app,
                    title: String::new(),
                    states,
                    standard: None,
                    cosmic: None,
                    wlroots: None,
                };
                self.tell(&mut window, handle);
                self.windows.push(window);
            }
            Order::Set(app, states) => {
                let mut windows = self.windows.iter_mut();
                let window = windows.find(|window| window.app == app).unwrap();
                window.states = states;
                window.tell_state();
            }
            Order::Title(app, title) => {
                let mut windows = self.windows.iter_mut();
                let window = windows.find(|window| window.app == app).unwrap();
                window.title = title;
                window.tell_title();
            }
            Order::Close(app) => {
                for window in self.windows.extract_if(.., |window| window.app == app) {
                    window.tell_closed();
                }
            }
        }
    }

    fn tell(&self, window: &mut Window, handle: &DisplayHandle) {
        if let Some(list) = &self.standard {
            let client = list.client().unwrap();
            let told = client
                .create_resource::<ExtForeignToplevelHandleV1, (), Self>(handle, 1, ())
                .unwrap();
            list.toplevel(&told);
            told.app_id(window.app.clone());
            window.standard = Some(told);
            window.tell_title();
        }
        if let Some(manager) = &self.wlroots {
            let client = manager.client().unwrap();
            let told = client
                .create_resource::<ZwlrForeignToplevelHandleV1, (), Self>(handle, 3, ())
                .unwrap();
            manager.toplevel(&told);
            told.app_id(window.app.clone());
            window.wlroots = Some(told);
            window.tell_title();
            window.tell_state();
        }
    }

    fn tell_all(&mut self, handle: &DisplayHandle) {
        let mut windows = std::mem::take(&mut self.windows);
        for window in &mut windows {
            self.tell(window, handle);
        }
        self.windows = windows;
    }
}

impl GlobalDispatch<ExtForeignToplevelListV1, ()> for Desktop {
    fn bind(
        desktop: &mut Self,
        handle: &DisplayHandle,
        _: &Client,
        list: New<ExtForeignToplevelListV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        desktop.standard = Some(init.init(list, ()));
        desktop.tell_all(handle);
    }
}

impl GlobalDispatch<ZwlrForeignToplevelManagerV1, ()> for Desktop {
    fn bind(
        desktop: &mut Self,
        handle: &DisplayHandle,
        _: &Client,
        manager: New<ZwlrForeignToplevelManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        desktop.wlroots = Some(init.init(manager, ()));
        desktop.tell_all(handle);
    }
}

impl GlobalDispatch<ZcosmicToplevelInfoV1, ()> for Desktop {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        info: New<ZcosmicToplevelInfoV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(info, ());
    }
}

impl Dispatch<ZcosmicToplevelInfoV1, ()> for Desktop {
    fn request(
        desktop: &mut Self,
        _: &Client,
        _: &ZcosmicToplevelInfoV1,
        request: info::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let info::Request::GetCosmicToplevel {
            cosmic_toplevel,
            foreign_toplevel,
        } = request
        {
            let told = init.init(cosmic_toplevel, ());
            let mut windows = desktop.windows.iter_mut();
            if let Some(window) =
                windows.find(|window| window.standard.as_ref() == Some(&foreign_toplevel))
            {
                window.cosmic = Some(told);
                window.tell_state();
            }
        }
    }
}

macro_rules! ignore_requests {
    ($($interface:ty),*) => {$(
        impl Dispatch<$interface, ()> for Desktop {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$interface,
                _: <$interface as Resource>::Request,
                (): &(),
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
            }
        }
    )*};
}

ignore_requests!(
    ExtForeignToplevelListV1,
    ExtForeignToplevelHandleV1,
    ZcosmicToplevelHandleV1,
    ZwlrForeignToplevelManagerV1,
    ZwlrForeignToplevelHandleV1
);
