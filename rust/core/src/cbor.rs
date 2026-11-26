//! A small, strict CBOR reader and writer for the handful of UR registry types
//! Bunker speaks. Definite lengths only, no floats, no negative integers, no
//! duplicate map keys, bounded depth and size.

use crate::error::{BunkerError, Result};

pub const MAX_CBOR_BYTES: usize = 128 * 1024;
const MAX_DEPTH: usize = 8;
const MAX_ITEMS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Uint(u64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Value>),
    Map(Vec<(Value, Value)>),
    Tag(u64, Box<Value>),
    Bool(bool),
    Null,
}

fn err(m: &str) -> BunkerError {
    BunkerError::malformed(format!("QR payload is not valid: {m}."))
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    items: usize,
    max_len: usize,
    max_items: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| err("length overflow"))?;
        let s = self
            .buf
            .get(self.pos..end)
            .ok_or_else(|| err("unexpected end"))?;
        self.pos = end;
        Ok(s)
    }

    fn arg(&mut self, info: u8) -> Result<u64> {
        Ok(match info {
            0..=23 => info as u64,
            24 => self.take(1)?[0] as u64,
            25 => u16::from_be_bytes(self.take(2)?.try_into().map_err(|_| err("int"))?) as u64,
            26 => u32::from_be_bytes(self.take(4)?.try_into().map_err(|_| err("int"))?) as u64,
            27 => u64::from_be_bytes(self.take(8)?.try_into().map_err(|_| err("int"))?),
            _ => return Err(err("indefinite or reserved length")),
        })
    }

    fn len(&mut self, info: u8) -> Result<usize> {
        let n = self.arg(info)?;
        if n > self.max_len as u64 {
            return Err(err("length too large"));
        }
        Ok(n as usize)
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err(err("nested too deep"));
        }
        self.items += 1;
        if self.items > self.max_items {
            return Err(err("too many items"));
        }
        let head = self.take(1)?[0];
        let (major, info) = (head >> 5, head & 0x1f);
        match major {
            0 => Ok(Value::Uint(self.arg(info)?)),
            2 => {
                let n = self.len(info)?;
                Ok(Value::Bytes(self.take(n)?.to_vec()))
            }
            3 => {
                let n = self.len(info)?;
                let s = std::str::from_utf8(self.take(n)?).map_err(|_| err("text is not UTF-8"))?;
                Ok(Value::Text(s.to_string()))
            }
            4 => {
                let n = self.len(info)?;
                let mut v = Vec::new();
                for _ in 0..n {
                    v.push(self.value(depth + 1)?);
                }
                Ok(Value::Array(v))
            }
            5 => {
                let n = self.len(info)?;
                let mut v: Vec<(Value, Value)> = Vec::new();
                for _ in 0..n {
                    let k = self.value(depth + 1)?;
                    if v.iter().any(|(ek, _)| *ek == k) {
                        return Err(err("duplicate map key"));
                    }
                    let val = self.value(depth + 1)?;
                    v.push((k, val));
                }
                Ok(Value::Map(v))
            }
            6 => {
                let tag = self.arg(info)?;
                Ok(Value::Tag(tag, Box::new(self.value(depth + 1)?)))
            }
            7 => match info {
                20 => Ok(Value::Bool(false)),
                21 => Ok(Value::Bool(true)),
                22 => Ok(Value::Null),
                _ => Err(err("unsupported simple value")),
            },
            _ => Err(err("negative integers are not used")),
        }
    }
}

/// Decode exactly one CBOR item spanning all of `input`.
pub fn decode(input: &[u8]) -> Result<Value> {
    decode_bounded(input, MAX_CBOR_BYTES, MAX_ITEMS)
}

/// [`decode`] with other size limits: at most `max_bytes` of input and
/// `max_items` data items. For the signed token list, which is larger than
/// any ERC-4527 message.
pub(crate) fn decode_bounded(input: &[u8], max_bytes: usize, max_items: usize) -> Result<Value> {
    if input.len() > max_bytes {
        return Err(err("too large"));
    }
    let mut r = Reader {
        buf: input,
        pos: 0,
        items: 0,
        max_len: max_bytes,
        max_items,
    };
    let v = r.value(0)?;
    if r.pos != input.len() {
        return Err(err("trailing bytes"));
    }
    Ok(v)
}

impl Value {
    /// Look up an unsigned-integer key in a map, refusing keys outside `allowed`.
    pub fn map_with_keys(&self, allowed: &[u64]) -> Result<Vec<(u64, &Value)>> {
        let Value::Map(entries) = self else {
            return Err(err("expected a map"));
        };
        let mut out = Vec::with_capacity(entries.len());
        for (k, v) in entries {
            match k {
                Value::Uint(k) if allowed.contains(k) => out.push((*k, v)),
                _ => return Err(err("unknown field")),
            }
        }
        Ok(out)
    }

    pub fn untag(&self, tag: u64) -> Result<&Value> {
        match self {
            Value::Tag(t, inner) if *t == tag => Ok(inner),
            _ => Err(err("missing or wrong tag")),
        }
    }
}

/// Find a key in the result of [`Value::map_with_keys`].
pub fn find<'v>(entries: &[(u64, &'v Value)], key: u64) -> Option<&'v Value> {
    entries.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

// ---- writer ---------------------------------------------------------------

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn new() -> Self {
        Writer(Vec::new())
    }
    fn head(&mut self, major: u8, n: u64) {
        let m = major << 5;
        if n < 24 {
            self.0.push(m | n as u8);
        } else if n <= 0xff {
            self.0.extend([m | 24, n as u8]);
        } else if n <= 0xffff {
            self.0.push(m | 25);
            self.0.extend((n as u16).to_be_bytes());
        } else if n <= 0xffff_ffff {
            self.0.push(m | 26);
            self.0.extend((n as u32).to_be_bytes());
        } else {
            self.0.push(m | 27);
            self.0.extend(n.to_be_bytes());
        }
    }
    pub fn uint(&mut self, n: u64) -> &mut Self {
        self.head(0, n);
        self
    }
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.head(2, b.len() as u64);
        self.0.extend_from_slice(b);
        self
    }
    pub fn text(&mut self, s: &str) -> &mut Self {
        self.head(3, s.len() as u64);
        self.0.extend_from_slice(s.as_bytes());
        self
    }
    pub fn array(&mut self, n: usize) -> &mut Self {
        self.head(4, n as u64);
        self
    }
    pub fn map(&mut self, n: usize) -> &mut Self {
        self.head(5, n as u64);
        self
    }
    pub fn tag(&mut self, t: u64) -> &mut Self {
        self.head(6, t);
        self
    }
    pub fn bool(&mut self, b: bool) -> &mut Self {
        self.0.push(if b { 0xf5 } else { 0xf4 });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strictness() {
        assert!(decode(&[0x01, 0x02]).is_err()); // trailing
        assert!(decode(&[0x5f]).is_err()); // indefinite bytes
        assert!(decode(&[0xa2, 0x01, 0x01, 0x01, 0x02]).is_err()); // dup key
        assert!(decode(&[0x20]).is_err()); // negative
        assert!(decode(&[0xfb, 0, 0, 0, 0, 0, 0, 0, 0]).is_err()); // float
        let deep: Vec<u8> = std::iter::repeat_n(0x81, 20).chain([0x00]).collect();
        assert!(decode(&deep).is_err());
        assert!(decode(&[0x9a, 0xff, 0xff, 0xff, 0xff]).is_err()); // huge array claim
    }

    #[test]
    fn roundtrip() {
        let mut w = Writer::new();
        w.map(2)
            .uint(1)
            .bytes(&[1, 2])
            .uint(2)
            .tag(304)
            .array(2)
            .uint(44)
            .bool(true);
        let v = decode(&w.0).unwrap();
        let m = v.map_with_keys(&[1, 2]).unwrap();
        assert_eq!(find(&m, 1), Some(&Value::Bytes(vec![1, 2])));
    }
}
