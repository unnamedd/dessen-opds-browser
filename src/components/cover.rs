use xpui::prelude::*;
use xpui::{Canvas, Pen, Rect, Report, Theme, ThemeMetric};

/// A book's cover until covers can be shown: a closed book, drawn. As wide
/// as two bars and as tall as three, so it follows the screen's type size.
pub struct Cover;

impl View for Cover {
    type Message = crate::screens::Msg;

    fn body(self) -> impl Element<crate::screens::Msg> {
        let bar = Theme::metric(ThemeMetric::HeaderHeight);
        Canvas::new(book)
            .frame(2 * bar, 3 * bar)
            .report(Report::new("image", "Cover"))
    }
}

/// An outlined book with a solid spine and a grey label on its front.
fn book(pen: &Pen, bounds: Rect) {
    let spine = bounds.width() / 6;
    pen.stroke(bounds, Shape::Rect, 2, Ink::Black);
    pen.fill(
        Rect::new(bounds.x(), bounds.y(), spine, bounds.height()),
        Shape::Rect,
        Ink::Black,
    );
    let front = bounds.width() - spine;
    let label = Rect::new(
        bounds.x() + spine + front / 6,
        bounds.y() + bounds.height() / 5,
        front * 2 / 3,
        bounds.height() / 5,
    );
    pen.fill(label, Shape::Rect, Ink::Grey);
    pen.stroke(label, Shape::Rect, 1, Ink::Black);
}
