//! Signing in to a catalog over HTTP: the `Authorization` header a saved
//! user name and password make (Basic, RFC 7617), and what a refused
//! answer means.

use alloc::string::String;

use crate::{Error, code};

/// The base64 alphabet (RFC 4648, with `+` and `/`).
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Appends `bytes` in base64, padded with `=`.
pub fn push_base64(out: &mut String, bytes: &[u8]) {
    for group in bytes.chunks(3) {
        let mut word = 0;
        for (at, &byte) in group.iter().enumerate() {
            word |= u32::from(byte) << (16 - 8 * at);
        }
        for at in 0..4 {
            let shown = at <= group.len();
            let index = (word >> (18 - 6 * at)) & 63;
            out.push(if shown {
                char::from(ALPHABET[index as usize])
            } else {
                '='
            });
        }
    }
}

/// The request line that signs in as `username` with `password`:
/// `Authorization: Basic <base64 of username:password>`.
pub fn authorization(username: &str, password: &str) -> String {
    let mut line = String::from("Authorization: Basic ");
    let mut pair = String::with_capacity(username.len() + 1 + password.len());
    pair.push_str(username);
    pair.push(':');
    pair.push_str(password);
    push_base64(&mut line, pair.as_bytes());
    line
}

/// What a feed request accepts: Calibre, for one, serves OPDS 2 only to
/// a request that asks for it.
pub const FEED_ACCEPT: &str = "Accept: application/opds+json";
/// What a request for a publication's own document accepts.
pub const PUB_ACCEPT: &str = "Accept: application/opds-publication+json,application/opds+json";

/// What a failed request means, from the device's `failure` code and the
/// head it kept of the answer (`"<status>\r\n"`, then its headers). A
/// refusal (a 401 or a 403, `code::DENIED`): a 403 is refused whoever asks;
/// else the server wants a sign-in, and when one was `sent`, it was the
/// wrong one. A 400 to a signed request asks for a sign-in other than
/// Basic. Anything else is what the code says.
pub fn failed(head: &[u8], failure: i32, sent: bool) -> Error {
    match failure {
        code::DENIED if head.starts_with(b"403") => Error::Refused,
        code::DENIED if sent => Error::WrongSignIn,
        code::DENIED => Error::NeedsSignIn,
        code::IO if sent && head.starts_with(b"400") => Error::SignInUnsupported,
        _ => Error::from_fetch(failure),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base64(bytes: &[u8]) -> String {
        let mut out = String::new();
        push_base64(&mut out, bytes);
        out
    }

    /// RFC 4648's test vectors.
    #[test]
    fn base64_as_the_rfc_has_it() {
        let vectors = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, encoded) in vectors {
            assert_eq!(base64(plain.as_bytes()), encoded, "{plain}");
        }
        assert_eq!(base64(&[0xFB, 0xFF, 0xBF]), "+/+/");
    }

    /// RFC 7617's example, and a password with a colon and non-ASCII.
    #[test]
    fn basic_sign_in() {
        assert_eq!(
            authorization("Aladdin", "open sesame"),
            "Authorization: Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
        );
        assert_eq!(authorization("ann", ""), "Authorization: Basic YW5uOg==");
        assert_eq!(
            authorization("ann", "a:\u{e9}"),
            "Authorization: Basic YW5uOmE6w6k="
        );
    }

    fn refused(head: &[u8], sent: bool) -> Error {
        failed(head, code::DENIED, sent)
    }

    #[test]
    fn what_a_refusal_means() {
        assert_eq!(refused(b"403\r\n", true), Error::Refused);
        assert_eq!(refused(b"403\r\n", false), Error::Refused);
        assert_eq!(
            refused(b"401\r\nwww-authenticate: Basic\r\n", true),
            Error::WrongSignIn
        );
        assert_eq!(refused(b"401\r\n", false), Error::NeedsSignIn);
        // No head kept: a sign-in is still what the server wants.
        assert_eq!(refused(b"", false), Error::NeedsSignIn);
        assert_eq!(refused(b"", true), Error::WrongSignIn);
    }

    /// A 400 to a signed request: a sign-in the app cannot make (Calibre
    /// set to Digest). Unsigned, or any other failure, is the code's.
    #[test]
    fn what_a_failure_means() {
        let digest = b"400\r\nwww-authenticate: Digest realm=\"calibre\"\r\n";
        assert_eq!(failed(digest, code::IO, true), Error::SignInUnsupported);
        assert_eq!(failed(digest, code::IO, false), Error::Network);
        assert_eq!(failed(b"404\r\n", code::IO, true), Error::Network);
        assert_eq!(failed(b"", code::TOO_BIG, true), Error::TooLarge);
        assert_eq!(failed(b"400\r\n", code::CANCELLED, true), Error::Cancelled);
    }
}
