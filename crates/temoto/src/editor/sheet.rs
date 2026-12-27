//! Puts elements at given places, in one layer. Only for looking at: they get no events.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{mouse, renderer};
use iced::{Element, Length, Rectangle, Renderer, Size, Theme};

pub struct Sheet<'a, Message> {
    places: Vec<Rectangle>,
    children: Vec<Element<'a, Message>>,
}

pub fn sheet<'a, Message: 'a>(
    parts: impl IntoIterator<Item = (Rectangle, Element<'a, Message>)>,
) -> Element<'a, Message> {
    let (places, children) = parts.into_iter().unzip();
    Element::new(Sheet { places, children })
}

impl<Message> Widget<Message, Theme, Renderer> for Sheet<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let children = self
            .children
            .iter_mut()
            .zip(&self.places)
            .zip(&mut tree.children);
        let nodes = children.map(|((child, place), tree)| {
            let limits = layout::Limits::new(Size::ZERO, place.size());
            child
                .as_widget_mut()
                .layout(tree, renderer, &limits)
                .move_to(place.position())
        });
        layout::Node::with_children(limits.max(), nodes.collect())
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for ((child, tree), layout) in self
            .children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
        {
            // Text that is too long ends at the edge of its own part.
            if let Some(visible) = layout.bounds().intersection(viewport) {
                child.as_widget().draw(
                    tree,
                    renderer,
                    theme,
                    style,
                    layout,
                    mouse::Cursor::Unavailable,
                    &visible,
                );
            }
        }
    }
}
