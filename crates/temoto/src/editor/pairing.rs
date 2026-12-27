//! The QR code a phone scans to pair.

use iced::widget::canvas::{self, Frame, Geometry};
use iced::widget::{canvas as canvas_widget, container};
use iced::{Color, Element, Point, Rectangle, Renderer, Size, Theme, mouse};
use qrcode::QrCode;
use temoto_ui::radius;

use super::style;

/// Scanners need this much light around a code, in modules.
const QUIET: usize = 4;

/// Dark modules on a light ground, whatever the theme: not every scanner reads inverted codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    is_dark: Vec<bool>,
    width: usize,
}

impl Code {
    pub fn new(content: &str) -> Option<Self> {
        let code = QrCode::new(content)
            .inspect_err(|error| tracing::warn!(%error, "no QR code"))
            .ok()?;
        Some(Self {
            width: code.width(),
            is_dark: code
                .to_colors()
                .into_iter()
                .map(|color| color == qrcode::Color::Dark)
                .collect(),
        })
    }

    pub fn show<'a, Message: 'a>(&self, side: f32) -> Element<'a, Message> {
        container(canvas_widget(self.clone()).width(side).height(side))
            .style(style::boxed(Color::WHITE, Color::TRANSPARENT, radius::CARD))
            .into()
    }

    /// Where the dark modules of every row start, and how many there are in a row.
    fn runs(&self) -> impl Iterator<Item = (usize, usize, usize)> {
        let rows = self.is_dark.chunks(self.width).enumerate();
        rows.flat_map(|(row, modules)| {
            let mut runs: Vec<(usize, usize, usize)> = Vec::new();
            for (column, _) in modules.iter().enumerate().filter(|(_, dark)| **dark) {
                match runs.last_mut() {
                    Some((_, start, length)) if *start + *length == column => *length += 1,
                    _ => runs.push((row, column, 1)),
                }
            }
            runs
        })
    }
}

impl<Message> canvas::Program<Message> for Code {
    type State = ();

    #[expect(clippy::cast_precision_loss, reason = "a code has few modules")]
    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let module = bounds.width / (self.width + 2 * QUIET) as f32;
        let mut frame = Frame::new(renderer, bounds.size());
        for (row, start, length) in self.runs() {
            let corner = Point::new(
                (start + QUIET) as f32 * module,
                (row + QUIET) as f32 * module,
            );
            // A little overlap leaves no light lines between rows.
            let size = Size::new(length as f32 * module, module + 0.3);
            frame.fill_rectangle(corner, size, Color::BLACK);
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_cover_exactly_the_dark_modules() {
        let code = Code::new("temoto:1?x=y").unwrap();
        let dark = code.is_dark.iter().filter(|dark| **dark).count();
        assert_eq!(
            code.runs().map(|(_, _, length)| length).sum::<usize>(),
            dark
        );
        assert_eq!(code.runs().next(), Some((0, 0, 7)), "the finder pattern");
        assert!(Code::new(&"x".repeat(5000)).is_none());
    }
}
