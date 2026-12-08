//! The saved catalogs: a JSON file in the app's folder,
//! `[{"title": "...", "url": "..."}, ...]`, read with the same parser as a
//! feed. Without the file the app offers the built-in list.
//!
//! A file that cannot be read as a list is kept as it is: the app shows the
//! built-in list and saves nothing over the user's catalogs
//! ([`List::file`]). Bounded: [`CATALOGS_MAX`] catalogs of [`URL_MAX`] and
//! [`TITLE_MAX`] bytes, about 5.5 KB of heap at most.

use alloc::string::String;
use alloc::vec::Vec;

use crate::Error;
use crate::json::{Key, Kind, Reader, Source};
use crate::url;

/// The most catalogs kept.
pub const CATALOGS_MAX: usize = 16;
/// The longest catalog title kept, in bytes.
pub const TITLE_MAX: usize = 64;
/// The longest catalog URL, in bytes: a longer one is refused, not cut.
pub const URL_MAX: usize = 256;

/// What the app offers before anything is added.
pub const BUILT_IN: &[(&str, &str)] =
    &[("OPDS Test Catalog", "https://test.opds.io/2.0/home.json")];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Catalog {
    pub title: String,
    pub url: String,
}

/// The built-in list.
pub fn built_in() -> Vec<Catalog> {
    BUILT_IN
        .iter()
        .map(|&(title, address)| Catalog {
            title: String::from(title),
            url: String::from(address),
        })
        .collect()
}

/// The catalog list the app shows, and whether it may be saved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct List {
    pub catalogs: Vec<Catalog>,
    /// The saved file could not be read as a list: it is kept, and nothing
    /// is saved over it.
    pub damaged: bool,
}

impl List {
    /// The list from the saved file: the built-in list when there is none
    /// (or it cannot be read from the card), and when it is damaged.
    pub fn load<S: Source>(reader: &mut Reader<S>) -> List {
        // No file (the card answers an error, read as nothing) or an empty
        // one: nothing to keep.
        let missing = reader.at_end();
        match read(reader) {
            Some(catalogs) => List {
                catalogs,
                damaged: false,
            },
            None => List {
                catalogs: built_in(),
                damaged: !missing,
            },
        }
    }

    /// The file to save; None when the saved one is damaged (keep it).
    pub fn file(&self) -> Option<String> {
        (!self.damaged).then(|| write(&self.catalogs))
    }
}

/// The catalogs in a saved file; None when it is not one (missing, or
/// broken). An entry without a web URL, or with a URL longer than
/// [`URL_MAX`], is skipped, and so is any past [`CATALOGS_MAX`]; one
/// without a title is titled with its host.
pub fn read<S: Source>(reader: &mut Reader<S>) -> Option<Vec<Catalog>> {
    if reader.kind() != Kind::Array {
        reader.skip();
        return None;
    }
    reader.array();
    let mut catalogs = Vec::with_capacity(CATALOGS_MAX);
    let mut key = Key::new();
    while reader.next_item() {
        let mut catalog = Catalog {
            title: String::new(),
            url: String::new(),
        };
        let mut whole = false;
        if reader.object() {
            while reader.next_key(&mut key) {
                match key.find(&["title", "url"]) {
                    Some(0) => {
                        reader.text(&mut catalog.title, TITLE_MAX);
                    }
                    Some(_) => whole = reader.text(&mut catalog.url, URL_MAX),
                    None => reader.skip(),
                }
            }
        }
        if whole && url::is_web(&catalog.url) && catalogs.len() < CATALOGS_MAX {
            if catalog.title.is_empty() {
                catalog.title.push_str(url::host(&catalog.url));
            }
            catalogs.push(catalog);
        }
    }
    (!reader.failed()).then_some(catalogs)
}

/// The file for `catalogs`.
pub fn write(catalogs: &[Catalog]) -> String {
    let mut out = String::from("[");
    for (index, catalog) in catalogs.iter().enumerate() {
        out.push_str(if index == 0 { "\n" } else { ",\n" });
        out.push_str("{\"title\": ");
        push_json(&mut out, &catalog.title);
        out.push_str(", \"url\": ");
        push_json(&mut out, &catalog.url);
        out.push('}');
    }
    out.push_str("\n]\n");
    out
}

/// `text` as a JSON string: quotes, backslashes and controls escaped.
fn push_json(out: &mut String, text: &str) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    out.push('"');
    let mut start = 0;
    for (at, &byte) in text.as_bytes().iter().enumerate() {
        if byte == b'"' || byte == b'\\' || byte < 0x20 {
            // `at` is an ASCII byte, so a character boundary.
            out.push_str(&text[start..at]);
            out.push('\\');
            if byte < 0x20 {
                out.push_str("u00");
                out.push(char::from(DIGITS[usize::from(byte >> 4)]));
                out.push(char::from(DIGITS[usize::from(byte & 15)]));
            } else {
                out.push(char::from(byte));
            }
            start = at + 1;
        }
    }
    out.push_str(&text[start..]);
    out.push('"');
}

/// A catalog for what was typed: `https://` added when there is no scheme,
/// spaces and quotes encoded; titled with its host until its feed names it.
pub fn from_input(typed: &str) -> Result<Catalog, Error> {
    let typed = typed.trim_ascii();
    let address = if url::is_absolute(typed) {
        url::resolve(typed, "")
    } else {
        let mut with_scheme = String::from("https://");
        with_scheme.push_str(typed);
        url::resolve(&with_scheme, "")
    };
    if !url::is_web(&address) || address.len() > URL_MAX {
        return Err(Error::BadUrl);
    }
    Ok(Catalog {
        title: String::from(url::host(&address)),
        url: address,
    })
}

/// Adds `catalog` at the end (or renames the one with its URL); false when
/// the list is full.
pub fn add(catalogs: &mut Vec<Catalog>, catalog: Catalog) -> bool {
    if let Some(known) = catalogs.iter_mut().find(|known| known.url == catalog.url) {
        known.title = catalog.title;
        return true;
    }
    if catalogs.len() >= CATALOGS_MAX {
        return false;
    }
    catalogs.push(catalog);
    true
}

/// Removes the catalog at `index`; false when there is none.
pub fn remove(catalogs: &mut Vec<Catalog>, index: usize) -> bool {
    let before = catalogs.len();
    let mut at = 0;
    catalogs.retain(|_| {
        at += 1;
        at - 1 != index
    });
    catalogs.len() < before
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Option<Vec<Catalog>> {
        let mut window = [0; 9];
        read(&mut Reader::new(text.as_bytes(), &mut window))
    }

    #[test]
    fn saved_lists_round_trip() {
        let mut catalogs = built_in();
        assert!(add(&mut catalogs, from_input("example.org/opds").unwrap()));
        assert!(add(
            &mut catalogs,
            Catalog {
                title: String::from("Quote \" back \\ tab\t \u{e9}"),
                url: String::from("https://q.test/"),
            }
        ));
        let text = write(&catalogs);
        assert_eq!(
            text,
            "[\n{\"title\": \"OPDS Test Catalog\", \"url\": \"https://test.opds.io/2.0/home.json\"},\n\
             {\"title\": \"example.org\", \"url\": \"https://example.org/opds\"},\n\
             {\"title\": \"Quote \\\" back \\\\ tab\\u0009 \u{e9}\", \"url\": \"https://q.test/\"}\n]\n"
        );
        assert_eq!(parse(&text), Some(catalogs));
        assert_eq!(parse(&write(&[])), Some(Vec::new()));
    }

    #[test]
    fn bad_entries_are_skipped_and_bad_files_are_none() {
        let text = r#"[{"title": "FTP", "url": "ftp://x/a"}, 7, {"url": "http://ok.test/feed"}, {"title": "B", "url": "https://b.test/", "x": [1]}]"#;
        let catalogs = parse(text).unwrap();
        assert_eq!(catalogs.len(), 2);
        assert_eq!(catalogs[0].title, "ok.test");
        assert_eq!(
            (catalogs[1].title.as_str(), catalogs[1].url.as_str()),
            ("B", "https://b.test/")
        );
        assert_eq!(parse(""), None);
        assert_eq!(parse("{}"), None);
        assert_eq!(parse(r#"[{"url": "https://a.test""#), None);
    }

    fn load(text: &str) -> List {
        let mut window = [0; 7];
        List::load(&mut Reader::new(text.as_bytes(), &mut window))
    }

    #[test]
    fn a_damaged_file_is_never_saved_over() {
        let missing = load("");
        assert_eq!(missing.catalogs, built_in());
        assert!(!missing.damaged);
        assert!(missing.file().is_some(), "nothing to keep");
        assert_eq!(
            load(" \n").file().as_deref(),
            Some(write(&built_in()).as_str())
        );
        for damaged in ["[{\"url\": \"https://a.test/\"", "{}", "x", "[1, 2"] {
            let list = load(damaged);
            assert_eq!(list.catalogs, built_in(), "{damaged}");
            assert!(list.damaged, "{damaged}");
            assert_eq!(list.file(), None, "{damaged}");
        }
        let saved = load(&write(&[Catalog {
            title: String::from("A"),
            url: String::from("https://a.test/"),
        }]));
        assert!(!saved.damaged);
        assert_eq!(saved.catalogs.len(), 1);
    }

    #[test]
    fn urls_past_the_cap_are_refused_not_cut() {
        let long = alloc::format!("https://a.test/{}", "p".repeat(URL_MAX));
        let file = alloc::format!(
            r#"[{{"title": "Long", "url": "{long}"}}, {{"url": "https://b.test/"}}]"#
        );
        let catalogs = parse(&file).unwrap();
        assert_eq!(catalogs.len(), 1);
        assert_eq!(catalogs[0].url, "https://b.test/");
        assert_eq!(from_input(&long), Err(Error::BadUrl));
        let fits = alloc::format!("https://a.test/{}", "p".repeat(URL_MAX - 15));
        assert_eq!(from_input(&fits).unwrap().url.len(), URL_MAX);
    }

    #[test]
    fn removing() {
        let mut catalogs = built_in();
        assert!(add(&mut catalogs, from_input("a.test").unwrap()));
        assert!(!remove(&mut catalogs, 2));
        assert!(remove(&mut catalogs, 0));
        assert_eq!(catalogs.len(), 1);
        assert_eq!(catalogs[0].url, "https://a.test");
    }

    #[test]
    fn typed_urls() {
        assert_eq!(
            from_input(" https://a.test/x y ").unwrap().url,
            "https://a.test/x%20y"
        );
        assert_eq!(from_input("a.test").unwrap().url, "https://a.test");
        assert_eq!(from_input("ftp://a.test"), Err(Error::BadUrl));
        assert_eq!(from_input(""), Err(Error::BadUrl));
        assert_eq!(from_input("https://"), Err(Error::BadUrl));
    }

    #[test]
    fn the_list_has_a_cap_and_no_duplicates() {
        let mut catalogs = Vec::new();
        for index in 0..CATALOGS_MAX {
            assert!(add(
                &mut catalogs,
                from_input(&alloc::format!("c{index}.test")).unwrap()
            ));
        }
        assert!(!add(&mut catalogs, from_input("one-more.test").unwrap()));
        let renamed = Catalog {
            title: String::from("Renamed"),
            url: String::from("https://c0.test"),
        };
        assert!(add(&mut catalogs, renamed));
        assert_eq!(catalogs[0].title, "Renamed");
        assert_eq!(catalogs.len(), CATALOGS_MAX);
    }
}
