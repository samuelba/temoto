//! The editor: a window to arrange the deck, which the service then sends to the phones.

mod app;
mod backups;
mod board;
pub(crate) mod catalog;
mod devices;
mod dialogs;
mod draft;
mod editing;
mod geometry;
mod keys;
mod pairing;
mod pictures;
#[cfg(test)]
mod preview;
mod scripts;
mod service;
mod sheet;
mod source;
mod steps;
mod style;
mod tile;
mod transfer;
mod updates;
mod view;

use anyhow::Context as _;
use iced::{Size, Task, window};

use crate::desktop::APP_ID;
use crate::desktop::activation;
use crate::desktop::window::{Present, hand_over};
use crate::storage::Storage;
use app::{App, raise};

const SMALLEST: Size = Size::new(960.0, 600.0);

/// Opens the window and returns when it is closed. An editor that is open already comes to the
/// front instead. Must run on the main thread, outside of any async runtime.
pub fn run(pair: bool) -> anyhow::Result<()> {
    let present = Present {
        token: activation::from_env(),
        pair,
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    if runtime.block_on(hand_over(&present)) {
        return Ok(());
    }
    drop(runtime);
    let storage = Storage::of_user()?;
    let geometry = storage.window();
    let boot = move || {
        let (app, look) = App::new(present.pair, Some(storage.clone()));
        let raised = present
            .token
            .clone()
            .map_or_else(Task::none, |token| raise(Some(token)));
        (app, Task::batch([look, raised]))
    };
    iced::application(boot, App::update, App::view)
        .title("Temoto")
        .theme(App::theme)
        .subscription(App::subscription)
        .antialiasing(true)
        .window(window::Settings {
            size: Size::new(geometry.width, geometry.height).max(SMALLEST),
            min_size: Some(SMALLEST),
            maximized: geometry.maximized,
            // It closes itself once everything is saved.
            exit_on_close_request: false,
            platform_specific: window::settings::PlatformSpecific {
                application_id: APP_ID.to_owned(),
                ..Default::default()
            },
            ..window::Settings::default()
        })
        .run()
        .context("cannot open the window")
}
