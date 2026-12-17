use xpui::prelude::*;
use xpui::{Canvas, Description, Pen, Rect, Size, Theme, ThemeMetric};
use xpui_dessen::library;

/// A book's cover: its picture once fetched, else a closed book, drawn. As
/// wide as two bars and as tall as three, so it follows the screen's type
/// size; the picture, converted as tall as the box, is centred in it.
pub struct Cover<'picture> {
    /// Where the picture is on the card, a 1-bit BMP (`net::fetch_cover`).
    /// The board reads it from there each time the cover is drawn, so its
    /// pixels are never in the app's heap. One the board cannot read
    /// draws the closed book in its place.
    pub picture: Option<&'picture [u8]>,
}

impl Cover<'_> {
    /// The box a cover fills.
    pub fn size() -> Size {
        let bar = Theme::metric(ThemeMetric::HeaderHeight);
        Size::new(2 * bar, 3 * bar)
    }
}

impl View<crate::screens::Msg> for Cover<'_> {
    fn body(self) -> impl View<crate::screens::Msg> {
        let size = Cover::size();
        let picture = self.picture;
        let label = if picture.is_some() {
            "Cover picture"
        } else {
            "Cover"
        };
        Canvas::new(move |pen: &Pen, bounds: Rect| {
            let drawn = picture.is_some_and(|path| library::draw_image(pen, path, bounds));
            if !drawn {
                book(pen, bounds);
            }
        })
        .frame(NATURAL.width(size.width).height(size.height))
        .describe(Description::new("image", label))
    }
}

/// An outlined book with a solid spine and a grey label on its front, a
/// fifth of the way down.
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
