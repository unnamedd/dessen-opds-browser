//! What feeds and publications share: link objects and their relations,
//! language maps, and names given as a string, an object or an array.

use alloc::string::String;

use crate::json::{Key, Kind, Reader, Short, Source};

/// Relations, as bits: a link can have several (`rel` may be an array).
pub mod relation {
    pub const SELF: u16 = 1;
    pub const NEXT: u16 = 1 << 1;
    pub const PREVIOUS: u16 = 1 << 2;
    pub const FIRST: u16 = 1 << 3;
    pub const LAST: u16 = 1 << 4;
    pub const SEARCH: u16 = 1 << 5;
    pub const OPEN_ACCESS: u16 = 1 << 6;
    pub const ACQUISITION: u16 = 1 << 7;
    pub const BORROW: u16 = 1 << 8;
    pub const SUBSCRIBE: u16 = 1 << 9;
    pub const BUY: u16 = 1 << 10;
    pub const SAMPLE: u16 = 1 << 11;
    /// Every relation that acquires the publication (a sample does not).
    pub const ACQUIRING: u16 = OPEN_ACCESS | ACQUISITION | BORROW | SUBSCRIBE | BUY;
    /// What can be fetched without signing in or paying.
    pub const FREE: u16 = OPEN_ACCESS | ACQUISITION;

    /// Relation names and their bits: OPDS 2.0's, then the short names
    /// and OPDS 1 aliases the firmware's `opdsAcquisitionRank` reads.
    const NAMES: &[(&[u8], u16)] = &[
        (b"self", SELF),
        (b"next", NEXT),
        (b"previous", PREVIOUS),
        (b"prev", PREVIOUS),
        (b"first", FIRST),
        (b"last", LAST),
        (b"search", SEARCH),
        (b"open-access", OPEN_ACCESS),
        (b"download", OPEN_ACCESS),
        (b"acquisition", ACQUISITION),
        (b"borrow", BORROW),
        (b"subscribe", SUBSCRIBE),
        (b"buy", BUY),
        (b"sample", SAMPLE),
        (b"preview", SAMPLE),
    ];
    /// The acquisition relations OPDS writes as URIs.
    const URI: &[u8] = b"http://opds-spec.org/acquisition";

    /// The bit of one relation name; 0 for any other.
    pub fn of(name: &[u8]) -> u16 {
        let (short, acquiring) = match name.strip_prefix(URI) {
            Some(b"") => return ACQUISITION,
            Some(rest) => match rest.strip_prefix(b"/") {
                Some(rest) => (rest, true),
                None => return 0,
            },
            None => (name, false),
        };
        let bit = NAMES
            .iter()
            .find(|(known, _)| *known == short)
            .map_or(0, |&(_, bit)| bit);
        if acquiring {
            bit & (ACQUIRING | SAMPLE)
        } else {
            bit
        }
    }
}

/// What the reader can do with a publication's acquisition links, from
/// least to most (a publication offers the most of its links).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Access {
    /// No acquisition link (or only a sample).
    #[default]
    None,
    /// Only what this app does not do: buy, borrow, subscribe, a protected
    /// (LCP) or indirect acquisition, or a format the reader cannot open.
    NotHere,
    /// A free EPUB the reader can download here.
    Download,
}

/// The longest href kept (a longer link is dropped). The firmware takes
/// URLs of up to 1024 bytes; 512 halves what a page can hold in links.
pub const HREF_MAX: usize = 512;
/// The longest media type compared (an LCP license's is 45 bytes).
pub type MediaType = Short<48>;

/// Whether `media_type` (parameters ignored) is an EPUB.
pub fn is_epub(media_type: &[u8]) -> bool {
    let name = media_type.split(|&byte| byte == b';').next().unwrap_or(&[]);
    name.trim_ascii()
        .eq_ignore_ascii_case(b"application/epub+zip")
}

/// One link object, as much of it as the caller asked for.
#[derive(Default)]
pub struct Link {
    pub relations: u16,
    pub media_type: MediaType,
    /// Empty when not asked for or longer than [`HREF_MAX`].
    pub href: String,
    /// Only when asked for (a navigation link's label).
    pub title: String,
    pub templated: bool,
    /// `properties.indirectAcquisition`: the href is a document that leads
    /// to the publication, not the publication.
    pub indirect: bool,
    /// The declared size of an image; 0 when not given.
    pub width: u32,
    pub height: u32,
    /// `properties.price`: the value as written, a space, the currency.
    pub price: String,
}

impl Link {
    /// What this link offers, if it acquires the publication.
    pub fn access(&self) -> Access {
        if self.relations & relation::ACQUIRING == 0 {
            Access::None
        } else if self.relations & relation::FREE != 0
            && is_epub(self.media_type.head())
            && !self.indirect
        {
            Access::Download
        } else {
            Access::NotHere
        }
    }
}

/// What to keep of a link besides its relations and type.
#[derive(Clone, Copy)]
pub struct Wanted {
    pub href: bool,
    pub title: usize,
    pub details: bool,
}

/// Reads one link object into `link`, emptied first: one `Link` serves a
/// whole list, its strings allocated once.
pub fn read_link<S: Source>(reader: &mut Reader<S>, link: &mut Link, wanted: Wanted, locale: &str) {
    link.relations = 0;
    link.media_type.clear();
    link.href.clear();
    link.title.clear();
    link.templated = false;
    link.indirect = false;
    link.width = 0;
    link.height = 0;
    link.price.clear();
    if !reader.object() {
        return;
    }
    let mut key = Key::new();
    let mut name = MediaType::new();
    while reader.next_key(&mut key) {
        match key.find(&LINK) {
            Some(0) => {
                let array = reader.kind() == Kind::Array;
                if array {
                    reader.array();
                }
                while !array || reader.next_item() {
                    reader.short(&mut name);
                    link.relations |= relation::of(name.bytes());
                    if !array {
                        break;
                    }
                }
            }
            Some(1) => {
                reader.short(&mut link.media_type);
            }
            Some(2) if wanted.href => {
                if !reader.text(&mut link.href, HREF_MAX) {
                    link.href.clear();
                }
            }
            Some(3) if wanted.title > 0 => {
                localized(reader, &mut link.title, wanted.title, locale);
            }
            Some(4) => link.templated = reader.boolean() == Some(true),
            Some(5) if wanted.details => link.height = reader.integer().unwrap_or(0),
            Some(6) if wanted.details => link.width = reader.integer().unwrap_or(0),
            Some(7) => properties(reader, link, wanted.details),
            _ => reader.skip(),
        }
    }
}

/// The link members read, by name (and those of its properties, and a
/// contributor's).
const LINK: [&str; 13] = [
    "rel",
    "type",
    "href",
    "title",
    "templated",
    "height",
    "width",
    "properties",
    "indirectAcquisition",
    "price",
    "value",
    "currency",
    "name",
];
const INDIRECT: usize = 8;
const PRICE: usize = 9;
const VALUE: usize = 10;
const CURRENCY: usize = 11;
const NAME: usize = 12;

fn properties<S: Source>(reader: &mut Reader<S>, link: &mut Link, details: bool) {
    if !reader.object() {
        return;
    }
    let mut key = Key::new();
    while reader.next_key(&mut key) {
        let found = key.find(&LINK);
        if found == Some(INDIRECT) {
            link.indirect = reader.kind() == Kind::Array || reader.kind() == Kind::Object;
            reader.skip();
        } else if found == Some(PRICE)
            && details
            && reader.kind() == Kind::Object
            && reader.object()
        {
            let mut currency = String::new();
            let mut value = String::new();
            while reader.next_key(&mut key) {
                match key.find(&LINK) {
                    Some(VALUE) => {
                        reader.text(&mut value, 16);
                    }
                    Some(CURRENCY) => {
                        reader.text(&mut currency, 8);
                    }
                    _ => reader.skip(),
                }
            }
            link.price = value;
            if !currency.is_empty() {
                link.price.push(' ');
                link.price.push_str(&currency);
            }
        } else {
            reader.skip();
        }
    }
}

/// Appends a string, or the best translation of a language map
/// (`{"en": "...", "fr": "..."}`): the one for `locale` (`"en"` matches
/// `"en"` and `"en-GB"`, not `"eng"`), else the first. At most `max`
/// bytes; whether the text chosen was read whole (false when cut, or when
/// there was none).
pub fn localized<S: Source>(
    reader: &mut Reader<S>,
    out: &mut String,
    max: usize,
    locale: &str,
) -> bool {
    if reader.kind() != Kind::Object {
        return reader.text(out, max);
    }
    reader.object();
    let start = out.len();
    let mut found = false;
    let mut whole = false;
    let mut matched = false;
    let mut key = Key::new();
    while reader.next_key(&mut key) {
        let language = key.bytes();
        let wanted = !locale.is_empty()
            && language.len() >= locale.len()
            && language[..locale.len()].eq_ignore_ascii_case(locale.as_bytes())
            && matches!(language.get(locale.len()), None | Some(b'-' | b'_'));
        if !found || (wanted && !matched) {
            out.truncate(start);
            whole = reader.text(out, max);
            found = whole || out.len() > start;
            matched = wanted;
        } else {
            reader.skip();
        }
    }
    whole
}

/// Calls `each` with every name of a value that is a string, an object
/// with a `name` (a language map or a string), or an array of either: how
/// contributors, subjects and collections are given.
pub fn names<S: Source>(
    reader: &mut Reader<S>,
    locale: &str,
    max: usize,
    each: &mut dyn FnMut(&str),
) {
    let array = reader.kind() == Kind::Array;
    if array {
        reader.array();
    }
    let mut name = String::new();
    while !array || reader.next_item() {
        name.clear();
        if reader.kind() == Kind::Object && reader.object() {
            let mut key = Key::new();
            while reader.next_key(&mut key) {
                if key.find(&LINK) == Some(NAME) {
                    localized(reader, &mut name, max, locale);
                } else {
                    reader.skip();
                }
            }
        } else if reader.kind() == Kind::String {
            reader.text(&mut name, max);
        } else {
            reader.skip();
        }
        let trimmed = name.trim_ascii();
        if !trimmed.is_empty() {
            each(trimmed);
        }
        if !array {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_translation(json: &str, locale: &str) -> String {
        let mut window = [0; 5];
        let mut reader = Reader::new(json.as_bytes(), &mut window);
        let mut out = String::from("> ");
        localized(&mut reader, &mut out, 64, locale);
        assert!(!reader.failed());
        out
    }

    #[test]
    fn language_maps() {
        let map = r#"{"en": "Title", "fr": "Titre", "pt-BR": "Título"}"#;
        assert_eq!(first_translation(map, ""), "> Title");
        assert_eq!(first_translation(map, "fr"), "> Titre");
        assert_eq!(first_translation(map, "pt"), "> T\u{ed}tulo");
        assert_eq!(first_translation(map, "de"), "> Title");
        assert_eq!(first_translation(r#""Plain""#, "fr"), "> Plain");
        assert_eq!(first_translation(r#"{"en": 5, "fr": "Cinq"}"#, ""), "> 5");
        assert_eq!(
            first_translation(r#"{"en": null, "fr": "Cinq"}"#, ""),
            "> Cinq"
        );
    }

    #[test]
    fn relation_names() {
        assert_eq!(relation::of(b"open-access"), relation::OPEN_ACCESS);
        assert_eq!(relation::of(b"http://opds-spec.org/acquisition/self"), 0);
        assert_eq!(relation::of(b"http://opds-spec.org/acquisitions"), 0);
        assert_eq!(
            relation::of(b"http://opds-spec.org/acquisition/open-access"),
            relation::OPEN_ACCESS
        );
        assert_eq!(
            relation::of(b"http://opds-spec.org/acquisition"),
            relation::ACQUISITION
        );
        assert_eq!(
            relation::of(b"http://opds-spec.org/acquisition/sample"),
            relation::SAMPLE
        );
        assert_eq!(relation::of(b"http://opds-spec.org/acquisition/other"), 0);
        assert_eq!(relation::of(b"prev"), relation::PREVIOUS);
        assert_eq!(relation::of(b"alternate"), 0);
    }

    #[test]
    fn link_access() {
        let read = |json: &str| {
            let mut window = [0; 7];
            let mut reader = Reader::new(json.as_bytes(), &mut window);
            let mut link = Link::default();
            let wanted = Wanted {
                href: true,
                title: 0,
                details: true,
            };
            read_link(&mut reader, &mut link, wanted, "");
            assert!(!reader.failed());
            link
        };
        let epub = r#""type": "application/epub+zip", "href": "b.epub""#;
        let open = read(&alloc::format!(
            r#"{{"rel": "http://opds-spec.org/acquisition/open-access", {epub}}}"#
        ));
        assert_eq!(open.access(), Access::Download);
        assert_eq!(open.href, "b.epub");
        let generic = read(&alloc::format!(
            r#"{{"rel": "http://opds-spec.org/acquisition", {epub}}}"#
        ));
        assert_eq!(generic.access(), Access::Download);
        let buy = read(&alloc::format!(
            r#"{{"rel": "http://opds-spec.org/acquisition/buy", {epub}, "properties": {{"price": {{"value": 2.99, "currency": "EUR"}}}}}}"#
        ));
        assert_eq!(buy.access(), Access::NotHere);
        assert_eq!(buy.price, "2.99 EUR");
        let sample = read(&alloc::format!(
            r#"{{"rel": ["http://opds-spec.org/acquisition/sample", "preview"], {epub}}}"#
        ));
        assert_eq!(sample.access(), Access::None);
        let indirect = read(
            r#"{"rel": "acquisition", "type": "application/vnd.readium.lcp.license.v1.0+json", "href": "l",
                "properties": {"indirectAcquisition": [{"type": "application/epub+zip"}]}}"#,
        );
        assert!(indirect.indirect);
        assert_eq!(indirect.access(), Access::NotHere);
        let pdf = read(r#"{"rel": "open-access", "type": "application/pdf", "href": "b.pdf"}"#);
        assert_eq!(
            pdf.access(),
            Access::NotHere,
            "the reader cannot open a PDF"
        );
        let image = read(r#"{"href": "c.jpg", "type": "image/jpeg", "height": 110, "width": 146}"#);
        assert_eq!(image.access(), Access::None);
        assert_eq!((image.width, image.height), (146, 110));
        assert!(is_epub(b"application/epub+zip; charset=utf-8"));
    }

    #[test]
    fn names_in_every_shape() {
        let collect = |json: &str| {
            let mut window = [0; 3];
            let mut reader = Reader::new(json.as_bytes(), &mut window);
            let mut all = alloc::vec::Vec::new();
            names(&mut reader, "", 64, &mut |name| {
                all.push(String::from(name));
            });
            assert!(!reader.failed());
            all
        };
        assert_eq!(collect(r#""Jules Verne""#), ["Jules Verne"]);
        assert_eq!(
            collect(r#"["Jules Verne", "Second Author"]"#),
            ["Jules Verne", "Second Author"]
        );
        assert_eq!(
            collect(
                r#"{"name": "Jules Verne", "sortAs": "Verne, Jules", "links": [{"href": "x"}]}"#
            ),
            ["Jules Verne"]
        );
        assert_eq!(
            collect(r#"[{"name": "A"}, {"name": {"en": "B"}}, 7, " ", null]"#),
            ["A", "B"]
        );
        assert_eq!(collect("null"), alloc::vec::Vec::<String>::new());
    }
}
