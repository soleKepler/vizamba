//! Right-to-left languages (Arabic) mirror the whole window: what is at the left in
//! English is at the right, columns, rows, the title bar's buttons and all. Instead of building
//! every row twice, the finished layout is flipped about its vertical axis: every box keeps its
//! size and moves to the opposite side of its parent. What is drawn inside a box (text, covers,
//! the progress line, the visualizer) is not flipped, so it still reads and runs the usual way.
//! A text in a box wider than itself is placed inside that box when it is drawn, which the flip
//! cannot reach: so every text of the program is made by [`text`], whose words are a box of
//! their own that is flipped like any other.

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::advanced::text::{Alignment, Paragraph as _};
use iced::{Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Size, Vector};

/// iced's own `text` module with [`Words`] as its `Text`, so that importing `mirror::text` gives the function and the module,
/// as iced's does.
pub mod text {
    pub use super::Words as Text;
    pub use iced::widget::text::*;
}

/// A text, to be used for every text instead of iced's. It is iced's, which starts at the reading side of its box in a
/// mirrored window; in every other language it looks the same as iced's.
pub fn text<'a>(content: impl text::IntoFragment<'a>) -> Words<'a> {
    let content = content.into_fragment();
    Words { right_to_left: has_right_to_left(&content), mirrored: crate::i18n::is_rtl(), side: Alignment::Default, text: Some(iced::widget::text(content)) }
}

/// The same for a text field: iced's module under its own name, and a field whose text starts at the reading side.
pub mod text_input {
    pub use iced::widget::text_input::*;
}

pub fn text_input<'a, Message: Clone>(placeholder: &str, value: &str) -> text_input::TextInput<'a, Message> {
    let field = iced::widget::text_input(placeholder, value);
    if crate::i18n::is_rtl() { field.align_x(iced::alignment::Horizontal::Right) } else { field }
}

/// The side to give iced's `rich_text` (a line of lyrics being sung), which places a single line from right to left wrongly
/// when it is given one: then none, because its box is as wide as its words and is placed by what holds it.
pub fn rich_side(content: &str, side: iced::alignment::Horizontal, one_line: bool) -> Alignment {
    if has_right_to_left(content) && (one_line || side == iced::alignment::Horizontal::Left) { Alignment::Default } else { side.into() }
}

/// Does it hold letters of a script written from right to left (Hebrew, Arabic and their neighbours)?
fn has_right_to_left(content: &str) -> bool {
    content.chars().any(|c| matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFE}'))
}

type Inner<'a> = iced::widget::Text<'a, iced::Theme, iced::Renderer>;
type Lines = iced::advanced::widget::text::State<<iced::Renderer as iced::advanced::text::Renderer>::Paragraph>;

/// How often a text is laid again to make its lines fit ([`Words`]).
const WRAP_TRIES: usize = 12;
/// How much narrower each time, as a share of the box.
const WRAP_STEP: f32 = 0.05;

/// See [`text()`].
pub struct Words<'a> {
    /// Always there; taken out for the moment its alignment is changed.
    text: Option<Inner<'a>>,
    right_to_left: bool,
    mirrored: bool,
    /// Where the words stand in a box wider than they are, as it is in English (a mirrored window flips it).
    side: Alignment,
}

impl<'a> Words<'a> {
    fn with(mut self, change: impl FnOnce(Inner<'a>) -> Inner<'a>) -> Self {
        self.text = self.text.take().map(change);
        self
    }

    pub fn size(self, size: impl Into<Pixels>) -> Self {
        self.with(|t| t.size(size))
    }

    pub fn font(self, font: impl Into<Font>) -> Self {
        self.with(|t| t.font(font))
    }

    pub fn color(self, colour: impl Into<Color>) -> Self {
        self.with(|t| t.color(colour))
    }

    pub fn width(self, width: impl Into<Length>) -> Self {
        self.with(|t| t.width(width))
    }

    pub fn height(self, height: impl Into<Length>) -> Self {
        self.with(|t| t.height(height))
    }

    pub fn line_height(self, height: impl Into<text::LineHeight>) -> Self {
        self.with(|t| t.line_height(height))
    }

    pub fn wrapping(self, wrapping: text::Wrapping) -> Self {
        self.with(|t| t.wrapping(wrapping))
    }

    pub fn shaping(self, shaping: text::Shaping) -> Self {
        self.with(|t| t.shaping(shaping))
    }

    pub fn align_x(mut self, side: impl Into<Alignment>) -> Self {
        // (Left is where a text starts anyway, and lines from right to left keep their own side of the words' box.)
        self.side = match side.into() {
            Alignment::Left => Alignment::Default,
            side => side,
        };
        self
    }

    pub fn align_y(self, side: impl Into<iced::alignment::Vertical>) -> Self {
        self.with(|t| t.align_y(side))
    }

    fn inner(&self) -> &dyn Widget<(), iced::Theme, iced::Renderer> {
        self.text.as_ref().expect("a text is only taken out while it is changed")
    }

    /// iced's own layout, with its lines on this side of the words' box.
    fn lay(&mut self, side: Alignment, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.text = self.text.take().map(|t| t.align_x(side));
        let inner: &mut dyn Widget<(), iced::Theme, iced::Renderer> = self.text.as_mut().expect("it was just put back");
        inner.layout(tree, renderer, limits)
    }
}

impl<'a, Message: 'a> From<Words<'a>> for Element<'a, Message> {
    fn from(words: Words<'a>) -> Self {
        Element::new(words)
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Words<'_> {
    fn tag(&self) -> tree::Tag {
        self.inner().tag()
    }

    fn state(&self) -> tree::State {
        self.inner().state()
    }

    fn size(&self) -> Size<Length> {
        self.inner().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let placed = self.right_to_left && self.side != Alignment::Default;
        let mut node = if placed {
            // iced draws a single line from right to left out of its place when it is given a side: the side is only for
            // more than one line, and the words' box is placed below.
            let node = self.lay(Alignment::Default, tree, renderer, limits);
            let lines = tree.state.downcast_ref::<Lines>().raw();
            if lines.min_height() < 1.5 * lines.line_height().to_absolute(lines.size()).0 { node } else { self.lay(self.side, tree, renderer, limits) }
        } else {
            self.lay(self.side, tree, renderer, limits)
        };
        if self.mirrored || placed {
            let room = node.size().width;
            let too_wide = |tree: &Tree| tree.state.downcast_ref::<Lines>().min_width() - room;
            if self.right_to_left && too_wide(tree) > 0.5 && tree.state.downcast_ref::<Lines>().raw().wrapping() != text::Wrapping::None {
                // The library wraps a line that mixes the two directions too late: it is laid narrower until it fits. (A word
                // wider than the box never does, and stays as it was.)
                let side = if placed { self.side } else { Alignment::Default };
                for step in 1..=WRAP_TRIES {
                    let narrower = room * (1.0 - step as f32 * WRAP_STEP);
                    let (least, most) = (limits.min(), limits.max());
                    let again = self.lay(side, tree, renderer, &layout::Limits::new(Size::new(least.width.min(narrower), least.height), Size::new(narrower, most.height)));
                    if too_wide(tree) <= 0.5 {
                        node = layout::Node::new(Size::new(room, again.size().height));
                        break;
                    }
                }
                if too_wide(tree) > 0.5 {
                    node = self.lay(side, tree, renderer, limits);
                }
            }
            let (size, lines) = (node.size(), tree.state.downcast_ref::<Lines>());
            // What does not fit runs out at the end of the words: at the left for right-to-left ones.
            let width = if self.right_to_left { lines.min_width() } else { lines.min_width().min(size.width) };
            let share = match self.side {
                Alignment::Center => 0.5,
                Alignment::Right => 1.0,
                _ => 0.0,
            };
            let words = layout::Node::new(Size::new(width, size.height)).move_to(Point::new((size.width - width) * share, 0.0));
            node = layout::Node::with_children(size, vec![words]);
        }
        node
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        let inner: &mut dyn Widget<(), iced::Theme, iced::Renderer> = self.text.as_mut().expect("a text is only taken out while it is changed");
        inner.operate(tree, layout, renderer, operation);
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, theme: &iced::Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.inner().draw(tree, renderer, theme, style, layout.children().next().unwrap_or(layout), cursor, viewport);
    }
}

pub struct Mirror<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
}

/// `content`, flipped when the language is written from right to left; as it is otherwise.
pub fn mirrored<'a, Message: 'a, Theme: 'a, Renderer: iced::advanced::Renderer + 'a>(content: Element<'a, Message, Theme, Renderer>) -> Element<'a, Message, Theme, Renderer> {
    if crate::i18n::is_rtl() { Element::new(Mirror { content }) } else { content }
}

/// `content` back in its own order inside a mirrored window (it is flipped once more): the
/// playback buttons and the progress line read the same way in every language.
pub fn unmirrored<'a, Message: 'a, Theme: 'a, Renderer: iced::advanced::Renderer + 'a>(content: Element<'a, Message, Theme, Renderer>) -> Element<'a, Message, Theme, Renderer> {
    mirrored(content)
}

/// The node with every box moved to the opposite side of its parent (all the way down).
fn flipped(node: &layout::Node) -> layout::Node {
    let size = node.size();
    let children = node
        .children()
        .iter()
        .map(|child| {
            let b = child.bounds();
            flipped(child).move_to(Point::new(size.width - b.x - b.width, b.y))
        })
        .collect();
    layout::Node::with_children(size, children)
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Mirror<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let child = self.content.as_widget_mut().layout(tree, renderer, limits);
        layout::Node::with_children(child.size(), vec![flipped(&child)])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().operate(tree, child, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().update(tree, event, child, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        match layout.children().next() {
            Some(child) => self.content.as_widget().mouse_interaction(tree, child, cursor, viewport, renderer),
            None => mouse::Interaction::None,
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget().draw(tree, renderer, theme, style, child, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(tree, child, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a text's words stand (from, to) in a box 300 wide, as they are seen.
    fn seen(renderer: &iced::Renderer, words: Words<'static>) -> (f32, f32) {
        let mirrored = words.mirrored;
        let mut element: Element<'static, ()> = words.width(Length::Fill).into();
        let mut tree = Tree::new(&element);
        let node = element.as_widget_mut().layout(&mut tree, renderer, &layout::Limits::new(Size::ZERO, Size::new(300.0, 100.0)));
        assert_eq!(node.size().width, 300.0);
        let node = if mirrored { flipped(&node) } else { node };
        // Without a box of their own the words are drawn from the left.
        node.children().first().map_or((0.0, 0.0), |words| (words.bounds().x, words.bounds().x + words.bounds().width))
    }

    #[test]
    fn a_text_in_a_wider_box_starts_at_the_reading_side() {
        use iced::advanced::renderer::Headless;
        use iced::alignment::Horizontal;
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let renderer = runtime.block_on(<iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(14.0), Some("tiny-skia"))).unwrap();
        let words = |content: &'static str, mirrored: bool| Words { mirrored, ..text(content) };
        for content in ["Next song", "\u{0627}\u{0644}\u{0623}\u{063A}\u{0627}\u{0646}\u{064A}"] {
            // An English window is as it was; in a mirrored one the words end at the box's right edge.
            assert_eq!(seen(&renderer, words(content, false)), (0.0, 0.0));
            let (from, to) = seen(&renderer, words(content, true));
            assert!(from > 100.0 && (to - 300.0).abs() < 0.01, "{content}: {from} to {to}");
            // What ends a row in English (a number) is at the other side, and what is centred stays centred.
            assert!(seen(&renderer, words(content, true).align_x(Horizontal::Right)).0.abs() < 0.01);
            let (from, to) = seen(&renderer, words(content, true).align_x(Horizontal::Center));
            assert!(from > 50.0 && (from + to - 300.0).abs() < 0.01, "{content}: {from} to {to}");
        }
        assert_eq!(rich_side("Next song", Horizontal::Center, true), Alignment::Center);
        assert_eq!(rich_side("\u{0627}\u{0644}", Horizontal::Center, true), Alignment::Default);
        assert_eq!(rich_side("\u{0627}\u{0644}", Horizontal::Center, false), Alignment::Center);
    }

    /// The text library wraps a line that mixes the two directions too late.
    #[test]
    fn mixed_lines_stay_inside_their_box() {
        use iced::advanced::renderer::Headless;
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let renderer = runtime.block_on(<iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(14.0), Some("tiny-skia"))).unwrap();
        let mut seen = 0;
        for words in include_str!("i18n/ar.tsv").lines().filter_map(|line| line.split('\t').nth(1)).filter(|words| words.len() > 120) {
            for width in [300.0, 400.0, 520.0] {
                let mut element: Element<'static, ()> = Words { mirrored: true, ..text(words.to_string()) }.size(11).width(Length::Fill).into();
                let mut tree = Tree::new(&element);
                let node = element.as_widget_mut().layout(&mut tree, &renderer, &layout::Limits::new(Size::ZERO, Size::new(width, 500.0)));
                let lines = node.children()[0].bounds();
                assert_eq!(node.size().width, width);
                assert!(lines.width <= width + 0.5 && lines.x >= 0.0, "{words}: {} in {width}", lines.width);
                seen += 1;
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn a_flipped_layout_moves_every_box_to_the_other_side_of_its_parent() {
        let inner = layout::Node::new(Size::new(30.0, 10.0)).move_to(Point::new(10.0, 5.0));
        let outer = layout::Node::with_children(Size::new(100.0, 40.0), vec![inner, layout::Node::new(Size::new(20.0, 10.0)).move_to(Point::new(0.0, 20.0))]);
        let f = flipped(&outer);
        assert_eq!(f.size(), outer.size());
        assert_eq!(f.children()[0].bounds().x, 60.0); // 100 - 10 - 30
        assert_eq!(f.children()[0].bounds().y, 5.0);
        assert_eq!(f.children()[1].bounds().x, 80.0); // 100 - 0 - 20
    }
}
