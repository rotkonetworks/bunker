//! RLP encoding, enough for a legacy transaction.

pub fn bytes(b: &[u8]) -> Vec<u8> {
    if b.len() == 1 && b[0] < 0x80 {
        return b.to_vec();
    }
    let mut out = head(0x80, b.len());
    out.extend_from_slice(b);
    out
}

/// An integer: big-endian with no leading zeros, zero as the empty string.
pub fn uint(be: &[u8]) -> Vec<u8> {
    let start = be.iter().position(|b| *b != 0).unwrap_or(be.len());
    bytes(&be[start..])
}

pub fn list(items: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = items.concat();
    let mut out = head(0xc0, body.len());
    out.extend(body);
    out
}

fn head(base: u8, len: usize) -> Vec<u8> {
    if len < 56 {
        return vec![base + len as u8];
    }
    let be = len.to_be_bytes();
    let start = be.iter().position(|b| *b != 0).unwrap();
    let mut out = vec![base + 55 + (be.len() - start) as u8];
    out.extend_from_slice(&be[start..]);
    out
}
