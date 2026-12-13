use xpui::prelude::*;
use xpui::{Canvas, Description, Pen, ProgressView, Rect, Size, Theme, ThemeMetric};
use xpui_dessen::library;

/// A book's cover: its picture once fetched, else a closed book, drawn. As
/// wide as two bars and as tall as three, so it follows the screen's type
/// size; the board draws a picture inside, keeping its shape, and centred.
pub struct Cover<'picture> {
    /// Where the picture is on the card. The board reads it from there each
    /// time the cover is drawn, so its pixels are never in the app's heap.
    /// A picture the board cannot read draws the closed book in its place;
    /// one that is not a JPEG or a PNG never gets here (`net::cover`).
    pub picture: Option<&'picture [u8]>,
    /// While the picture is coming, a ring over the placeholder.
    pub coming: bool,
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
        let (picture, coming) = (self.picture, self.coming);
        let label = if picture.is_some() {
            "Cover picture"
        } else {
            "Cover"
        };
        Canvas::new(move |pen: &Pen, bounds: Rect| {
            let drawn = picture.is_some_and(|path| library::draw_image(pen, path, bounds));
            if !drawn {
                book(pen, bounds, coming);
            }
        })
        .frame(NATURAL.width(size.width).height(size.height))
        .overlay(coming.then(ProgressView::new))
        .describe(Description::new("image", label))
    }
}

/// An outlined book with a solid spine and a grey label on its front: a
/// tenth of the way down while the picture is `coming`, so the ring centred
/// over it stands clear of the label, else a fifth.
fn book(pen: &Pen, bounds: Rect, coming: bool) {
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
        bounds.y() + bounds.height() / if coming { 10 } else { 5 },
        front * 2 / 3,
        bounds.height() / 5,
    );
    pen.fill(label, Shape::Rect, Ink::Grey);
    pen.stroke(label, Shape::Rect, 1, Ink::Black);
}
