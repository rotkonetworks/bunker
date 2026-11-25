//! Strict Solidity ABI decoding of call arguments.
//!
//! Supported: `address`, `uintN`, `bool`, `bytesN`, dynamic `bytes`, and
//! tuples of those (static or dynamic). Decoding is strict: every word must be
//! in range (zero high bytes for addresses and narrow uints, 0/1 for bool, zero
//! padding for bytes) and the input must be exactly the canonical encoding of
//! the decoded values, checked by re-encoding and comparing. That rules out
//! trailing bytes, overlapping or out-of-order offsets and dirty padding.

use crate::error::{BignerError, Result};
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbiValue {
    Address([u8; 20]),
    Uint(U256),
    Bool(bool),
    FixedBytes(Vec<u8>),
    Bytes(Vec<u8>),
    Tuple(Vec<AbiValue>),
}

const MAX_DEPTH: usize = 4;

fn err(m: &str) -> BignerError {
    BignerError::cannot_display(format!("Contract call arguments are not in the expected form: {m}."))
}

impl AbiType {
    fn is_dynamic(&self) -> bool {
        match self {
            AbiType::Bytes => true,
            AbiType::Tuple(ts) => ts.iter().any(|t| t.is_dynamic()),
            _ => false,
        }
    }

    /// Size of the head slot this type occupies inside its parent.
    fn head_size(&self) -> usize {
        match self {
            AbiType::Tuple(ts) if !self.is_dynamic() => ts.iter().map(|t| t.head_size()).sum(),
            _ => 32,
        }
    }
}

fn word(data: &[u8], at: usize) -> Result<&[u8; 32]> {
    let end = at.checked_add(32).ok_or_else(|| err("offset overflow"))?;
    data.get(at..end)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| err("data too short"))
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
    let values = decode_tuple(types, data, 0, 0)?;
    if encode(&values) != data {
        return Err(err("not the canonical encoding"));
    }
    Ok(values)
}

fn decode_tuple(types: &[AbiType], data: &[u8], base: usize, depth: usize) -> Result<Vec<AbiValue>> {
    if depth > MAX_DEPTH {
        return Err(err("nested too deep"));
    }
    let mut out = Vec::with_capacity(types.len());
    let mut head = base;
    for t in types {
        if t.is_dynamic() {
            let off = small(word(data, head)?, data.len())?;
            let at = base.checked_add(off).ok_or_else(|| err("offset overflow"))?;
            out.push(decode_one(t, data, at, depth)?);
            head += 32;
        } else {
            out.push(decode_one(t, data, head, depth)?);
            head += t.head_size();
        }
    }
    Ok(out)
}

fn decode_one(t: &AbiType, data: &[u8], at: usize, depth: usize) -> Result<AbiValue> {
    match t {
        AbiType::Address => {
            let w = word(data, at)?;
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
            let w = word(data, at)?;
            let pad = 32 - (*bits as usize / 8);
            if w[..pad].iter().any(|&b| b != 0) {
                return Err(err("integer out of range"));
            }
            Ok(AbiValue::Uint(U256::from_be_slice(w).ok_or_else(|| err("int"))?))
        }
        AbiType::Bool => {
            let w = word(data, at)?;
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
            let w = word(data, at)?;
            if w[n..].iter().any(|&b| b != 0) {
                return Err(err("dirty padding"));
            }
            Ok(AbiValue::FixedBytes(w[..n].to_vec()))
        }
        AbiType::Bytes => {
            let len = small(word(data, at)?, data.len())?;
            let start = at + 32;
            let body = data
                .get(start..start.checked_add(len).ok_or_else(|| err("length overflow"))?)
                .ok_or_else(|| err("bytes run past the end"))?;
            Ok(AbiValue::Bytes(body.to_vec()))
        }
        AbiType::Tuple(ts) => Ok(AbiValue::Tuple(decode_tuple(ts, data, at, depth + 1)?)),
    }
}

fn is_dynamic_value(v: &AbiValue) -> bool {
    match v {
        AbiValue::Bytes(_) => true,
        AbiValue::Tuple(vs) => vs.iter().any(is_dynamic_value),
        _ => false,
    }
}

/// Canonical encoding of a tuple of values (no selector).
pub fn encode(values: &[AbiValue]) -> Vec<u8> {
    let mut head = Vec::new();
    let mut tail = Vec::new();
    let head_len: usize = values
        .iter()
        .map(|v| if is_dynamic_value(v) { 32 } else { encode_static(v).len() })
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
        AbiValue::Tuple(vs) => return encode(vs),
        AbiValue::Bytes(_) => return encode_dynamic(v),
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
        AbiValue::Tuple(vs) => encode(vs),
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
            AbiValue::Tuple(vec![AbiValue::Address([1; 20]), AbiValue::Bytes(vec![9; 33])]),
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
}
