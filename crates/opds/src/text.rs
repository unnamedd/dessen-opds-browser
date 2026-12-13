//! Text for the screen: descriptions out of HTML, white space collapsed,
//! long text cut with an ellipsis. Logic only; the UI lays it out.

use alloc::string::String;
use alloc::vec::Vec;

use crate::utf8;

/// The ellipsis a cut text ends with.
pub const ELLIPSIS: char = '\u{2026}';

/// `text` as plain paragraphs, at most `max` bytes: tags removed (a block
/// tag such as `<p>`, `<br>`, `<li>` or `<div>` ends a paragraph), the
/// common entities decoded, white space collapsed to one space, paragraphs
/// separated by one `\n`. Cut at a character boundary, with an ellipsis,
/// when longer. Plain text goes through the same way: a `<` that does not
/// start a tag stays.
///
/// `cut` says `text` itself was cut (a description at its cap): then a tag
/// or an entity it ends inside is left out, and the result ends with an
/// ellipsis.
pub fn plain(text: &str, max: usize, cut: bool) -> String {
    let bytes = text.as_bytes();
    // Allocated once: the text never grows (a tag or an entity is longer
    // than what it becomes), it is cut a little past `max`, and an
    // ellipsis may end it.
    let room = bytes.len().min(max) + 2 * ELLIPSIS.len_utf8();
    let mut out = String::with_capacity(room);
    let mut pending = Gap::None;
    let mut at = 0;
    while at < bytes.len() && out.len() <= max {
        // A run of ordinary text: it ends at an ASCII byte, so on a
        // character boundary.
        let run = bytes[at..]
            .iter()
            .position(|&byte| matches!(byte, b'<' | b'&' | 0xC2) || byte.is_ascii_whitespace())
            .map_or(bytes.len(), |found| at + found);
        if run > at {
            gap(&mut out, &mut pending);
            // Past `max` the rest is cut off anyway: up to the boundary of
            // the character that crosses it.
            let mut end = run.min(at + max + 1 - out.len());
            while !text.is_char_boundary(end) {
                end += 1;
            }
            out.push_str(text.get(at..end).unwrap_or(""));
            at = end;
            continue;
        }
        let rest = &bytes[at..];
        if let Some(length) = tag(rest) {
            // An inline tag (`<b>`) joins what is around it, as HTML does.
            if is_block(&rest[..length]) {
                pending = Gap::Paragraph;
            }
            at += length;
        } else if let Some((character, length)) = entity(rest) {
            if character == ' ' {
                pending = pending.max(Gap::Word);
            } else {
                gap(&mut out, &mut pending);
                out.push(character);
            }
            at += length;
        } else if rest.starts_with(&[0xC2, 0xA0]) || rest[0].is_ascii_whitespace() {
            // A no-break space is white space here.
            pending = pending.max(Gap::Word);
            at += if rest[0] == 0xC2 { 2 } else { 1 };
        } else if cut && unfinished(rest) {
            break;
        } else {
            // A `<` or `&` that starts nothing, or a character from 0xC2.
            let length = if rest[0] == 0xC2 { 2 } else { 1 };
            gap(&mut out, &mut pending);
            out.push_str(text.get(at..at + length).unwrap_or(""));
            at += length;
        }
    }
    shorten(&mut out, max);
    if cut && !out.ends_with(ELLIPSIS) {
        let kept = out.trim_ascii_end().len();
        out.truncate(kept);
        out.push(ELLIPSIS);
        shorten(&mut out, max);
    }
    out
}

/// Whether `rest`, the end of a cut text, is the start of a tag or an
/// entity the cut broke off: a `<` and a letter, `/` or `!` with no `>` or
/// `<` after it, or a `&` and a few letters or digits with no `;`.
fn unfinished(rest: &[u8]) -> bool {
    match rest {
        [b'<', after, tail @ ..] => {
            (after.is_ascii_alphabetic() || *after == b'/' || *after == b'!')
                && !tail.iter().any(|&byte| byte == b'>' || byte == b'<')
        }
        [b'<'] => true,
        [b'&', tail @ ..] => {
            tail.len() < 10
                && tail
                    .iter()
                    .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'#')
        }
        _ => false,
    }
}

/// What separates the next text from the text before it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    None,
    Word,
    Paragraph,
}

/// Writes the pending gap before more text (none at the start).
fn gap(out: &mut String, pending: &mut Gap) {
    if !out.is_empty() {
        match pending {
            Gap::Paragraph => out.push('\n'),
            Gap::Word => out.push(' '),
            Gap::None => {}
        }
    }
    *pending = Gap::None;
}

/// The length of the tag `text` starts with (`<` to `>`), if it is one: a
/// letter, `/` or `!` after the `<`, and a `>` before the next `<`.
fn tag(text: &[u8]) -> Option<usize> {
    let after = *text.get(1)?;
    if text[0] != b'<' || !(after.is_ascii_alphabetic() || after == b'/' || after == b'!') {
        return None;
    }
    let end = text[1..]
        .iter()
        .position(|&byte| byte == b'>' || byte == b'<')?
        + 1;
    (text[end] == b'>').then_some(end + 1)
}

/// The tags that break a paragraph, between spaces.
const BLOCKS: &[u8] = b" p br div li ul ol blockquote tr hr h1 h2 h3 h4 h5 h6 ";

fn is_block(tag: &[u8]) -> bool {
    let name = tag
        .strip_prefix(b"</")
        .or_else(|| tag.strip_prefix(b"<"))
        .unwrap_or(tag);
    let end = name
        .iter()
        .position(|byte| !byte.is_ascii_alphanumeric())
        .unwrap_or(name.len());
    // The name in lower case between spaces, found in the list of blocks.
    let mut word = [b' '; 12];
    let Some(letters) = word.get_mut(1..=end) else {
        return false;
    };
    letters.copy_from_slice(&name[..end]);
    letters.make_ascii_lowercase();
    let word = &word[..end + 2];
    end > 0 && BLOCKS.windows(word.len()).any(|window| window == word)
}

/// The named entities decoded, and what each stands for.
const NAMED: [(&[u8], char); 7] = [
    (b"amp", '&'),
    (b"lt", '<'),
    (b"gt", '>'),
    (b"quot", '"'),
    (b"apos", '\''),
    (b"nbsp", ' '),
    (b"hellip", ELLIPSIS),
];

/// The entity `text` starts with (`&amp;`, `&#233;`, `&#xE9;`...): its
/// character and length.
fn entity(text: &[u8]) -> Option<(char, usize)> {
    if text.first() != Some(&b'&') {
        return None;
    }
    let end = text.iter().take(10).position(|&byte| byte == b';')?;
    let name = &text[1..end];
    if let Some(&(_, character)) = NAMED.iter().find(|(known, _)| *known == name) {
        return Some((character, end + 1));
    }
    let (radix, digits) = match name {
        [b'#', b'x' | b'X', digits @ ..] => (16, digits),
        [b'#', digits @ ..] => (10, digits),
        _ => return None,
    };
    // At most 7 digits (the `;` is within 10 bytes): no overflow.
    let mut code: u32 = 0;
    for &digit in digits {
        let value = match digit {
            b'0'..=b'9' => digit - b'0',
            b'a'..=b'f' if radix == 16 => digit - b'a' + 10,
            b'A'..=b'F' if radix == 16 => digit - b'A' + 10,
            _ => return None,
        };
        code = code * radix + u32::from(value);
    }
    Some((
        char::from_u32(code).filter(|character| !digits.is_empty() && !character.is_control())?,
        end + 1,
    ))
}

/// Cuts `text` to at most `max` bytes, at a character boundary and before
/// trailing white space, ending with an ellipsis when anything was cut.
pub fn shorten(text: &mut String, max: usize) {
    if text.len() <= max {
        return;
    }
    let mut end = max.saturating_sub(ELLIPSIS.len_utf8());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    let kept = text.trim_ascii_end().len();
    text.truncate(kept);
    text.push(ELLIPSIS);
}

/// Plain paragraphs (from [`plain`]) in pieces of at most about `max`
/// bytes, for a screen that pages between whole pieces: a paragraph is a
/// piece, and a longer one is cut after the last sentence that fits (else
/// the last word, else at a character), so a piece always fits a page.
pub fn pieces(text: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let mut pieces = Vec::new();
    for paragraph in utf8::split(text, b'\n') {
        let mut rest = paragraph.trim_ascii();
        while !rest.is_empty() {
            let end = if rest.len() <= max {
                rest.len()
            } else {
                cut_at(rest, max)
            };
            let Some((piece, after)) = rest.split_at_checked(end) else {
                break;
            };
            pieces.push(String::from(piece.trim_ascii_end()));
            rest = after.trim_ascii_start();
        }
    }
    pieces
}

/// Where to cut `text`, longer than `max`: after the last sentence that
/// ends by `max`, else at the last space, else at a character boundary
/// (at least one character, so cutting always moves on).
fn cut_at(text: &str, max: usize) -> usize {
    let head = &text.as_bytes()[..=max];
    let sentence = head
        .windows(2)
        .rposition(|pair| matches!(pair[0], b'.' | b'!' | b'?') && pair[1] == b' ')
        .map(|at| at + 1);
    let word = head.iter().rposition(|&byte| byte == b' ');
    if let Some(at) = sentence.or(word).filter(|&at| at > 0) {
        return at;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if end == 0 {
        end = (1..text.len())
            .find(|&at| text.is_char_boundary(at))
            .unwrap_or(text.len());
    }
    end
}

/// The year of a date as OPDS writes it ("1864-01-01", "1864"), or "".
pub fn year(date: &str) -> &str {
    let date = date.trim_ascii();
    let digits = date.bytes().take_while(u8::is_ascii_digit).count();
    date.get(..4).filter(|_| digits == 4).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_are_paragraphs_cut_after_sentences() {
        assert_eq!(pieces("One.\nTwo.", 100), ["One.", "Two."]);
        assert_eq!(pieces("", 100), [] as [String; 0]);
        assert_eq!(pieces(" \n\n ", 100), [] as [String; 0]);
        assert_eq!(
            pieces("A short one. A second one. A third.", 28),
            ["A short one. A second one.", "A third."]
        );
        assert_eq!(
            pieces("no sentence ends here at all", 12),
            ["no sentence", "ends here at", "all"]
        );
        assert_eq!(pieces("abcdefgh", 3), ["abc", "def", "gh"]);
        let accents = "\u{e9}\u{e9}\u{e9}";
        assert_eq!(pieces(accents, 3), ["\u{e9}", "\u{e9}", "\u{e9}"]);
        assert_eq!(
            pieces(accents, 1),
            ["\u{e9}", "\u{e9}", "\u{e9}"],
            "never stuck"
        );
        let long = "Word. ".repeat(500);
        let cut = pieces(&long, 400);
        assert!(
            cut.iter()
                .all(|piece| piece.len() <= 400 && piece.ends_with('.'))
        );
        assert_eq!(
            cut.concat().len() + cut.len() - 1,
            long.trim_ascii_end().len()
        );
    }

    #[test]
    fn html_becomes_paragraphs() {
        let html = "<p>Le professeur <b>Lidenbrock</b> trouve&nbsp;un document.</p>\n<p>Axel &amp; Hans&#8230; <i>vont</i></p><br/>Fin &#xE9;&eacute;";
        assert_eq!(
            plain(html, 200, false),
            "Le professeur Lidenbrock trouve un document.\nAxel & Hans\u{2026} vont\nFin \u{e9}&eacute;"
        );
    }

    #[test]
    fn a_cut_text_drops_what_the_cut_broke() {
        let cut = |text: &str| plain(text, 100, true);
        assert_eq!(
            cut("<p>One</p><p>Two <a href=\"http://exa"),
            "One\nTwo\u{2026}"
        );
        assert_eq!(cut("Axel &amp; Hans &hell"), "Axel & Hans\u{2026}");
        assert_eq!(cut("Axel &#82"), "Axel\u{2026}");
        assert_eq!(cut("Axel <"), "Axel\u{2026}");
        assert_eq!(cut("x < y"), "x < y\u{2026}", "not a tag");
        assert_eq!(cut("a <b>bold</b> c &"), "a bold c\u{2026}");
        assert_eq!(cut(""), "\u{2026}");
        assert_eq!(plain("abc def", 5, true), "ab\u{2026}", "the cap holds");
        assert_eq!(
            plain("Axel <b", 100, false),
            "Axel <b",
            "a whole text keeps it"
        );
    }

    #[test]
    fn no_break_spaces_and_other_characters() {
        assert_eq!(
            plain("a\u{a0}\u{a0}b \u{a7}1 \u{e9}", 100, false),
            "a b \u{a7}1 \u{e9}"
        );
        assert_eq!(
            plain("&#0;&#x110000;&#;&bogus;x", 100, false),
            "&#0;&#x110000;&#;&bogus;x"
        );
    }

    #[test]
    fn inline_tags_join_words() {
        assert_eq!(
            plain("<b>Ar</b>rakis <i>is</i> dry", 100, false),
            "Arrakis is dry"
        );
    }

    #[test]
    fn plain_text_stays() {
        assert_eq!(plain("  a <3 b\n\n\tc  ", 100, false), "a <3 b c");
        assert_eq!(plain("x < y and y > z", 100, false), "x < y and y > z");
        assert_eq!(plain("Tom & Jerry; fin", 100, false), "Tom & Jerry; fin");
        assert_eq!(plain("", 10, false), "");
        assert_eq!(plain("<p></p>", 10, false), "");
    }

    #[test]
    fn caps_cut_at_characters() {
        let text = plain("\u{e9}t\u{e9} \u{e9}t\u{e9} \u{e9}t\u{e9}", 10, false);
        assert!(text.len() <= 10, "{text}");
        assert!(text.ends_with(ELLIPSIS));
        assert_eq!(text, "\u{e9}t\u{e9}\u{2026}");
        let mut long = String::from("abc def");
        shorten(&mut long, 7);
        assert_eq!(long, "abc def");
        shorten(&mut long, 6);
        assert_eq!(long, "abc\u{2026}");
    }

    #[test]
    fn labels_and_years() {
        assert_eq!(year("1864-01-01"), "1864");
        assert_eq!(year("2018-04-23T22:15:00Z"), "2018");
        assert_eq!(year("1864"), "1864");
        assert_eq!(year("April 1864"), "");
    }
}
