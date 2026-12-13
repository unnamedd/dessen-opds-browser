//! The reader against small documents: strings and their caps, numbers,
//! deep nesting, offsets, broken input and an empty window.

use alloc::string::String;

use super::*;

fn reader<'window>(
    json: &'window [u8],
    window: &'window mut [u8],
) -> Reader<'window, &'window [u8]> {
    Reader::new(json, window)
}

#[test]
fn strings_escapes_and_caps() {
    let mut window = [0; 3];
    let json =
        br#"["A \"q\" \u00e9 \ud83d\ude00 \/", "\u00e9\u00e9\u00e9", "x\ud800y\udc00z\ud800"]"#;
    let mut reader = reader(json, &mut window);
    assert!(reader.array());
    let mut text = String::new();
    assert!(reader.next_item());
    assert!(reader.text(&mut text, 100));
    assert_eq!(text, "A \"q\" \u{e9} \u{1F600} /");
    text.clear();
    assert!(reader.next_item());
    assert!(!reader.text(&mut text, 5), "cut, so not whole");
    assert_eq!(text, "\u{e9}\u{e9}", "cut at a character boundary");
    text.clear();
    assert!(reader.next_item());
    assert!(reader.text(&mut text, 100));
    assert_eq!(
        text, "x\u{FFFD}y\u{FFFD}z\u{FFFD}",
        "lone surrogates, high, low and at the end, are U+FFFD"
    );
    assert!(!reader.next_item());
    assert!(!reader.failed());
}

#[test]
fn raw_utf8_is_assembled() {
    let mut window = [0; 1];
    let json = "\"Myst\u{e8}re \u{1F600} \u{4e2d}\"".as_bytes();
    let mut text = String::new();
    assert!(reader(json, &mut window).text(&mut text, 100));
    assert_eq!(text, "Myst\u{e8}re \u{1F600} \u{4e2d}");
    let broken = b"\"a\xff\xc3b\"";
    text.clear();
    assert!(reader(broken, &mut window).text(&mut text, 100));
    assert_eq!(text, "a\u{FFFD}\u{FFFD}b");
}

#[test]
fn numbers_and_literals() {
    let mut window = [0; 2];
    let json = b"[12, 0.25, -3, 1e3, true, false, null, 4.5]";
    let mut reader = reader(json, &mut window);
    assert!(reader.array());
    assert!(reader.next_item());
    assert_eq!(reader.integer(), Some(12));
    assert!(reader.next_item());
    let mut text = String::new();
    assert!(reader.text(&mut text, 8));
    assert_eq!(text, "0.25");
    assert!(reader.next_item());
    assert_eq!(reader.integer(), Some(0), "negative numbers are not counts");
    assert!(reader.next_item());
    assert_eq!(reader.integer(), Some(1));
    for _ in 0..3 {
        assert!(reader.next_item());
        assert_eq!(reader.kind(), Kind::Literal);
        assert_eq!(reader.integer(), None, "a literal is skipped");
    }
    assert!(reader.next_item());
    assert_eq!(reader.integer(), Some(4), "a fraction is cut");
    assert!(!reader.next_item());
    assert!(!reader.failed());
}

#[test]
fn skips_deep_documents_without_recursion() {
    let mut json = alloc::vec::Vec::new();
    json.extend_from_slice(b"{\"deep\":");
    json.extend(core::iter::repeat_n(b'[', 100_000));
    json.extend(core::iter::repeat_n(b']', 100_000));
    json.extend_from_slice(b",\"after\":\"yes\"}");
    let mut window = [0; 64];
    let mut reader = Reader::new(json.as_slice(), &mut window);
    let mut key = Key::new();
    assert!(reader.object());
    assert!(reader.next_key(&mut key));
    assert!(key.is("deep"));
    reader.skip();
    assert!(reader.next_key(&mut key));
    assert!(key.is("after"));
    let mut text = String::new();
    reader.text(&mut text, 10);
    assert_eq!(text, "yes");
    assert!(!reader.next_key(&mut key));
    assert!(!reader.failed());
}

#[test]
fn offsets_count_from_the_document_start() {
    let mut window = [0; 4];
    let json = b"  [ {\"a\":1},  {\"b\":2} ]";
    let mut reader = Reader::new(json.as_slice(), &mut window);
    assert_eq!(reader.offset(), 2);
    assert!(reader.array());
    assert!(reader.next_item());
    assert_eq!(reader.offset(), 4);
    reader.skip();
    assert!(reader.next_item());
    assert_eq!(reader.offset(), 14);
    let mut window = [0; 4];
    let mut again = Reader::at(json.as_slice(), &mut window, 14);
    let mut key = Key::new();
    assert!(again.object());
    assert!(again.next_key(&mut key));
    assert!(key.is("b"));
}

#[test]
fn broken_input_fails_and_stops() {
    for json in [
        &b"{"[..],
        b"{\"a\"",
        b"{\"a\":",
        b"{\"a\":[1,",
        b"\"abc",
        b"\"\\u12",
        b"]",
        b"}",
        b"<html>",
        b"",
    ] {
        let mut window = [0; 8];
        let mut reader = Reader::new(json, &mut window);
        reader.skip();
        assert!(reader.failed(), "{json:?}");
        assert_eq!(reader.kind(), Kind::Invalid);
        assert!(!reader.next_item());
        assert!(!reader.next_key(&mut Key::new()));
    }
}

#[test]
fn short_strings_overflow_to_nothing() {
    let mut window = [0; 16];
    let mut short = Short::<4>::new();
    assert!(Reader::new(&b"\"self\""[..], &mut window).short(&mut short));
    assert!(short.is("self"));
    assert!(Reader::new(&b"\"selfish\""[..], &mut window).short(&mut short));
    assert!(!short.is("self"));
    assert_eq!(short.bytes(), b"");
}

#[test]
fn an_empty_window_reads_nothing() {
    let mut window = [0; 0];
    let mut reader = Reader::new(&b"[1]"[..], &mut window);
    assert_eq!(reader.kind(), Kind::Invalid);
    reader.skip();
    assert!(reader.failed());
}
