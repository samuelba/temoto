//! A saturation and brightness square next to a hue strip.

use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Gradient, Path, Stroke};
use iced::widget::{canvas as canvas_widget, row};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse, window};

use crate::hsv::Hsv;
use crate::{Palette, space};

const HEIGHT: f32 = 130.0;
const STRIP_WIDTH: f32 = 18.0;
const RING_RADIUS: f32 = 6.0;
const HUE_STOPS: u8 = 7;

#[derive(Debug, Clone, Copy)]
enum Part {
    SaturationValue,
    Hue,
}

struct Plane<F> {
    part: Part,
    hsv: Hsv,
    border: Color,
    on_pick: F,
}

/// Tells the color under the pointer while the button is held.
pub fn color_picker<'a, Message: 'a>(
    hsv: Hsv,
    palette: Palette,
    on_pick: impl Fn(Hsv) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    let plane = |part| Plane {
        part,
        hsv,
        border: palette.border,
        on_pick: on_pick.clone(),
    };
    row![
        canvas_widget(plane(Part::SaturationValue))
            .width(Length::Fill)
            .height(HEIGHT),
        canvas_widget(plane(Part::Hue))
            .width(STRIP_WIDTH)
            .height(HEIGHT),
    ]
    .spacing(space::S)
    .into()
}

fn opaque([red, green, blue]: [u8; 3]) -> Color {
    Color::from_rgb8(red, green, blue)
}

fn pick(part: Part, hsv: Hsv, position: Point, size: Size) -> Hsv {
    let x = (position.x / size.width).clamp(0.0, 1.0);
    let y = (position.y / size.height).clamp(0.0, 1.0);
    match part {
        Part::SaturationValue => Hsv::new(hsv.h, x, 1.0 - y),
        Part::Hue => Hsv::new(y * 360.0, hsv.s, hsv.v),
    }
}

fn outline(frame: &mut Frame, path: &Path) {
    let shadow = Color::BLACK.scale_alpha(0.6);
    frame.stroke(path, Stroke::default().with_color(shadow).with_width(3.5));
    let white = Stroke::default().with_color(Color::WHITE).with_width(2.0);
    frame.stroke(path, white);
}

fn draw_saturation_value(hsv: Hsv, frame: &mut Frame, size: Size) {
    frame.fill_rectangle(Point::ORIGIN, size, opaque(hsv.pure_hue()));
    let whiten = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(size.width, 0.0))
        .add_stop(0.0, Color::WHITE)
        .add_stop(1.0, Color::WHITE.scale_alpha(0.0));
    frame.fill_rectangle(Point::ORIGIN, size, Gradient::Linear(whiten));
    let darken = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, size.height))
        .add_stop(0.0, Color::BLACK.scale_alpha(0.0))
        .add_stop(1.0, Color::BLACK);
    frame.fill_rectangle(Point::ORIGIN, size, Gradient::Linear(darken));
    let center = Point::new(hsv.s * size.width, (1.0 - hsv.v) * size.height);
    outline(frame, &Path::circle(center, RING_RADIUS));
}

fn draw_hue(hsv: Hsv, frame: &mut Frame, size: Size) {
    let start = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, size.height));
    let rainbow = (0..HUE_STOPS).fold(start, |gradient, stop| {
        let offset = f32::from(stop) / f32::from(HUE_STOPS - 1);
        gradient.add_stop(offset, opaque(Hsv::new(offset * 360.0, 1.0, 1.0).to_rgb()))
    });
    frame.fill_rectangle(Point::ORIGIN, size, Gradient::Linear(rainbow));
    let y = (hsv.h / 360.0 * size.height).clamp(2.0, size.height - 2.0);
    let marker = Path::rectangle(Point::new(1.0, y - 2.0), Size::new(size.width - 2.0, 4.0));
    outline(frame, &marker);
}

impl<Message, F: Fn(Hsv) -> Message> canvas::Program<Message> for Plane<F> {
    type State = bool;

    fn update(
        &self,
        is_held: &mut bool,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        // A scrollable shifts `cursor` by its offset, but not the positions inside events.
        let picked = || {
            let position = cursor.land().position_from(bounds.position())?;
            let hsv = pick(self.part, self.hsv, position, bounds.size());
            Some(Action::publish((self.on_pick)(hsv)).and_capture())
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) =>
            {
                *is_held = true;
                picked()
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if *is_held => picked(),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Window(window::Event::Unfocused)
                if *is_held =>
            {
                *is_held = false;
                Some(Action::capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _is_held: &bool,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let mut frame = Frame::new(renderer, size);
        match self.part {
            Part::SaturationValue => draw_saturation_value(self.hsv, &mut frame, size),
            Part::Hue => draw_hue(self.hsv, &mut frame, size),
        }
        frame.stroke(
            &Path::rectangle(Point::ORIGIN, size),
            Stroke::default().with_color(self.border),
        );
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        is_held: &bool,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if *is_held || cursor.is_over(bounds) {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Hsv = Hsv {
        h: 200.0,
        s: 0.5,
        v: 0.5,
    };

    #[test]
    fn the_square_picks_saturation_and_value_and_keeps_the_hue() {
        let size = Size::new(100.0, 100.0);
        let picked = |x, y| pick(Part::SaturationValue, START, Point::new(x, y), size);
        assert_eq!(picked(50.0, 25.0), Hsv::new(200.0, 0.5, 0.75));
        assert_eq!(picked(-20.0, 500.0), Hsv::new(200.0, 0.0, 0.0));
    }

    #[test]
    fn the_strip_picks_the_hue_and_keeps_the_rest() {
        let picked = pick(
            Part::Hue,
            START,
            Point::new(5.0, 50.0),
            Size::new(18.0, 100.0),
        );
        assert_eq!(picked, Hsv::new(180.0, 0.5, 0.5));
    }
}
