//! Strict, canonical RLP decoding. Anything that is not the unique minimal
//! encoding is refused, so the bytes that are hashed and signed are exactly
//! the bytes that were decoded and shown.

use crate::error::{BignerError, Result};
use crate::uint::U256;

/// Largest transaction payload accepted (calldata included).
pub const MAX_TX_BYTES: usize = 64 * 1024;
/// Deepest list nesting accepted (transactions need 3 with an access list).
const MAX_DEPTH: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item<'a> {
    Bytes(&'a [u8]),
    List(Vec<Item<'a>>),
}

fn err(m: &str) -> BignerError {
    BignerError::malformed(format!("Transaction encoding is invalid: {m}."))
}

/// Decode exactly one item spanning all of `input`.
pub fn decode(input: &[u8]) -> Result<Item<'_>> {
    if input.len() > MAX_TX_BYTES {
        return Err(err("too large"));
    }
    let (item, used) = decode_at(input, 0)?;
    if used != input.len() {
        return Err(err("trailing bytes"));
    }
    Ok(item)
}

fn read_len(input: &[u8], len_of_len: usize) -> Result<usize> {
    if len_of_len == 0 || len_of_len > 4 || input.len() < len_of_len {
        return Err(err("bad length"));
    }
    if input[0] == 0 {
        return Err(err("length with leading zero"));
    }
    let mut n: usize = 0;
    for &b in &input[..len_of_len] {
        n = (n << 8) | b as usize;
    }
    if n <= 55 {
        return Err(err("non-minimal length"));
    }
    Ok(n)
}

/// Returns the item and the number of bytes it occupies.
fn decode_at(input: &[u8], depth: usize) -> Result<(Item<'_>, usize)> {
    let first = *input.first().ok_or_else(|| err("unexpected end"))?;
    match first {
        0x00..=0x7f => Ok((Item::Bytes(&input[..1]), 1)),
        0x80..=0xb7 => {
            let len = (first - 0x80) as usize;
            let body = input.get(1..1 + len).ok_or_else(|| err("unexpected end"))?;
            if len == 1 && body[0] < 0x80 {
                return Err(err("non-minimal single byte"));
            }
            Ok((Item::Bytes(body), 1 + len))
        }
        0xb8..=0xbf => {
            let lol = (first - 0xb7) as usize;
            let len = read_len(&input[1..], lol)?;
            let start = 1 + lol;
            let body = input
                .get(start..start.checked_add(len).ok_or_else(|| err("bad length"))?)
                .ok_or_else(|| err("unexpected end"))?;
            Ok((Item::Bytes(body), start + len))
        }
        0xc0..=0xff => {
            if depth >= MAX_DEPTH {
                return Err(err("nested too deep"));
            }
            let (start, len) = if first <= 0xf7 {
                (1, (first - 0xc0) as usize)
            } else {
                let lol = (first - 0xf7) as usize;
                (1 + lol, read_len(&input[1..], lol)?)
            };
            let body = input
                .get(start..start.checked_add(len).ok_or_else(|| err("bad length"))?)
                .ok_or_else(|| err("unexpected end"))?;
            let mut items = Vec::new();
            let mut pos = 0;
            while pos < body.len() {
                let (it, used) = decode_at(&body[pos..], depth + 1)?;
                items.push(it);
                pos += used;
            }
            Ok((Item::List(items), start + len))
        }
    }
}

impl<'a> Item<'a> {
    pub fn as_list(&self) -> Result<&[Item<'a>]> {
        match self {
            Item::List(l) => Ok(l),
            Item::Bytes(_) => Err(err("expected a list")),
        }
    }

    pub fn as_bytes(&self) -> Result<&'a [u8]> {
        match self {
            Item::Bytes(b) => Ok(b),
            Item::List(_) => Err(err("expected a byte string")),
        }
    }

    /// A canonical unsigned integer: no leading zero bytes, at most 32 bytes.
    pub fn as_u256(&self) -> Result<U256> {
        let b = self.as_bytes()?;
        if b.first() == Some(&0) {
            return Err(err("integer with leading zero"));
        }
        U256::from_be_slice(b).ok_or_else(|| err("integer too large"))
    }

    pub fn as_u64(&self) -> Result<u64> {
        let b = self.as_bytes()?;
        if b.first() == Some(&0) {
            return Err(err("integer with leading zero"));
        }
        if b.len() > 8 {
            return Err(err("integer too large"));
        }
        Ok(b.iter().fold(0u64, |acc, &x| (acc << 8) | x as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_only() {
        assert_eq!(decode(&[0x05]).unwrap(), Item::Bytes(&[5]));
        assert!(decode(&[0x81, 0x05]).is_err()); // must be 0x05
        assert_eq!(decode(&[0x81, 0x80]).unwrap(), Item::Bytes(&[0x80]));
        assert!(decode(&[0xb8, 0x01, 0xaa]).is_err()); // short string in long form
        assert!(decode(&[0x80, 0x00]).is_err()); // trailing
        assert!(decode(&[0xc2, 0x80]).is_err()); // truncated
        assert_eq!(decode(&[0xc0]).unwrap(), Item::List(vec![]));
        assert!(Item::Bytes(&[0, 1]).as_u64().is_err());
        assert!(decode(&[0xc1, 0xc1, 0xc1, 0xc1, 0xc0]).is_err()); // too deep
    }
}
