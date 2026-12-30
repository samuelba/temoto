//! What a deck consists of: a library of components, and profiles whose pages place them on a
//! grid. Nothing here does I/O. Changes return a new value and leave the old one as it was, so
//! the editor's undo only has to keep the old values.

mod component;
mod deck;
mod grid;
mod keys;
mod metric;
mod steps;
mod temperature;
mod website;

pub use component::{
    ClockFace, Component, ComponentId, Heat, IconSource, Kind, OutputDevice, PointerSpeed, Rgb,
    Shell, StatusCommand, StatusShown, Style, Touchpad, VolumeControl,
};
pub use deck::{
    Deck, DeckError, FollowedApp, MAX_APPS, MAX_PAGES, MAX_SHOWN, MAX_TEXT, Orientation, Page,
    PageId, Placement, Profile, ProfileId, Theme,
};
pub use grid::{Area, Grid, GridError, Size};
pub use keys::{Key, MAX_TYPED, Modifier, Shortcut};
pub use metric::{Measure, Metric, MetricOptions, MetricView, SpaceShown, SpeedUnit};
pub use steps::{MAX_STEPS, MAX_WAIT, Step};
pub use temperature::TemperatureUnit;
pub use website::Website;
