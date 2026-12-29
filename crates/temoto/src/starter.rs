//! The deck of a new user: enough to see what Temoto can do.

use temoto_deck::{
    Area, ClockFace, Deck, DeckError, Grid, Kind, Orientation, Style, VolumeControl,
};

use crate::templates::Template;

pub fn deck() -> Result<Deck, DeckError> {
    let grid = Grid::new(4, 7)?;
    let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait)?;
    let first = deck.profiles[0].pages[0].id;
    let deck = deck.rename_page(profile, first, "Home")?;
    let clock = Kind::Clock {
        seconds: false,
        date: true,
        face: ClockFace::Digital,
    };
    let parts = [
        (clock, Area::new(0, 0, 4, 1)),
        (Kind::Media { player: None }, Area::new(0, 1, 4, 2)),
        (Kind::Volume(VolumeControl::Slider), Area::new(0, 3, 1, 4)),
        (Kind::Microphone, Area::new(1, 3, 3, 2)),
        (Kind::countdown(300), Area::new(1, 5, 2, 2)),
        (Kind::Stopwatch, Area::new(3, 5, 1, 2)),
    ];
    let deck = parts.into_iter().try_fold(deck, |deck, (kind, area)| {
        let (deck, id) = deck.add_component(kind, Style::default())?;
        deck.place(profile, first, id, area)
    })?;
    let (deck, _) = Template::System.add_to(&deck, profile)?;
    Ok(deck)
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
