//! Personal messages (ERC-4527 data type 3, EIP-191 version 0x45, MetaMask's
//! `personal_sign`): the signed hash is
//! `keccak256("\x19Ethereum Signed Message:\n" || decimal length || message)`.
//!
//! Bunker signs a message only if it can show it as text:
//!
//! - valid UTF-8, at most [`MAX_MESSAGE_BYTES`], not empty, and printable by
//!   [`crate::text::check_printable`] (no hex view, no blind signing);
//! - not exactly 32 bytes, and not text that is a 32-byte value in hex: a
//!   hash presented as a message;
//! - not a 0x19-prefixed blob, a transaction (an RLP list, or a typed
//!   transaction byte followed by one), or hex text of any of those.

use crate::error::{BunkerError, Result};
use crate::keys::keccak256;

/// Longest message accepted, in bytes.
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024;

/// The prominent notice for every message review.
pub const NOTICE: &str = "Message signature. Signing this can authorize a login or an off-chain action, such as an \
                          order or a permission, wherever this signature is accepted. Sign only a message you expect \
                          and understand.";

fn refuse(why: impl std::fmt::Display) -> BunkerError {
    BunkerError::cannot_display(format!("Bunker won't sign this message: {why}."))
}

/// Whether `b` is a transaction or a signed-data envelope in disguise.
fn looks_signed(b: &[u8]) -> Option<&'static str> {
    if b.first() == Some(&0x19) {
        return Some("it starts with 0x19, the prefix of signed data (EIP-191)");
    }
    if b.len() == 32 {
        return Some(
            "it is a 32-byte value, which could be the hash of a transaction or of other data",
        );
    }
    if crate::rlp::decode(b).is_ok_and(|i| matches!(i, crate::rlp::Item::List(_))) {
        return Some("it is RLP-encoded like a transaction");
    }
    if matches!(b.first(), Some(0x01..=0x04))
        && crate::rlp::decode(&b[1..]).is_ok_and(|i| matches!(i, crate::rlp::Item::List(_)))
    {
        return Some("it is encoded like a typed transaction");
    }
    None
}

/// The message as text, or why it is refused.
pub fn check(msg: &[u8]) -> Result<String> {
    if msg.is_empty() {
        return Err(refuse("it is empty"));
    }
    if msg.len() > MAX_MESSAGE_BYTES {
        return Err(refuse(format_args!(
            "it is {} bytes, more than the {MAX_MESSAGE_BYTES} Bunker shows",
            msg.len()
        )));
    }
    if let Some(why) = looks_signed(msg) {
        return Err(refuse(why));
    }
    let text = std::str::from_utf8(msg).map_err(|_| refuse("it is not text (not valid UTF-8)"))?;
    crate::text::check_printable(text)
        .map_err(|e| refuse(format_args!("it cannot be shown as text: {e}")))?;
    if text.trim().is_empty() {
        return Err(refuse("it is only blank space"));
    }
    // Hex text standing for bytes: a hash or a transaction written out.
    let t = text.trim();
    let h = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    if !h.is_empty() && h.len() % 2 == 0 && h.bytes().all(|c| c.is_ascii_hexdigit()) {
        let bytes: Vec<u8> = (0..h.len() / 2)
            .filter_map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok())
            .collect();
        if let Some(why) = looks_signed(&bytes) {
            return Err(refuse(format_args!("it is hex text, and as bytes {why}")));
        }
    }
    Ok(text.to_string())
}

/// The EIP-191 personal-message hash that is signed.
pub fn signing_hash(msg: &[u8]) -> [u8; 32] {
    let mut pre = format!("\x19Ethereum Signed Message:\n{}", msg.len()).into_bytes();
    pre.extend_from_slice(msg);
    keccak256(&pre)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn hash() {
        // eth_account: encode_defunct(text="hello") then _hash_eip191_message;
        // also ethers hashMessage("hello").
        assert_eq!(
            h(&signing_hash(b"hello")),
            "50b2c43fd39106bafbba0da34fc430e1f91e3c96ea2acee2bc34119f92b37750"
        );
    }

    #[test]
    fn shown_and_refused() {
        assert_eq!(
            check(b"Sign in to example.com\n\nNonce: 42").unwrap(),
            "Sign in to example.com\n\nNonce: 42"
        );
        assert!(check("Grüße 😀".as_bytes()).is_ok());
        assert!(check(b"0xdeadbeef").is_ok()); // short hex text is just text
        for (m, want) in [
            (vec![], "empty"),
            (vec![b'a'; MAX_MESSAGE_BYTES + 1], "more than"),
            (vec![0x42; 32], "32-byte"),
            (b"\x19Ethereum Signed Message:\n5hello".to_vec(), "0x19"),
            (vec![0xff, 0xfe], "not text"),
            (b"a\x00b".to_vec(), "control"),
            ("pay \u{202e}0001".as_bytes().to_vec(), "direction"),
            (b"   \n ".to_vec(), "blank"),
            (format!("0x{}", "ab".repeat(32)).into_bytes(), "32-byte"),
            ("ab".repeat(32).into_bytes(), "32-byte"),
            (b"0x1901aabb".to_vec(), "0x19"),
            (b"0xc701808080808080".to_vec(), "RLP"),
            (b"0x02c3010203".to_vec(), "typed transaction"),
            (vec![0x02, 0xc3, 0x01, 0x02, 0x03], "typed transaction"),
            (vec![0xc3, 0x61, 0x62, 0x63], "RLP"),
        ] {
            let e = check(&m).unwrap_err();
            assert!(matches!(e, BunkerError::CannotDisplay { .. }));
            assert!(e.message().contains(want), "{m:?}: {e}");
        }
    }
}
