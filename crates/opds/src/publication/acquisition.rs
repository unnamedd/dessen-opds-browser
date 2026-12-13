//! A publication's acquisition links: how each one acquires it, the one
//! the reader acts on, its sample, and what the link's properties say of
//! it (a price, the copies and holds of a loan).

use alloc::string::String;

use super::{ACQUISITIONS_MAX, HREF_MAX, Publication};
use crate::feed::read_href;
use crate::json::{Key, Kind as Value, Reader, Source};
use crate::vocabulary::{Access, Link, relation};

/// How a link acquires the publication.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    OpenAccess,
    /// `acquisition`: OPDS's catch-all, fetched like open access.
    Acquisition,
    Borrow,
    Subscribe,
    Buy,
    /// A sample or preview: part of the book.
    Sample,
}

/// One acquisition link.
#[derive(Clone, Debug)]
pub struct Acquisition {
    pub kind: Kind,
    /// Where its href is in the document: [`Acquisition::href`] reads it.
    pub at: u32,
    /// Where its `properties` are: [`Acquisition::offer`] reads them.
    pub properties: u32,
    /// The href leads to another document (a license, a publication), not
    /// the book.
    pub indirect: bool,
    /// The href is a publication document, opened as one.
    pub document: bool,
    /// What the link allows, by the one rule ([`Link::access`]).
    access: Access,
}

impl Acquisition {
    /// Where it leads, read from `document` (the one it was read from)
    /// and resolved against `base`, that document's URL.
    pub fn href(&self, document: impl Source, base: &str) -> Option<String> {
        read_href(document, self.at, base)
    }

    /// What the reader can do with this link here.
    pub fn access(&self) -> Access {
        self.access
    }

    /// What its `properties` say: its price, its copies and holds. Read
    /// from `document`, the one it was read from, when it is shown.
    pub fn offer(&self, document: impl Source) -> Offer {
        let mut offer = Offer::default();
        if self.properties > 0 {
            let mut window = [0; 128];
            offer.read(&mut Reader::at(document, &mut window, self.properties));
        }
        offer
    }
}

/// What an acquisition link's properties say of it.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Offer {
    /// `price`: its value as written and its currency ("6.99 EUR").
    pub price: String,
    /// `availability.state` is `unavailable`.
    pub unavailable: bool,
    /// `copies.available`, `copies.total`, `holds.total` and
    /// `holds.position`.
    pub counts: [Option<u32>; 4],
}

/// The properties read, then the members of each, by name.
const MEMBERS: [&str; 11] = [
    "price",
    "availability",
    "copies",
    "holds",
    "value",
    "currency",
    "state",
    "available",
    "total",
    "position",
    "unavailable",
];

impl Offer {
    /// Whether no copy is free to borrow: a hold is all it can be.
    pub fn no_copy_free(&self) -> bool {
        self.unavailable || matches!(self.counts, [Some(0), Some(1..), ..])
    }

    /// The button that acts on a link offering `access`, as CrossPoint's
    /// own catalog names it: Place Hold for a loan with no copy free.
    pub fn action(&self, access: Access) -> &'static str {
        match access {
            Access::Buy => "Buy",
            Access::Borrow if self.no_copy_free() => "Place Hold",
            Access::Borrow => "Borrow",
            _ => "Download",
        }
    }

    /// Reads the `properties` object `reader` is at.
    fn read<S: Source>(&mut self, reader: &mut Reader<S>) {
        if reader.kind() != Value::Object {
            return;
        }
        reader.object();
        let mut key = Key::new();
        let mut currency = String::new();
        while reader.next_key(&mut key) {
            let property = key.find(&MEMBERS);
            if !matches!(property, Some(0..4)) || reader.kind() != Value::Object {
                reader.skip();
                continue;
            }
            reader.object();
            while reader.next_key(&mut key) {
                match (property, key.find(&MEMBERS)) {
                    (Some(0), Some(4)) => drop(reader.text(&mut self.price, 16)),
                    (Some(0), Some(5)) => drop(reader.text(&mut currency, 8)),
                    (_, Some(6)) => {
                        let mut state = Key::new();
                        reader.short(&mut state);
                        self.unavailable = state.find(&MEMBERS) == Some(10);
                    }
                    (Some(2), Some(member @ 7..=8)) => self.counts[member - 7] = reader.integer(),
                    (Some(3), Some(member @ 8..=9)) => self.counts[member - 6] = reader.integer(),
                    _ => reader.skip(),
                }
            }
        }
        if !self.price.is_empty() && !currency.is_empty() {
            self.price.push(' ');
            self.price.push_str(&currency);
        }
    }
}

impl Publication {
    /// The link the reader acts on: the most any link offers (a download,
    /// then a loan, then a purchase), open access before the catch-all.
    pub fn acquisition(&self) -> Option<&Acquisition> {
        let best = self.access();
        let mut offered = self
            .acquisitions
            .iter()
            .filter(|acquisition| acquisition.access() == best && best > Access::NotHere);
        let first = offered.clone().next();
        offered
            .find(|acquisition| acquisition.kind == Kind::OpenAccess)
            .or(first)
    }

    /// A sample or preview in an EPUB, which the reader opens.
    pub fn sample(&self) -> Option<&Acquisition> {
        self.acquisitions
            .iter()
            .find(|acquisition| acquisition.kind == Kind::Sample)
    }

    /// What the reader can do with it here: the most any link offers.
    pub fn access(&self) -> Access {
        self.acquisitions
            .iter()
            .map(Acquisition::access)
            .max()
            .unwrap_or(Access::None)
    }

    /// Keeps `link` when it acquires the publication, or is a sample the
    /// reader opens.
    pub(super) fn offer_acquisition(&mut self, link: &Link) {
        let bits = link.relations;
        let kind = if bits & relation::OPEN_ACCESS != 0 {
            Kind::OpenAccess
        } else if bits & relation::ACQUISITION != 0 {
            Kind::Acquisition
        } else if bits & relation::BORROW != 0 {
            Kind::Borrow
        } else if bits & relation::SUBSCRIBE != 0 {
            Kind::Subscribe
        } else if bits & relation::BUY != 0 {
            Kind::Buy
        } else if bits & relation::SAMPLE != 0 && link.opens() {
            Kind::Sample
        } else {
            return;
        };
        let at = link.href_at();
        if at == 0 || link.href.len() > HREF_MAX {
            return;
        }
        let access = link.access();
        let acquisition = Acquisition {
            access,
            kind,
            at,
            properties: link.properties,
            indirect: link.indirect,
            document: link.is_document(),
        };
        if self.acquisitions.len() < ACQUISITIONS_MAX {
            self.acquisitions.push(acquisition);
        } else if access == Access::Download {
            // Full: a download takes the place of the last link that is not
            // one, so the book stays downloadable.
            let other = self
                .acquisitions
                .iter_mut()
                .rev()
                .find(|known| known.access != Access::Download);
            if let Some(other) = other {
                *other = acquisition;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(properties: &str) -> Offer {
        let json = alloc::format!(r#"{{"properties": {properties}}}"#);
        let acquisition = Acquisition {
            kind: Kind::Buy,
            at: 0,
            properties: 15,
            indirect: false,
            document: false,
            access: Access::Buy,
        };
        acquisition.offer(json.as_bytes())
    }

    #[test]
    fn what_a_link_offers() {
        let bought = offer(r#"{"price": {"currency": "EUR", "value": 6.99}}"#);
        assert_eq!(bought.price, "6.99 EUR");
        assert_eq!(bought.action(Access::Buy), "Buy");
        let lent = offer(
            r#"{"availability": {"state": "available"}, "copies": {"total": 5, "available": 2},
                "holds": {"total": 3, "position": 1}}"#,
        );
        assert_eq!(lent.counts, [Some(2), Some(5), Some(3), Some(1)]);
        assert_eq!(lent.action(Access::Borrow), "Borrow");
        let none_free = offer(r#"{"copies": {"total": 5, "available": 0}}"#);
        assert_eq!(none_free.action(Access::Borrow), "Place Hold");
        assert!(offer(r#"{"availability": {"state": "unavailable"}}"#).no_copy_free());
        assert!(!offer(r#"{"copies": {"total": 0, "available": 0}}"#).no_copy_free());
        assert_eq!(
            offer(r#"{"price": {"value": "free"}, "x": [1]}"#).price,
            "free"
        );
        assert_eq!(offer("[]          "), Offer::default());
    }
}
