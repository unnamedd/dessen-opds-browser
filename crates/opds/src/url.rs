//! URLs: an href resolved against the document it came from (RFC 3986 5.2,
//! without normalising case or percent-encoding), and percent-encoding for
//! a query.
//!
//! Every URL made here is plain ASCII: a byte a URI cannot hold (a space, a
//! control, a quote, a brace, anything not ASCII) is percent-encoded as it
//! is written, so the firmware, which refuses a URL with a space or a
//! control, gets one it accepts.

use alloc::string::String;

/// Where the parts of `url` end: after the scheme's colon, after the
/// authority, after the path, after the query (the fragment is the rest).
/// A part that is absent ends where the one before it does.
fn split(url: &[u8]) -> [usize; 4] {
    let scheme = match url.iter().position(|&byte| byte == b':') {
        Some(colon)
            if colon > 0
                && url[0].is_ascii_alphabetic()
                && url[..colon].iter().all(|&byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.')
                }) =>
        {
            colon + 1
        }
        _ => 0,
    };
    // The end of a part: at '#', also '?' from level 1, also '/' at 2.
    let after = |start: usize, level: u8| {
        url[start..]
            .iter()
            .position(|&byte| {
                byte == b'#' || (level > 0 && byte == b'?') || (level > 1 && byte == b'/')
            })
            .map_or(url.len(), |found| start + found)
    };
    let authority = if url[scheme..].starts_with(b"//") {
        after(scheme + 2, 2)
    } else {
        scheme
    };
    let path = after(authority, 1);
    let query = after(path, 0);
    [scheme, authority, path, query]
}

/// Whether `byte` may stand in a URI as it is.
fn allowed(byte: u8) -> bool {
    byte.is_ascii_graphic()
        && !matches!(
            byte,
            b'"' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'{' | b'|' | b'}'
        )
}

fn push_hex(out: &mut String, byte: u8) {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    out.push('%');
    out.push(char::from(DIGITS[usize::from(byte >> 4)]));
    out.push(char::from(DIGITS[usize::from(byte & 15)]));
}

/// Writes `bytes`, percent-encoding what a URI cannot hold.
fn push_clean(out: &mut String, bytes: &[u8]) {
    for &byte in bytes {
        if allowed(byte) {
            out.push(char::from(byte));
        } else {
            push_hex(out, byte);
        }
    }
}

/// Writes `path` with its "." and ".." segments removed (RFC 3986 5.2.4);
/// a ".." never climbs above where `out` was.
fn push_path(out: &mut String, path: &[u8]) {
    let root = out.len();
    let pop = |out: &mut String| {
        let cut = out.as_bytes()[root..]
            .iter()
            .rposition(|&byte| byte == b'/')
            .map_or(root, |slash| root + slash);
        out.truncate(cut);
    };
    let mut rest = path;
    while !rest.is_empty() {
        if let Some(after) = rest
            .strip_prefix(b"../")
            .or_else(|| rest.strip_prefix(b"./"))
        {
            rest = after;
        } else if rest.starts_with(b"/./") {
            rest = &rest[2..];
        } else if rest == b"/." {
            out.push('/');
            return;
        } else if rest.starts_with(b"/../") {
            rest = &rest[3..];
            pop(out);
        } else if rest == b"/.." {
            pop(out);
            out.push('/');
            return;
        } else if rest == b"." || rest == b".." {
            return;
        } else {
            let first = usize::from(rest[0] == b'/');
            let end = rest[first..]
                .iter()
                .position(|&byte| byte == b'/')
                .map_or(rest.len(), |slash| first + slash);
            push_clean(out, &rest[..end]);
            rest = &rest[end..];
        }
    }
}

/// `reference` resolved against `base`, an absolute URL (the one the
/// document was fetched from).
pub fn resolve(base: &str, reference: &str) -> String {
    let base = base.trim_ascii().as_bytes();
    let reference = reference.trim_ascii().as_bytes();
    let [scheme, authority, path, query] = split(reference);
    let [base_scheme, base_authority, base_path, base_query] = split(base);
    let mut out = String::new();
    if scheme > 0 || authority > scheme {
        // An absolute URL, or a network-path reference ("//host/path").
        push_clean(&mut out, &base[..base_scheme * usize::from(scheme == 0)]);
        push_clean(&mut out, &reference[..authority]);
        push_path(&mut out, &reference[authority..path]);
    } else {
        push_clean(&mut out, &base[..base_authority]);
        if path == 0 {
            push_clean(&mut out, &base[base_authority..base_path]);
            if query == 0 {
                push_clean(&mut out, &base[base_path..base_query]);
            }
        } else if reference[0] == b'/' {
            push_path(&mut out, &reference[..path]);
        } else {
            let base_directory = &base[base_authority..base_path];
            let mut merged = alloc::vec::Vec::with_capacity(base_directory.len() + path + 1);
            match base_directory.iter().rposition(|&byte| byte == b'/') {
                Some(slash) => merged.extend_from_slice(&base_directory[..=slash]),
                None => merged.push(b'/'),
            }
            merged.extend_from_slice(&reference[..path]);
            push_path(&mut out, &merged);
        }
    }
    push_clean(&mut out, &reference[path..]);
    out
}

/// Whether `url` starts with a scheme (`https:`, `mailto:`).
pub fn is_absolute(url: &str) -> bool {
    split(url.as_bytes())[0] > 0
}

/// Whether `url` is absolute and http or https: what can be fetched.
pub fn is_web(url: &str) -> bool {
    let bytes = url.as_bytes();
    let [scheme, authority, ..] = split(bytes);
    let name = &bytes[..scheme];
    (name.eq_ignore_ascii_case(b"http:") || name.eq_ignore_ascii_case(b"https:"))
        && authority > scheme + 2
}

/// Whether `first` and `second` are absolute and on the same origin: the
/// same scheme, user, host and port, written alike (letters in any case).
/// What decides where a catalog's sign-in may go.
pub fn same_origin(first: &str, second: &str) -> bool {
    match (origin(first), origin(second)) {
        (Some(one), Some(other)) => one.eq_ignore_ascii_case(other),
        _ => false,
    }
}

/// An absolute URL's scheme and authority (`https://host:port`).
fn origin(url: &str) -> Option<&[u8]> {
    let bytes = url.as_bytes();
    let [scheme, authority, ..] = split(bytes);
    (scheme > 0 && authority > scheme + 2).then(|| &bytes[..authority])
}

/// The host of an absolute URL (without user, password or port), or "".
pub fn host(url: &str) -> &str {
    let bytes = url.as_bytes();
    let [scheme, authority, ..] = split(bytes);
    if authority < scheme + 2 {
        return "";
    }
    let mut start = scheme + 2;
    if let Some(at) = bytes[start..authority]
        .iter()
        .rposition(|&byte| byte == b'@')
    {
        start += at + 1;
    }
    let server = &bytes[start..authority];
    let end = if server.first() == Some(&b'[') {
        server
            .iter()
            .position(|&byte| byte == b']')
            .map_or(server.len(), |close| close + 1)
    } else {
        server
            .iter()
            .position(|&byte| byte == b':')
            .unwrap_or(server.len())
    };
    url.get(start..start + end).unwrap_or("")
}

/// Appends `text` percent-encoded as one query value: everything but the
/// unreserved characters (letters, digits, `-._~`) becomes `%XX` of its
/// UTF-8 bytes; a space is `%20`.
pub fn push_encoded(out: &mut String, text: &str) {
    for &byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            push_hex(out, byte);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "http://a/b/c/d;p?q";

    #[test]
    fn rfc_3986_normal_examples() {
        for (reference, expected) in [
            ("g:h", "g:h"),
            ("g", "http://a/b/c/g"),
            ("./g", "http://a/b/c/g"),
            ("g/", "http://a/b/c/g/"),
            ("/g", "http://a/g"),
            ("//g", "http://g"),
            ("?y", "http://a/b/c/d;p?y"),
            ("g?y", "http://a/b/c/g?y"),
            ("#s", "http://a/b/c/d;p?q#s"),
            ("g#s", "http://a/b/c/g#s"),
            ("g?y#s", "http://a/b/c/g?y#s"),
            (";x", "http://a/b/c/;x"),
            ("g;x", "http://a/b/c/g;x"),
            ("g;x?y#s", "http://a/b/c/g;x?y#s"),
            ("", "http://a/b/c/d;p?q"),
            (".", "http://a/b/c/"),
            ("./", "http://a/b/c/"),
            ("..", "http://a/b/"),
            ("../", "http://a/b/"),
            ("../g", "http://a/b/g"),
            ("../..", "http://a/"),
            ("../../", "http://a/"),
            ("../../g", "http://a/g"),
        ] {
            assert_eq!(resolve(BASE, reference), expected, "{reference}");
        }
    }

    #[test]
    fn rfc_3986_abnormal_examples() {
        for (reference, expected) in [
            ("../../../g", "http://a/g"),
            ("../../../../g", "http://a/g"),
            ("/./g", "http://a/g"),
            ("/../g", "http://a/g"),
            ("g.", "http://a/b/c/g."),
            (".g", "http://a/b/c/.g"),
            ("g..", "http://a/b/c/g.."),
            ("..g", "http://a/b/c/..g"),
            ("./../g", "http://a/b/g"),
            ("./g/.", "http://a/b/c/g/"),
            ("g/./h", "http://a/b/c/g/h"),
            ("g/../h", "http://a/b/c/h"),
            ("g;x=1/./y", "http://a/b/c/g;x=1/y"),
            ("g;x=1/../y", "http://a/b/c/y"),
            ("g?y/./x", "http://a/b/c/g?y/./x"),
            ("g?y/../x", "http://a/b/c/g?y/../x"),
            ("g#s/./x", "http://a/b/c/g#s/./x"),
            ("g#s/../x", "http://a/b/c/g#s/../x"),
            ("http:g", "http:g"),
        ] {
            assert_eq!(resolve(BASE, reference), expected, "{reference}");
        }
    }

    #[test]
    fn test_catalog_hrefs() {
        let base = "https://test.opds.io/2.0/navigation.json";
        assert_eq!(
            resolve(base, "home.json"),
            "https://test.opds.io/2.0/home.json"
        );
        assert_eq!(
            resolve(base, "/2.0/home.json"),
            "https://test.opds.io/2.0/home.json"
        );
        assert_eq!(
            resolve(base, "https://test.opds.io/2.0/404.json"),
            "https://test.opds.io/2.0/404.json"
        );
        assert_eq!(resolve("https://host", "a"), "https://host/a");
        assert_eq!(resolve("https://host", "?page=2"), "https://host?page=2");
    }

    #[test]
    fn what_a_uri_cannot_hold_is_encoded() {
        assert_eq!(
            resolve("https://host/books/", " Les Misérables.epub "),
            "https://host/books/Les%20Mis%C3%A9rables.epub"
        );
        assert_eq!(
            resolve("https://host/", "a b/../c\"d"),
            "https://host/c%22d"
        );
        assert_eq!(
            resolve("https://host/", "x%20y"),
            "https://host/x%20y",
            "kept as encoded"
        );
    }

    #[test]
    fn web_urls_and_hosts() {
        assert!(is_web("https://test.opds.io/2.0/home.json"));
        assert!(is_web("HTTP://host"));
        assert!(!is_web("ftp://host/a"));
        assert!(!is_web("https://"));
        assert!(!is_web("home.json"));
        assert_eq!(
            host("https://user:pw@test.opds.io:8080/2.0"),
            "test.opds.io"
        );
        assert_eq!(host("http://[::1]:80/a"), "[::1]");
        assert_eq!(host("home.json"), "");
    }

    /// A sign-in goes only where its catalog is: the same scheme, host and
    /// port, never another host, a sub-domain, or plain http.
    #[test]
    fn origins() {
        let catalog = "https://books.test/opds/root.json";
        assert!(same_origin(catalog, "https://books.test/covers/1.jpg?x=1"));
        assert!(same_origin(catalog, "HTTPS://Books.Test"));
        assert!(same_origin(catalog, "https://books.test#top"));
        assert!(!same_origin(catalog, "http://books.test/opds/root.json"));
        assert!(!same_origin(catalog, "https://books.test:8443/opds"));
        assert!(!same_origin(catalog, "https://books.test.evil/opds"));
        assert!(!same_origin(catalog, "https://cdn.books.test/1.jpg"));
        assert!(!same_origin(catalog, "https://api.metadata.dev/books"));
        assert!(!same_origin(catalog, "https://user@books.test/opds"));
        assert!(!same_origin(catalog, "/opds/root.json"));
        assert!(!same_origin("https://", "https://"));
    }

    #[test]
    fn a_query_value_is_encoded() {
        let mut out = String::from("?title=");
        push_encoded(&mut out, "Jules Verne & co/caf\u{e9}-1.0_~");
        assert_eq!(out, "?title=Jules%20Verne%20%26%20co%2Fcaf%C3%A9-1.0_~");
    }
}
