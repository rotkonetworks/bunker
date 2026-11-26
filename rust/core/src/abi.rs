//! Strict Solidity ABI decoding of call arguments.
//!
//! Supported: `address`, `uintN`, `bool`, `bytesN`, dynamic `bytes`, tuples,
//! dynamic arrays `T[]` and fixed arrays `T[N]` of those (static or dynamic). Decoding is strict: every word must be
//! in range (zero high bytes for addresses and narrow uints, 0/1 for bool, zero
//! padding for bytes) and the input must be exactly the canonical encoding of
//! the decoded values, checked by re-encoding and comparing. That rules out
//! trailing bytes, overlapping or out-of-order offsets and dirty padding.
//! While decoding, every word and byte read is charged against the input
//! length (a canonical encoding reads each byte exactly once), so offsets that
//! point many values at the same bytes are refused before they can blow up.

use crate::error::{BunkerError, Result};
use crate::uint::U256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbiType {
    Address,
    /// Bit width, a multiple of 8 in 8..=256.
    Uint(u16),
    Bool,
    /// Byte width 1..=32.
    FixedBytes(u8),
    Bytes,
    Tuple(Vec<AbiType>),
    /// Dynamic array `T[]`.
    Array(Box<AbiType>),
    /// Fixed array `T[N]`, N >= 1.
    FixedArray(Box<AbiType>, usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbiValue {
    Address([u8; 20]),
    Uint(U256),
    Bool(bool),
    FixedBytes(Vec<u8>),
    Bytes(Vec<u8>),
    Tuple(Vec<AbiValue>),
    /// Elements of a dynamic array (encoded with a length word).
    Array(Vec<AbiValue>),
    /// Elements of a fixed array (encoded like a tuple).
    FixedArray(Vec<AbiValue>),
}

/// Deepest nesting of tuples and arrays accepted. The read budget bounds the
/// work; this bounds the recursion.
pub const MAX_DEPTH: usize = 12;

fn err(m: &str) -> BunkerError {
    BunkerError::cannot_display(format!(
        "Contract call arguments are not in the expected form: {m}."
    ))
}

impl AbiType {
    fn is_dynamic(&self) -> bool {
        match self {
            AbiType::Bytes | AbiType::Array(_) => true,
            AbiType::Tuple(ts) => ts.iter().any(|t| t.is_dynamic()),
            AbiType::FixedArray(t, _) => t.is_dynamic(),
            _ => false,
        }
    }

    /// Levels of tuple/array nesting (0 for an elementary type).
    pub fn nesting(&self) -> usize {
        match self {
            AbiType::Tuple(ts) => 1 + ts.iter().map(AbiType::nesting).max().unwrap_or(0),
            AbiType::Array(t) | AbiType::FixedArray(t, _) => 1 + t.nesting(),
            _ => 0,
        }
    }

    /// Size of the head slot this type occupies inside its parent.
    fn head_size(&self) -> usize {
        if self.is_dynamic() {
            return 32;
        }
        match self {
            AbiType::Tuple(ts) => ts.iter().map(|t| t.head_size()).sum(),
            AbiType::FixedArray(t, n) => t.head_size().saturating_mul(*n),
            _ => 32,
        }
    }
}

struct Dec<'a> {
    data: &'a [u8],
    /// Bytes still allowed to be read; starts at `data.len()`.
    budget: usize,
}

impl<'a> Dec<'a> {
    fn charge(&mut self, n: usize) -> Result<()> {
        self.budget = self
            .budget
            .checked_sub(n)
            .ok_or_else(|| err("not the canonical encoding"))?;
        Ok(())
    }

    fn word(&mut self, at: usize) -> Result<&'a [u8; 32]> {
        self.charge(32)?;
        let end = at.checked_add(32).ok_or_else(|| err("offset overflow"))?;
        self.data
            .get(at..end)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| err("data too short"))
    }
}

fn small(w: &[u8; 32], max: usize) -> Result<usize> {
    if w[..24].iter().any(|&b| b != 0) {
        return Err(err("offset or length too large"));
    }
    let v = u64::from_be_bytes(w[24..].try_into().map_err(|_| err("word"))?);
    if v > max as u64 {
        return Err(err("offset or length out of range"));
    }
    Ok(v as usize)
}

/// Decode the arguments of `types` from `data` (calldata without selector).
pub fn decode(types: &[AbiType], data: &[u8]) -> Result<Vec<AbiValue>> {
    let mut d = Dec {
        data,
        budget: data.len(),
    };
    let values = decode_seq(&mut d, types.iter(), 0, 0)?;
    if encode(&values) != data {
        return Err(err("not the canonical encoding"));
    }
    Ok(values)
}

fn decode_seq<'t>(
    d: &mut Dec,
    types: impl Iterator<Item = &'t AbiType>,
    base: usize,
    depth: usize,
) -> Result<Vec<AbiValue>> {
    if depth > MAX_DEPTH {
        return Err(err("nested too deep"));
    }
    let mut out = Vec::new();
    let mut head = base;
    for t in types {
        if t.is_dynamic() {
            let off = small(d.word(head)?, d.data.len())?;
            let at = base
                .checked_add(off)
                .ok_or_else(|| err("offset overflow"))?;
            out.push(decode_one(d, t, at, depth)?);
            head += 32;
        } else {
            out.push(decode_one(d, t, head, depth)?);
            head = head
                .checked_add(t.head_size())
                .ok_or_else(|| err("offset overflow"))?;
        }
    }
    Ok(out)
}

fn decode_one(d: &mut Dec, t: &AbiType, at: usize, depth: usize) -> Result<AbiValue> {
    match t {
        AbiType::Address => {
            let w = d.word(at)?;
            if w[..12].iter().any(|&b| b != 0) {
                return Err(err("address with non-zero high bytes"));
            }
            let mut a = [0u8; 20];
            a.copy_from_slice(&w[12..]);
            Ok(AbiValue::Address(a))
        }
        AbiType::Uint(bits) => {
            if *bits == 0 || bits % 8 != 0 || *bits > 256 {
                return Err(err("bad integer width"));
            }
            let w = d.word(at)?;
            let pad = 32 - (*bits as usize / 8);
            if w[..pad].iter().any(|&b| b != 0) {
                return Err(err("integer out of range"));
            }
            Ok(AbiValue::Uint(
                U256::from_be_slice(w).ok_or_else(|| err("int"))?,
            ))
        }
        AbiType::Bool => {
            let w = d.word(at)?;
            if w[..31].iter().any(|&b| b != 0) || w[31] > 1 {
                return Err(err("bool is not 0 or 1"));
            }
            Ok(AbiValue::Bool(w[31] == 1))
        }
        AbiType::FixedBytes(n) => {
            let n = *n as usize;
            if n == 0 || n > 32 {
                return Err(err("bad bytes width"));
            }
            let w = d.word(at)?;
            if w[n..].iter().any(|&b| b != 0) {
                return Err(err("dirty padding"));
            }
            Ok(AbiValue::FixedBytes(w[..n].to_vec()))
        }
        AbiType::Bytes => {
            let len = small(d.word(at)?, d.data.len())?;
            d.charge(len)?;
            let start = at + 32;
            let body = d
                .data
                .get(
                    start
                        ..start
                            .checked_add(len)
                            .ok_or_else(|| err("length overflow"))?,
                )
                .ok_or_else(|| err("bytes run past the end"))?;
            Ok(AbiValue::Bytes(body.to_vec()))
        }
        AbiType::Tuple(ts) => Ok(AbiValue::Tuple(decode_seq(d, ts.iter(), at, depth + 1)?)),
        AbiType::Array(t) => {
            // Every element takes at least one word, so the length is bounded
            // by the input size before anything is allocated.
            let n = small(d.word(at)?, d.data.len() / 32)?;
            let base = at.checked_add(32).ok_or_else(|| err("offset overflow"))?;
            Ok(AbiValue::Array(decode_seq(
                d,
                std::iter::repeat_n(&**t, n),
                base,
                depth + 1,
            )?))
        }
        AbiType::FixedArray(t, n) => {
            if *n == 0 || *n > d.data.len() / 32 + 1 {
                return Err(err("bad fixed array length"));
            }
            Ok(AbiValue::FixedArray(decode_seq(
                d,
                std::iter::repeat_n(&**t, *n),
                at,
                depth + 1,
            )?))
        }
    }
}

fn is_dynamic_value(v: &AbiValue) -> bool {
    match v {
        AbiValue::Bytes(_) | AbiValue::Array(_) => true,
        AbiValue::Tuple(vs) | AbiValue::FixedArray(vs) => vs.iter().any(is_dynamic_value),
        _ => false,
    }
}

/// Canonical encoding of a tuple of values (no selector).
pub fn encode(values: &[AbiValue]) -> Vec<u8> {
    let mut head = Vec::new();
    let mut tail = Vec::new();
    let head_len: usize = values
        .iter()
        .map(|v| {
            if is_dynamic_value(v) {
                32
            } else {
                encode_static(v).len()
            }
        })
        .sum();
    for v in values {
        if is_dynamic_value(v) {
            let off = head_len + tail.len();
            head.extend(U256::from_u64(off as u64).to_be_bytes());
            tail.extend(encode_dynamic(v));
        } else {
            head.extend(encode_static(v));
        }
    }
    head.extend(tail);
    head
}

fn encode_static(v: &AbiValue) -> Vec<u8> {
    let mut w = [0u8; 32];
    match v {
        AbiValue::Address(a) => w[12..].copy_from_slice(a),
        AbiValue::Uint(u) => w = u.to_be_bytes(),
        AbiValue::Bool(b) => w[31] = *b as u8,
        AbiValue::FixedBytes(b) => w[..b.len().min(32)].copy_from_slice(&b[..b.len().min(32)]),
        AbiValue::Tuple(vs) | AbiValue::FixedArray(vs) => return encode(vs),
        AbiValue::Bytes(_) | AbiValue::Array(_) => return encode_dynamic(v),
    }
    w.to_vec()
}

fn encode_dynamic(v: &AbiValue) -> Vec<u8> {
    match v {
        AbiValue::Bytes(b) => {
            let mut out = U256::from_u64(b.len() as u64).to_be_bytes().to_vec();
            out.extend_from_slice(b);
            out.resize(32 + b.len().div_ceil(32) * 32, 0);
            out
        }
        AbiValue::Array(vs) => {
            let mut out = U256::from_u64(vs.len() as u64).to_be_bytes().to_vec();
            out.extend(encode(vs));
            out
        }
        AbiValue::Tuple(vs) | AbiValue::FixedArray(vs) => encode(vs),
        other => encode_static(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(hex: &str) -> Vec<u8> {
        let mut v = vec![0u8; 32];
        let b: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        v[32 - b.len()..].copy_from_slice(&b);
        v
    }

    #[test]
    fn static_args() {
        let mut d = w("aa");
        d.extend(w("0100"));
        let v = decode(&[AbiType::Address, AbiType::Uint(256)], &d).unwrap();
        assert_eq!(v[1], AbiValue::Uint(U256::from_u64(256)));
        // trailing word
        let mut t = d.clone();
        t.extend(w("00"));
        assert!(decode(&[AbiType::Address, AbiType::Uint(256)], &t).is_err());
        // dirty address
        let mut dirty = d.clone();
        dirty[0] = 1;
        assert!(decode(&[AbiType::Address, AbiType::Uint(256)], &dirty).is_err());
        // bool 2
        assert!(decode(&[AbiType::Bool], &w("02")).is_err());
        // uint8 overflow
        assert!(decode(&[AbiType::Uint(8)], &w("0100")).is_err());
    }

    #[test]
    fn dynamic_args() {
        let vals = vec![
            AbiValue::Uint(U256::from_u64(7)),
            AbiValue::Tuple(vec![
                AbiValue::Address([1; 20]),
                AbiValue::Bytes(vec![9; 33]),
            ]),
            AbiValue::FixedBytes(vec![0xab; 32]),
        ];
        let types = [
            AbiType::Uint(256),
            AbiType::Tuple(vec![AbiType::Address, AbiType::Bytes]),
            AbiType::FixedBytes(32),
        ];
        let enc = encode(&vals);
        assert_eq!(decode(&types, &enc).unwrap(), vals);
        // offset pointing past the end
        let mut bad = enc.clone();
        bad[63] = 0xff;
        assert!(decode(&types, &bad).is_err());
        // dirty padding after bytes
        let mut bad = enc.clone();
        let last = bad.len() - 1;
        bad[last] = 1;
        assert!(decode(&types, &bad).is_err());
    }

    #[test]
    fn arrays() {
        let vals = vec![
            AbiValue::Array(vec![AbiValue::Address([1; 20]), AbiValue::Address([2; 20])]),
            AbiValue::Array(vec![]),
            AbiValue::FixedArray(vec![
                AbiValue::Uint(U256::from_u64(5)),
                AbiValue::Uint(U256::from_u64(6)),
            ]),
            AbiValue::Array(vec![AbiValue::Tuple(vec![
                AbiValue::Uint(U256::from_u64(1)),
                AbiValue::Bytes(vec![7; 3]),
            ])]),
        ];
        let types = [
            AbiType::Array(Box::new(AbiType::Address)),
            AbiType::Array(Box::new(AbiType::Uint(256))),
            AbiType::FixedArray(Box::new(AbiType::Uint(256)), 2),
            AbiType::Array(Box::new(AbiType::Tuple(vec![
                AbiType::Uint(256),
                AbiType::Bytes,
            ]))),
        ];
        let enc = encode(&vals);
        assert_eq!(decode(&types, &enc).unwrap(), vals);
        // Same bytes from Foundry: cast abi-encode "f(address[],uint256[])" "[0x01..,0x02..]" "[]"
        let two = [
            AbiType::Array(Box::new(AbiType::Address)),
            AbiType::Array(Box::new(AbiType::Uint(256))),
        ];
        let mut want = w("40");
        want.extend(w("a0"));
        want.extend(w("02"));
        want.extend(w(&"01".repeat(20)));
        want.extend(w(&"02".repeat(20)));
        want.extend(w("00"));
        assert_eq!(encode(&vals[..2]), want);
        assert_eq!(decode(&two, &want).unwrap(), vals[..2].to_vec());
        // A length far beyond the data is refused before allocating.
        let mut bomb = w("20");
        bomb.extend(w("ffffffff"));
        assert!(decode(&[AbiType::Array(Box::new(AbiType::Uint(256)))], &bomb).is_err());
    }

    #[test]
    fn shared_offsets_are_refused_early() {
        // bytes[] whose 64 element offsets all point at one 2 KiB body: the
        // read budget stops it long before 64 copies are made.
        let n = 64usize;
        let mut d = w("20");
        d.extend(w(&format!("{n:x}")));
        for _ in 0..n {
            d.extend(w(&format!("{:x}", n * 32)));
        }
        d.extend(w(&format!("{:x}", 2048)));
        d.extend(vec![0u8; 2048]);
        let t = [AbiType::Array(Box::new(AbiType::Bytes))];
        assert!(decode(&t, &d).unwrap_err().message().contains("canonical"));
    }

    #[test]
    fn nesting_limit() {
        let mut t = AbiType::Uint(256);
        let mut v = AbiValue::Uint(U256::from_u64(1));
        for _ in 0..MAX_DEPTH {
            t = AbiType::Array(Box::new(t));
            v = AbiValue::Array(vec![v]);
        }
        assert_eq!(t.nesting(), MAX_DEPTH);
        let enc = encode(std::slice::from_ref(&v));
        assert_eq!(
            decode(std::slice::from_ref(&t), &enc).unwrap(),
            vec![v.clone()]
        );
        let t = AbiType::Array(Box::new(t));
        let enc = encode(&[AbiValue::Array(vec![v])]);
        assert!(decode(&[t], &enc)
            .unwrap_err()
            .message()
            .contains("too deep"));
    }
}
