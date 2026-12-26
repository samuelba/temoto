//! The deck of a new user: enough to see what Temoto can do.

use temoto_deck::{
    Area, Deck, DeckError, Grid, Kind, Metric, MetricView, Orientation, Style, VolumeControl,
};

pub fn deck() -> Result<Deck, DeckError> {
    let grid = Grid::new(4, 7)?;
    let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait)?;
    let first = deck.profiles[0].pages[0].id;
    let deck = deck.rename_page(profile, first, "Home")?;
    let (deck, second) = deck.add_page(profile, "System")?;
    let gauge = |metric, view| Kind::System { metric, view };
    let clock = Kind::Clock {
        seconds: false,
        date: true,
    };
    let parts = [
        (first, clock, Area::new(0, 0, 4, 1)),
        (first, Kind::Media { player: None }, Area::new(0, 1, 4, 2)),
        (
            first,
            Kind::Volume(VolumeControl::Slider),
            Area::new(0, 3, 1, 4),
        ),
        (first, Kind::Microphone, Area::new(1, 3, 3, 2)),
        (
            first,
            Kind::Countdown { seconds: 300 },
            Area::new(1, 5, 2, 2),
        ),
        (first, Kind::Stopwatch, Area::new(3, 5, 1, 2)),
        (
            second,
            gauge(Metric::Cpu, MetricView::Graph),
            Area::new(0, 0, 4, 2),
        ),
        (
            second,
            gauge(Metric::Gpu, MetricView::Graph),
            Area::new(0, 2, 4, 2),
        ),
        (
            second,
            gauge(Metric::Memory, MetricView::Bar),
            Area::new(0, 4, 2, 1),
        ),
        (
            second,
            gauge(Metric::GpuMemory, MetricView::Bar),
            Area::new(2, 4, 2, 1),
        ),
        (
            second,
            gauge(Metric::CpuTemperature, MetricView::Value),
            Area::new(0, 5, 2, 1),
        ),
        (
            second,
            gauge(Metric::GpuTemperature, MetricView::Value),
            Area::new(2, 5, 2, 1),
        ),
        (
            second,
            gauge(Metric::PhoneBattery, MetricView::Bar),
            Area::new(0, 6, 4, 1),
        ),
    ];
    parts
        .into_iter()
        .try_fold(deck, |deck, (page, kind, area)| {
            let (deck, id) = deck.add_component(kind, Style::default())?;
            deck.place(profile, page, id, area)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_deck_fits() {
        let deck = deck().unwrap();
        deck.validate().unwrap();
        assert_eq!(deck.profiles[0].pages.len(), 2);
    }
}
