//! The list's rows on the card (`feed/chunks.rs`): read back as they were
//! read, whichever chunk the window held; none, never a wrong row, from a
//! chunk that is missing or damaged; rows walked again across two chunks
//! not read again; and the memory a list holds, the same for 32 rows as
//! for 500.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::common::{Rows, WINDOW, describe, fixture};
use opds::feed::{Memory, RowStore};
use opds::json::Reader;
use opds::{Access, Feed};

/// A store the test keeps a handle on, to damage it: the keys written, and
/// how many reads it answered.
#[derive(Clone, Default)]
struct Shared(Rc<Memory>, Rc<RefCell<Vec<u16>>>, Rc<Cell<usize>>);

impl RowStore for Shared {
    fn write(&self, key: u16, bytes: &[u8]) -> bool {
        self.1.borrow_mut().push(key);
        self.0.write(key, bytes)
    }

    fn read_at(&self, key: u16, offset: u32, out: &mut [u8]) -> Option<usize> {
        self.2.set(self.2.get() + 1);
        self.0.read_at(key, offset, out)
    }
}

fn index(document: &[u8], base: &str, store: &Shared) -> Feed {
    let mut window = vec![0; WINDOW];
    let mut reader = Reader::new(document, &mut window);
    Feed::index(&mut reader, base, "", Box::new(store.clone())).unwrap()
}

const PAGES: [&str; 5] = [
    "test.opds.io/2.0/home.json",
    "test.opds.io/2.0/navigation.json",
    "test.opds.io/2.0/publications.json",
    "opds.example/long/books.json",
    "opds.example/long/links.json",
];

#[test]
fn every_list_reads_back_from_its_chunks() {
    for path in PAGES {
        let document = fixture(path);
        let base = format!("https://{path}");
        let store = Shared::default();
        let mut list = index(&document, &base, &store);
        let read = describe(&list, &document);
        list.release();
        assert_eq!(describe(&list, &document), read, "{path}");
        // Backwards, the window moving every chunk.
        let rows = list.rows_vec();
        for row in rows.iter().rev() {
            assert_eq!(
                list.row(usize::from(row.index)).map(|row| row.offset),
                Some(row.offset)
            );
        }
    }
}

#[test]
fn a_list_of_150_is_one_list_in_chunks() {
    let document = fixture("opds.example/long/books.json");
    let store = Shared::default();
    let list = index(&document, "https://opds.example/long/books.json", &store);
    assert_eq!((list.len(), list.more), (150, false));
    assert_eq!(list.title_of(&list.row(139).unwrap()), "Book 140");
    let mut keys = store.1.borrow().clone();
    keys.sort_unstable();
    keys.dedup();
    let rows: Vec<u16> = (0..10).collect();
    let texts = rows.iter().map(|chunk| 0x200 | chunk);
    let both: Vec<u16> = rows.iter().copied().chain(texts).collect();
    assert_eq!(keys, both, "ten chunks of 16, rows and text");
}

#[test]
fn a_damaged_or_missing_chunk_shows_no_rows_never_wrong_ones() {
    let document = fixture("opds.example/long/books.json");
    let store = Shared::default();
    let mut list = index(&document, "https://opds.example/long/books.json", &store);
    list.release();
    let mut chunk = vec![0; 4096];
    let length = store.0.read_at(1, 0, &mut chunk).unwrap();
    chunk.truncate(length);
    chunk[40] ^= 1;
    store.0.write(1, &chunk);
    assert!(list.row(16).is_none() && list.row(31).is_none(), "damaged");
    assert_eq!(list.title_of(&list.row(32).unwrap()), "Book 033");
    store.0.write(2, &[]);
    assert_eq!(list.title_of(&list.row(15).unwrap()), "Book 016");
    assert_eq!(list.title_of(&list.row(48).unwrap()), "Book 049");
    assert!(
        list.row(33).is_none(),
        "cut, once the window and the chunk kept before it left it"
    );
    // Another list's chunk, at the same place, is not taken.
    let other = Shared::default();
    let mut moved = index(&document, "https://opds.example/other.json", &other);
    moved.release();
    let mut theirs = vec![0; 4096];
    let length = store.0.read_at(0, 0, &mut theirs).unwrap();
    other.0.write(0, &theirs[..length]);
    assert!(moved.row(0).is_none());
}

/// A screen walks the rows in sight several times a frame (to route the
/// input, to land focus, to paint), and they often straddle two chunks:
/// the second walk and every one after it read nothing from the card. On
/// a device each read opens a file. A row of a third chunk lets the first
/// go, and it is read again.
#[test]
fn rows_walked_again_across_two_chunks_are_not_read_again() {
    let document = fixture("opds.example/long/books.json");
    let store = Shared::default();
    let mut list = index(&document, "https://opds.example/long/books.json", &store);
    list.release();
    let walk = |list: &Feed| {
        for index in 10..22 {
            assert_ne!(list.texts(index).unwrap().0, "");
            assert!(list.row(index).is_some());
        }
    };
    walk(&list);
    let first = store.2.replace(0);
    assert!(first > 0, "the first walk reads chunks 0 and 1");
    for _ in 0..4 {
        walk(&list);
    }
    assert_eq!(store.2.get(), 0, "walked again, nothing is read");
    assert_eq!(list.title_of(&list.row(40).unwrap()), "Book 041");
    store.2.set(0);
    assert_eq!(list.title_of(&list.row(10).unwrap()), "Book 011");
    assert!(
        store.2.get() > 0,
        "chunk 0 went for chunk 2, and is read again"
    );
}

/// A chunk that changed while the one before it was kept is written back
/// before that one is the window again: what changed is never lost with it.
#[test]
fn a_changed_chunk_is_written_back_before_the_one_kept_shows_again() {
    let document = fixture("opds.example/long/books.json");
    let store = Shared::default();
    let mut list = index(&document, "https://opds.example/long/books.json", &store);
    list.release();
    assert!(
        list.row(5).is_some() && list.row(20).is_some(),
        "chunks 0, 1"
    );
    list.mark_downloaded(20, &mut |_, title| title == "Book 021");
    assert_eq!(list.title_of(&list.row(5).unwrap()), "Book 006");
    assert_eq!(list.row(40).map(|row| row.index), Some(40), "chunk 2");
    let access = list.row(20).map(|row| (row.access, row.looked));
    assert_eq!(access, Some((Access::Downloaded, true)), "read back");
    list.release();
    let access = list.row(20).map(|row| (row.access, row.looked));
    assert_eq!(access, Some((Access::Downloaded, true)), "and kept");
}

/// The memory a list holds while its screen shows every row, one at a
/// time, as a lazy list builds them: the window, the chunk before it and
/// the parts, not the rows. 32, 150 and 500 rows cost the same.
#[test]
fn a_list_holds_the_same_memory_for_32_150_and_500_rows() {
    let mut figures = Vec::new();
    for (rows, path) in [
        (32, "opds.example/long/500.json"),
        (150, "opds.example/long/books.json"),
        (500, "opds.example/long/500.json"),
    ] {
        let mut document = fixture(path);
        if rows == 32 {
            // The first 32 publications, closed.
            let end = document
                .windows(10)
                .position(|bytes| bytes == b"\"Book 033\"")
                .unwrap();
            let end = document[..end]
                .iter()
                .rposition(|&byte| byte == b',')
                .unwrap();
            document.truncate(end);
            document.extend_from_slice(b"]}");
        }
        let base = format!("https://{path}");
        let store = Shared::default();
        let mut list = index(&document, &base, &store);
        list.release();
        let mut shown = 0;
        for index in 0..list.len() {
            let texts = list.texts(index).unwrap();
            assert_ne!(texts.0, "");
            shown = shown.max(list.memory());
        }
        assert_eq!(list.len(), rows, "{path}");
        figures.push(shown);
    }
    eprintln!("memory held for 32, 150, 500 rows: {figures:?}");
    let most = figures.iter().max().unwrap() - figures.iter().min().unwrap();
    assert!(most <= 64, "the same, give or take a title: {figures:?}");
    assert!(figures.iter().all(|&figure| figure < 2048), "{figures:?}");
}

/// A covered list is let go of, its own memory kept beside its rows, and
/// read back the same; a damaged or another list's file is not taken.
#[test]
fn a_kept_list_reads_back_as_it_was() {
    for path in PAGES {
        let document = fixture(path);
        let base = format!("https://{path}");
        let store = Shared::default();
        let mut list = index(&document, &base, &store);
        let read = describe(&list, &document);
        let parts: Vec<_> = list.parts().collect();
        assert!(list.keep(), "{path}");
        drop(list);
        let back = Feed::load(&base, Box::new(store.clone())).unwrap();
        assert_eq!(describe(&back, &document), read, "{path}");
        assert_eq!(back.parts().collect::<Vec<_>>(), parts);
        assert!(Feed::load("https://other.example/", Box::new(store.clone())).is_none());
        let mut file = vec![0; 1024];
        let length = store.0.read_at(0x300, 0, &mut file).unwrap();
        file.truncate(length);
        file[length - 1] ^= 0x20;
        store.0.write(0x300, &file);
        assert!(
            Feed::load(&base, Box::new(store.clone())).is_none(),
            "damaged"
        );
    }
}

/// Text read back in pieces: a character cut by a piece's end is carried
/// to the next, never turned into U+FFFD.
#[test]
fn text_across_pieces_reads_back_whole() {
    let titles: Vec<String> = (1..=16)
        .map(|count| format!("{}{}", "é".repeat(count * 3), "€"))
        .collect();
    let publications: Vec<String> = titles
        .iter()
        .map(|title| {
            format!(r#"{{"metadata":{{"title":"{title}"}},"links":[{{"rel":"http://opds-spec.org/acquisition","href":"b.epub","type":"application/epub+zip"}}]}}"#)
        })
        .collect();
    let document = format!(
        r#"{{"metadata":{{"title":"T"}},"publications":[{}]}}"#,
        publications.join(",")
    );
    let store = Shared::default();
    let mut list = index(document.as_bytes(), "https://example.org/", &store);
    list.release();
    for (index, title) in titles.iter().enumerate() {
        assert_eq!(list.texts(index).unwrap().0, *title);
    }
}

/// A free publication on the card already says Downloaded, from its row,
/// and keeps saying it once its chunk is written out and read back; the
/// others keep what they had. Book 140 is in the ninth chunk of 16.
#[test]
fn a_book_on_the_card_is_marked_downloaded_in_its_row() {
    let document = fixture("opds.example/long/books.json");
    let store = Shared::default();
    let mut list = index(&document, "https://opds.example/long/books.json", &store);
    let free = list.row(139).map(|row| row.access);
    assert_eq!(free, Some(Access::Download));
    let mut asked = Vec::new();
    let mut on_card = |_: &str, title: &str| {
        asked.push(String::from(title));
        title == "Book 140"
    };
    list.mark_downloaded(139, &mut on_card);
    list.mark_downloaded(130, &mut on_card);
    assert_eq!(asked.len(), 16, "row 139's chunk, each asked about once");
    assert_eq!(asked.first().map(String::as_str), Some("Book 129"));
    list.release();
    let row = |list: &Feed, index| list.row(index).map(|row| (row.access, row.looked));
    assert_eq!(
        row(&list, 139),
        Some((Access::Downloaded, true)),
        "read back from its chunk"
    );
    assert_eq!(row(&list, 138), Some((Access::Download, true)));
    assert_eq!(
        row(&list, 0),
        Some((Access::Download, false)),
        "not yet in sight"
    );

    // A download while the book was open: looked for again, alone.
    list.look_again(138);
    let mut again = 0;
    list.mark_downloaded(138, &mut |_, _| {
        again += 1;
        true
    });
    assert_eq!(again, 1);
    assert_eq!(row(&list, 138), Some((Access::Downloaded, true)));
}
