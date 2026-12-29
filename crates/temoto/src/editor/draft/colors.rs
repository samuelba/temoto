//! The colors that the deck uses already, to use them again.

use std::cmp::Reverse;

use temoto_deck::Rgb;

use super::{Draft, Field};

/// Two rows below the picker.
const MOST: usize = 16;

impl Draft {
    /// The colors of all profiles, the most used first. Leaves out `open`, which is being set, so
    /// that nothing moves meanwhile.
    pub fn used_colors(&self, open: Field) -> Vec<Rgb> {
        let mut counted: Vec<(Rgb, usize)> = Vec::new();
        for (_, color) in self.colors().filter(|(field, _)| !self.sets(open, *field)) {
            match counted.iter_mut().find(|(known, _)| *known == color) {
                Some((_, count)) => *count += 1,
                None => counted.push((color, 1)),
            }
        }
        counted.sort_by_key(|(_, count)| Reverse(*count));
        counted
            .into_iter()
            .map(|(color, _)| color)
            .take(MOST)
            .collect()
    }

    /// Whether setting the color of `open` also sets that of `field`.
    fn sets(&self, open: Field, field: Field) -> bool {
        match (open, field) {
            (Field::Backgrounds, Field::Background(id))
            | (Field::Foregrounds, Field::Foreground(id)) => self.place.selected.contains(&id),
            _ => open == field,
        }
    }

    fn colors(&self) -> impl Iterator<Item = (Field, Rgb)> {
        let components = self.deck.library.iter().flat_map(|component| {
            let (id, style) = (component.id, &component.style);
            let heat = style.heat.iter().enumerate();
            [
                (Field::Background(id), style.background),
                (Field::Foreground(id), style.foreground),
                (Field::OnBackground(id), style.on_background),
                (Field::OnForeground(id), style.on_foreground),
            ]
            .into_iter()
            .filter_map(|(field, color)| Some((field, color?)))
            .chain(heat.map(move |(index, heat)| (Field::Heat(id, index), heat.background)))
        });
        let accents = self.deck.profiles.iter().filter_map(|profile| {
            let accent = profile.theme.accent?;
            Some((Field::Accent(profile.id), accent))
        });
        components.chain(accents)
    }
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Component, Heat, Kind, Style, Theme};

    use super::super::Edit;
    use super::*;
    use crate::starter;

    const RED: Rgb = Rgb([200, 0, 0]);
    const GREEN: Rgb = Rgb([0, 200, 0]);
    const BLUE: Rgb = Rgb([0, 0, 200]);

    fn draft() -> Draft {
        Draft::new(starter::deck().unwrap()).unwrap()
    }

    fn paint(draft: &mut Draft, style: Style) -> Component {
        draft.edit(Edit::Create(Kind::Microphone, None)).unwrap();
        let made = draft.selected().unwrap().clone();
        let painted = Component { style, ..made };
        draft.edit(Edit::Change(painted.clone(), None)).unwrap();
        painted
    }

    fn on(background: Rgb) -> Style {
        Style {
            background: Some(background),
            ..Style::default()
        }
    }

    #[test]
    fn every_color_is_listed_once_and_the_most_used_first() {
        let mut draft = draft();
        assert_eq!(draft.used_colors(Field::Backgrounds), []);
        paint(&mut draft, on(RED));
        paint(&mut draft, on(BLUE));
        let warm = Style {
            foreground: Some(GREEN),
            heat: vec![Heat::new(80.0, BLUE)],
            ..Style::default()
        };
        paint(&mut draft, warm);
        let theme = Theme {
            accent: Some(BLUE),
            ..Theme::default()
        };
        draft.edit(Edit::SetTheme(theme, None)).unwrap();
        let other = Field::Accent(temoto_deck::ProfileId(9999));
        assert_eq!(draft.used_colors(other), [BLUE, RED, GREEN]);
    }

    #[test]
    fn what_is_being_set_is_left_out() {
        let mut draft = draft();
        let red = paint(&mut draft, on(RED)).id;
        let green = paint(&mut draft, on(GREEN)).id;
        assert_eq!(draft.used_colors(Field::Background(red)), [GREEN]);
        assert_eq!(draft.used_colors(Field::Foreground(red)), [RED, GREEN]);
        draft.select(Some(red));
        assert_eq!(draft.used_colors(Field::Backgrounds), [GREEN]);
        draft.select(Some(green));
        assert_eq!(draft.used_colors(Field::Backgrounds), [RED]);
        assert_eq!(draft.used_colors(Field::Foregrounds), [RED, GREEN]);
    }

    #[test]
    fn there_are_never_more_than_two_rows() {
        let mut draft = draft();
        for shade in 0..40 {
            paint(&mut draft, on(Rgb([shade, 0, 0])));
        }
        assert_eq!(draft.used_colors(Field::Backgrounds).len(), MOST);
    }
}
