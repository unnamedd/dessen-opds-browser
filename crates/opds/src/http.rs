//! Signing in to a catalog over HTTP: the `Authorization` header a saved
//! user name and password make (Basic, RFC 7617), and what a refused
//! request means.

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

/// The `Authorization` header's value that signs in as `username` with
/// `password`: `Basic <base64 of username:password>`.
pub fn authorization(username: &str, password: &str) -> String {
    let mut line = String::from("Basic ");
    let mut pair = String::with_capacity(username.len() + 1 + password.len());
    pair.push_str(username);
    pair.push(':');
    pair.push_str(password);
    push_base64(&mut line, pair.as_bytes());
    line
}

/// What a feed request accepts, its `Accept` header's value: Calibre, for
/// one, serves OPDS 2 only to a request that asks for it.
pub const FEED_ACCEPT: &str = "application/opds+json";
/// What a request for a publication's own document accepts.
pub const PUB_ACCEPT: &str = "application/opds-publication+json,application/opds+json";

/// What a failed request means, from the device's `failure` code: a
/// refusal (`code::DENIED`, a 401 or a 403, which the device does not tell
/// apart) wants a sign-in, and when one was `sent`, it was the wrong one.
/// Anything else is what the code says.
pub fn failed(failure: i32, sent: bool) -> Error {
    match failure {
        code::DENIED if sent => Error::WrongSignIn,
        code::DENIED => Error::NeedsSignIn,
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
            "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
        );
        assert_eq!(authorization("ann", ""), "Basic YW5uOg==");
        assert_eq!(authorization("ann", "a:\u{e9}"), "Basic YW5uOmE6w6k=");
    }

    /// A refusal (a 401 or a 403) wants a sign-in, or another one when
    /// one was sent; anything else is the code's.
    #[test]
    fn what_a_failure_means() {
        assert_eq!(failed(code::DENIED, true), Error::WrongSignIn);
        assert_eq!(failed(code::DENIED, false), Error::NeedsSignIn);
        assert_eq!(failed(code::IO, true), Error::Network);
        assert_eq!(failed(code::TOO_BIG, true), Error::TooLarge);
        assert_eq!(failed(code::CANCELLED, true), Error::Cancelled);
    }
}
