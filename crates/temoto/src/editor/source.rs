//! Something that can be clicked, or dragged onto the page.

use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path};
use iced::widget::{canvas as canvas_widget, stack};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Theme, mouse, window};
use temoto_ui::radius;

/// A hand is not perfectly still while it clicks.
const CLICK_WITHIN: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Touch {
    Clicked,
    PickedUp(Point),
    Carried(Point),
    Dropped,
    Canceled,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Held {
    #[default]
    No,
    Pressed(Point),
    Dragged,
}

struct Source<F> {
    hover: Color,
    on_touch: F,
}

/// `content` with its touches told to `on_touch`; `hover` is laid over it under the pointer.
pub fn source<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    hover: Color,
    on_touch: impl Fn(Touch) -> Message + 'a,
) -> Element<'a, Message> {
    let touches = canvas_widget(Source { hover, on_touch })
        .width(Length::Fill)
        .height(Length::Fill);
    stack![content.into(), touches].into()
}

/// What an event means, and how the pointer holds the source afterwards.
fn follow(held: Held, event: &Event, is_over: bool) -> (Held, Option<Touch>) {
    match (held, event) {
        (Held::No, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) => {
            // The press itself tells no position; the first move after it does.
            let held = if is_over {
                Held::Pressed(Point::new(f32::NAN, f32::NAN))
            } else {
                Held::No
            };
            (held, None)
        }
        (Held::Pressed(start), Event::Mouse(mouse::Event::CursorMoved { position })) => {
            if start.x.is_nan() {
                (Held::Pressed(*position), None)
            } else if start.distance(*position) > CLICK_WITHIN {
                (Held::Dragged, Some(Touch::PickedUp(*position)))
            } else {
                (held, None)
            }
        }
        (Held::Dragged, Event::Mouse(mouse::Event::CursorMoved { position })) => {
            (held, Some(Touch::Carried(*position)))
        }
        (Held::Pressed(_), Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))) => {
            (Held::No, is_over.then_some(Touch::Clicked))
        }
        (Held::Dragged, Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))) => {
            (Held::No, Some(Touch::Dropped))
        }
        (Held::Dragged, Event::Window(window::Event::Unfocused)) => {
            (Held::No, Some(Touch::Canceled))
        }
        (Held::Pressed(_), Event::Window(window::Event::Unfocused)) => (Held::No, None),
        _ => (held, None),
    }
}

impl<Message, F: Fn(Touch) -> Message> canvas::Program<Message> for Source<F> {
    type State = Held;

    fn update(
        &self,
        held: &mut Held,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let (now, touch) = follow(*held, event, cursor.is_over(bounds));
        *held = now;
        touch.map(|touch| Action::publish((self.on_touch)(touch)))
    }

    fn draw(
        &self,
        held: &Held,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        if !cursor.is_over(bounds) && *held != Held::Dragged {
            return Vec::new();
        }
        let mut frame = Frame::new(renderer, bounds.size());
        let shape = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), radius::CONTROL.into());
        frame.fill(&shape, self.hover);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        held: &Held,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match held {
            Held::Dragged => mouse::Interaction::Grabbing,
            _ if cursor.is_over(bounds) => mouse::Interaction::Grab,
            _ => mouse::Interaction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: Event = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    const RELEASE: Event = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));

    fn to(x: f32) -> Event {
        Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(x, 0.0),
        })
    }

    fn touches(events: &[Event], is_over: bool) -> Vec<Touch> {
        let mut held = Held::No;
        let told = events.iter().filter_map(|event| {
            let (now, touch) = follow(held, event, is_over);
            held = now;
            touch
        });
        told.collect()
    }

    #[test]
    fn a_still_press_is_a_click_and_a_moving_one_a_drag() {
        assert_eq!(touches(&[PRESS, RELEASE], true), [Touch::Clicked]);
        assert_eq!(
            touches(&[PRESS, to(0.0), to(3.0), RELEASE], true),
            [Touch::Clicked]
        );
        assert_eq!(
            touches(&[PRESS, to(0.0), to(9.0), to(12.0), RELEASE], true),
            [
                Touch::PickedUp(Point::new(9.0, 0.0)),
                Touch::Carried(Point::new(12.0, 0.0)),
                Touch::Dropped
            ]
        );
        assert_eq!(touches(&[PRESS, to(9.0), RELEASE], false), []);
    }

    #[test]
    fn a_window_that_loses_the_pointer_ends_the_drag() {
        let gone = Event::Window(window::Event::Unfocused);
        let told = touches(&[PRESS, to(0.0), to(9.0), gone, to(20.0)], true);
        assert_eq!(told.last(), Some(&Touch::Canceled));
    }
}
