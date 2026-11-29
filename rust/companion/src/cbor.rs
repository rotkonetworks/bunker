//! The small part of CBOR that ERC-4527 messages use: definite lengths only.

use crate::Error;

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    fn head(&mut self, major: u8, n: u64) -> &mut Self {
        let m = major << 5;
        match n {
            0..=23 => self.0.push(m | n as u8),
            24..=0xff => self.0.extend([m | 24, n as u8]),
            0x100..=0xffff => {
                self.0.push(m | 25);
                self.0.extend((n as u16).to_be_bytes())
            }
            0x1_0000..=0xffff_ffff => {
                self.0.push(m | 26);
                self.0.extend((n as u32).to_be_bytes())
            }
            _ => {
                self.0.push(m | 27);
                self.0.extend(n.to_be_bytes())
            }
        }
        self
    }
    pub fn uint(&mut self, n: u64) -> &mut Self {
        self.head(0, n)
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
    pub fn array(&mut self, n: u64) -> &mut Self {
        self.head(4, n)
    }
    pub fn map(&mut self, n: u64) -> &mut Self {
        self.head(5, n)
    }
    pub fn tag(&mut self, n: u64) -> &mut Self {
        self.head(6, n)
    }
    pub fn bool(&mut self, b: bool) -> &mut Self {
        self.0.push(if b { 0xf5 } else { 0xf4 });
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Uint(u64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Value>),
    Map(Vec<(Value, Value)>),
    Tag(u64, Box<Value>),
    Bool(bool),
}

impl Value {
    /// The value under an integer key of a map.
    pub fn get(&self, key: u64) -> Option<&Value> {
        match self {
            Value::Map(m) => m
                .iter()
                .find(|(k, _)| *k == Value::Uint(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn untag(&self, tag: u64) -> Option<&Value> {
        match self {
            Value::Tag(t, v) if *t == tag => Some(v),
            _ => None,
        }
    }
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(b) => Some(b),
            _ => None,
        }
    }
    pub fn uint(&self) -> Option<u64> {
        match self {
            Value::Uint(n) => Some(*n),
            _ => None,
        }
    }
}

const MAX_DEPTH: usize = 8;
const MAX_ITEMS: u64 = 64;

/// Decode one value that must fill `bytes` exactly.
pub fn decode(bytes: &[u8]) -> Result<Value, Error> {
    let mut at = 0;
    let v = item(bytes, &mut at, 0)?;
    if at != bytes.len() {
        return Err(Error::Malformed("trailing bytes after the message"));
    }
    Ok(v)
}

fn take<'a>(b: &'a [u8], at: &mut usize, n: usize) -> Result<&'a [u8], Error> {
    let end = at
        .checked_add(n)
        .filter(|e| *e <= b.len())
        .ok_or(Error::Malformed("message is cut short"))?;
    let s = &b[*at..end];
    *at = end;
    Ok(s)
}

fn item(b: &[u8], at: &mut usize, depth: usize) -> Result<Value, Error> {
    if depth > MAX_DEPTH {
        return Err(Error::Malformed("message is nested too deep"));
    }
    let first = take(b, at, 1)?[0];
    let (major, info) = (first >> 5, first & 0x1f);
    if major == 7 {
        return match info {
            20 => Ok(Value::Bool(false)),
            21 => Ok(Value::Bool(true)),
            _ => Err(Error::Malformed("unsupported value in the message")),
        };
    }
    let n = match info {
        0..=23 => info as u64,
        24 => take(b, at, 1)?[0] as u64,
        25 => u16::from_be_bytes(take(b, at, 2)?.try_into().unwrap()) as u64,
        26 => u32::from_be_bytes(take(b, at, 4)?.try_into().unwrap()) as u64,
        27 => u64::from_be_bytes(take(b, at, 8)?.try_into().unwrap()),
        _ => return Err(Error::Malformed("indefinite lengths are not supported")),
    };
    Ok(match major {
        0 => Value::Uint(n),
        2 => Value::Bytes(take(b, at, n as usize)?.to_vec()),
        3 => Value::Text(
            String::from_utf8(take(b, at, n as usize)?.to_vec())
                .map_err(|_| Error::Malformed("text is not UTF-8"))?,
        ),
        4 | 5 if n > MAX_ITEMS => return Err(Error::Malformed("message has too many items")),
        4 => Value::Array(
            (0..n)
                .map(|_| item(b, at, depth + 1))
                .collect::<Result<_, _>>()?,
        ),
        5 => Value::Map(
            (0..n)
                .map(|_| Ok((item(b, at, depth + 1)?, item(b, at, depth + 1)?)))
                .collect::<Result<_, Error>>()?,
        ),
        6 => Value::Tag(n, Box::new(item(b, at, depth + 1)?)),
        _ => return Err(Error::Malformed("unsupported value in the message")),
    })
}
