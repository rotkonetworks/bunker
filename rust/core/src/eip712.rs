//! EIP-712 typed structured data: strict parsing of the JSON document that
//! MetaMask's QR keyring sends for `eth_signTypedData_v4` (the UTF-8 text of
//! `JSON.stringify(typedData)`, ERC-4527 data type 2), and the hashing the
//! EIP defines:
//!
//! ```text
//! digest          = keccak256(0x19 0x01 || domainSeparator || hashStruct(message))
//! domainSeparator = hashStruct(EIP712Domain, domain)
//! hashStruct(s)   = keccak256(typeHash || encodeData(s))
//! typeHash        = keccak256(encodeType(type))
//! ```
//!
//! `encodeType` is the primary type followed by every struct it references,
//! directly or not, sorted by name. `encodeData` encodes each member as one
//! 32-byte word: atomic values padded (addresses and integers to the left,
//! `bytesN` to the right; negative integers in two's complement), `bytes` and
//! `string` as the keccak256 of their content, structs as their `hashStruct`,
//! and arrays as the keccak256 of their elements' encodings concatenated.
//! Written from the EIP-712 text; checked against MetaMask's eth-sig-util
//! (V4), ethers and eth_account (see `tests/typed_data.rs`).
//!
//! The parser is stricter than those libraries. It refuses, among others:
//! duplicate JSON keys, top-level members other than `types`, `primaryType`,
//! `domain` and `message`, undefined, malformed, cyclic or unreferenced
//! types, `EIP712Domain` members outside the EIP's five, a message or domain
//! with a missing, extra or `null` member, numbers with a fraction or
//! exponent, integers out of their type's range, and text that
//! [`crate::text::check_printable`] refuses. The chain check is the caller's
//! ([`crate::request`]).

use crate::error::{BunkerError, Result};
use crate::json::{self, Json, Limits};
use crate::keys::{checksum_address, keccak256};
use crate::uint::U256;

/// Largest typed-data document accepted, in bytes.
pub const MAX_TYPED_DATA_BYTES: usize = 32 * 1024;
/// JSON nesting limit (arrays and objects).
pub const MAX_JSON_DEPTH: usize = 16;
/// Most JSON values in one document.
pub const MAX_JSON_VALUES: usize = 4096;
/// Most struct types, `EIP712Domain` included.
pub const MAX_TYPES: usize = 24;
/// Most members in one struct type.
pub const MAX_FIELDS: usize = 48;
/// Most elements in one array value, and largest fixed array length.
pub const MAX_ARRAY_LEN: usize = 64;
/// Most leaves (atomic values and empty arrays) in domain and message
/// together: every one of them is on the review screen.
pub const MAX_LEAVES: usize = 512;
/// Longest type or member name.
pub const MAX_NAME_LEN: usize = 64;

/// The name of the domain type.
pub const DOMAIN_TYPE: &str = "EIP712Domain";

/// The members `EIP712Domain` may have, with their types (EIP-712, "Definition
/// of domainSeparator").
pub const DOMAIN_FIELDS: &[(&str, &str)] = &[
    ("name", "string"),
    ("version", "string"),
    ("chainId", "uint256"),
    ("verifyingContract", "address"),
    ("salt", "bytes32"),
];

fn bad(m: impl std::fmt::Display) -> BunkerError {
    BunkerError::malformed(format!("The typed data is malformed: {m}."))
}

// ---- types ------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Atomic {
    Address,
    Bool,
    /// Bit width 8..=256, a multiple of 8.
    Uint(u16),
    /// Bit width 8..=256, a multiple of 8.
    Int(u16),
    /// Byte width 1..=32.
    FixedBytes(u8),
    Bytes,
    String,
}

impl Atomic {
    pub fn parse(s: &str) -> Option<Atomic> {
        match s {
            "address" => return Some(Atomic::Address),
            "bool" => return Some(Atomic::Bool),
            "bytes" => return Some(Atomic::Bytes),
            "string" => return Some(Atomic::String),
            _ => {}
        }
        let width = |n: &str| -> Option<u16> {
            if n.is_empty()
                || n.len() > 3
                || n.starts_with('0')
                || !n.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            n.parse().ok()
        };
        if let Some(n) = s.strip_prefix("uint") {
            return width(n)
                .filter(|b| (8..=256).contains(b) && b % 8 == 0)
                .map(Atomic::Uint);
        }
        if let Some(n) = s.strip_prefix("int") {
            return width(n)
                .filter(|b| (8..=256).contains(b) && b % 8 == 0)
                .map(Atomic::Int);
        }
        if let Some(n) = s.strip_prefix("bytes") {
            return width(n)
                .filter(|b| (1..=32).contains(b))
                .map(|b| Atomic::FixedBytes(b as u8));
        }
        None
    }

    pub fn name(&self) -> String {
        match self {
            Atomic::Address => "address".into(),
            Atomic::Bool => "bool".into(),
            Atomic::Uint(b) => format!("uint{b}"),
            Atomic::Int(b) => format!("int{b}"),
            Atomic::FixedBytes(n) => format!("bytes{n}"),
            Atomic::Bytes => "bytes".into(),
            Atomic::String => "string".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldType {
    Atomic(Atomic),
    Struct(String),
    /// `T[]` (None) or `T[n]`.
    Array(Box<FieldType>, Option<usize>),
}

impl FieldType {
    /// The type as written in `encodeType`, e.g. `Person[]`.
    pub fn text(&self) -> String {
        match self {
            FieldType::Atomic(a) => a.name(),
            FieldType::Struct(s) => s.clone(),
            FieldType::Array(t, None) => format!("{}[]", t.text()),
            FieldType::Array(t, Some(n)) => format!("{}[{n}]", t.text()),
        }
    }

    /// The struct at the bottom of any arrays, if any.
    pub fn base_struct(&self) -> Option<&str> {
        match self {
            FieldType::Atomic(_) => None,
            FieldType::Struct(s) => Some(s),
            FieldType::Array(t, _) => t.base_struct(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub ty: FieldType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDef {
    pub name: String,
    pub fields: Vec<Field>,
}

/// The `types` of a document, in document order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Types(pub Vec<StructDef>);

fn is_identifier(s: &str) -> bool {
    let mut b = s.bytes();
    matches!(b.next(), Some(c) if c.is_ascii_alphabetic() || c == b'_' || c == b'$')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'$')
        && s.len() <= MAX_NAME_LEN
}

/// A name that reads like an atomic type ("uint7", "bytes40") must not be a
/// struct name either.
fn looks_atomic(s: &str) -> bool {
    if Atomic::parse(s).is_some() {
        return true;
    }
    ["uint", "int", "bytes"].iter().any(|p| {
        s.strip_prefix(p)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    }) || s == "uint"
        || s == "int"
}

/// Parse a member type such as `uint256`, `Person`, `Person[2][]` against the
/// declared struct names.
fn parse_field_type(text: &str, structs: &[&str]) -> std::result::Result<FieldType, String> {
    let base_end = text.find('[').unwrap_or(text.len());
    let base = &text[..base_end];
    let mut ty = match Atomic::parse(base) {
        Some(a) => FieldType::Atomic(a),
        None if structs.contains(&base) => FieldType::Struct(base.to_string()),
        None if is_identifier(base) => return Err(format!("type {base} is not defined")),
        None => return Err(format!("type \"{}\" is malformed", json::escape(text))),
    };
    let mut rest = &text[base_end..];
    let mut dims = 0;
    while !rest.is_empty() {
        let close = rest
            .find(']')
            .ok_or_else(|| format!("type \"{}\" is malformed", json::escape(text)))?;
        let inner = &rest[1..close];
        ty = if inner.is_empty() {
            FieldType::Array(Box::new(ty), None)
        } else {
            let ok = !inner.starts_with('0')
                && inner.len() <= 3
                && inner.bytes().all(|b| b.is_ascii_digit());
            let n: usize = if ok { inner.parse().unwrap_or(0) } else { 0 };
            if n == 0 || n > MAX_ARRAY_LEN {
                return Err(format!(
                    "type \"{}\" has a bad array length",
                    json::escape(text)
                ));
            }
            FieldType::Array(Box::new(ty), Some(n))
        };
        rest = &rest[close + 1..];
        if !rest.is_empty() && !rest.starts_with('[') {
            return Err(format!("type \"{}\" is malformed", json::escape(text)));
        }
        dims += 1;
        if dims > 4 {
            return Err(format!(
                "type \"{}\" has too many array dimensions",
                json::escape(text)
            ));
        }
    }
    if ty.text() != text {
        return Err(format!(
            "type \"{}\" is not written canonically",
            json::escape(text)
        ));
    }
    Ok(ty)
}

impl Types {
    pub fn get(&self, name: &str) -> Option<&StructDef> {
        self.0.iter().find(|s| s.name == name)
    }

    /// Parse the `types` member. Checks names, member lists and member types;
    /// [`Types::check_graph`] checks references.
    pub fn from_json(v: &Json) -> std::result::Result<Types, String> {
        let Json::Object(entries) = v else {
            return Err(format!("types is {}, not an object", v.kind()));
        };
        if entries.len() > MAX_TYPES {
            return Err(format!("it defines more than {MAX_TYPES} types"));
        }
        let names: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
        let mut out = Vec::new();
        for (name, members) in entries {
            if !is_identifier(name) || looks_atomic(name) {
                return Err(format!(
                    "type name \"{}\" is not allowed",
                    json::escape(name)
                ));
            }
            let Json::Array(members) = members else {
                return Err(format!(
                    "type {name} is {}, not an array of members",
                    members.kind()
                ));
            };
            if members.is_empty() {
                return Err(format!("type {name} has no members"));
            }
            if members.len() > MAX_FIELDS {
                return Err(format!("type {name} has more than {MAX_FIELDS} members"));
            }
            let mut fields: Vec<Field> = Vec::new();
            for m in members {
                let Json::Object(kv) = m else {
                    return Err(format!(
                        "a member of type {name} is {}, not an object",
                        m.kind()
                    ));
                };
                if kv.len() != 2 || m.get("name").is_none() || m.get("type").is_none() {
                    return Err(format!(
                        "a member of type {name} does not have exactly \"name\" and \"type\""
                    ));
                }
                let (Some(Json::String(fname)), Some(Json::String(ftype))) =
                    (m.get("name"), m.get("type"))
                else {
                    return Err(format!(
                        "a member of type {name} has a name or type that is not a string"
                    ));
                };
                if !is_identifier(fname) {
                    return Err(format!(
                        "type {name} has a member named \"{}\"",
                        json::escape(fname)
                    ));
                }
                if fields.iter().any(|f| f.name == *fname) {
                    return Err(format!("type {name} has two members named {fname}"));
                }
                let ty =
                    parse_field_type(ftype, &names).map_err(|e| format!("{name}.{fname}: {e}"))?;
                fields.push(Field {
                    name: fname.clone(),
                    ty,
                });
            }
            out.push(StructDef {
                name: name.clone(),
                fields,
            });
        }
        Ok(Types(out))
    }

    /// Structs referenced by `name`, directly or not (not `name` itself
    /// unless it is in a cycle).
    fn deps(&self, name: &str) -> Vec<&str> {
        let mut seen: Vec<&str> = Vec::new();
        let mut todo = vec![name];
        while let Some(n) = todo.pop() {
            let Some(def) = self.get(n) else { continue };
            for f in &def.fields {
                if let Some(s) = f.ty.base_struct() {
                    if !seen.contains(&s) {
                        seen.push(s);
                        todo.push(s);
                    }
                }
            }
        }
        seen
    }

    /// No struct references itself, directly or not; `EIP712Domain` is
    /// referenced by none and references none; and every type other than
    /// `EIP712Domain` is `primary` or referenced from it.
    pub fn check_graph(&self, primary: &str) -> std::result::Result<(), String> {
        for s in &self.0 {
            if self.deps(&s.name).contains(&s.name.as_str()) {
                return Err(format!("type {} refers to itself (a cyclic type)", s.name));
            }
            if s.name != DOMAIN_TYPE && self.deps(&s.name).contains(&DOMAIN_TYPE) {
                return Err(format!("type {} refers to {DOMAIN_TYPE}", s.name));
            }
        }
        let reachable = self.deps(primary);
        for s in &self.0 {
            if s.name != DOMAIN_TYPE && s.name != primary && !reachable.contains(&s.name.as_str()) {
                return Err(format!(
                    "type {} is defined but not used by {primary}",
                    s.name
                ));
            }
        }
        Ok(())
    }

    /// `encodeType(name)`: `name(members)` followed by every referenced struct,
    /// sorted by name.
    pub fn encode_type(&self, name: &str) -> String {
        let one = |n: &str| -> String {
            let fields = self.get(n).map(|d| d.fields.as_slice()).unwrap_or(&[]);
            format!(
                "{n}({})",
                fields
                    .iter()
                    .map(|f| format!("{} {}", f.ty.text(), f.name))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        };
        let mut deps: Vec<&str> = self.deps(name).into_iter().filter(|d| *d != name).collect();
        deps.sort_unstable();
        let mut out = one(name);
        for d in deps {
            out.push_str(&one(d));
        }
        out
    }

    pub fn type_hash(&self, name: &str) -> [u8; 32] {
        keccak256(self.encode_type(name).as_bytes())
    }

    /// The structs of an `encodeType` string, such as an ERC-7730 format key
    /// `Mail(Person from,Person to,string contents)Person(string name,address
    /// wallet)`. The string must be exactly the `encodeType` of its first
    /// struct over these types (canonical order, no spaces but the one between
    /// type and name, no unused struct).
    pub fn from_encode_type(s: &str) -> std::result::Result<Types, String> {
        let mut raw: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
        let mut rest = s;
        while !rest.is_empty() {
            let open = rest.find('(').ok_or("no '(' after a type name")?;
            let close = rest.find(')').ok_or("no ')' after the members")?;
            if close < open {
                return Err("unbalanced parentheses".into());
            }
            let name = &rest[..open];
            let body = &rest[open + 1..close];
            let mut members = Vec::new();
            if !body.is_empty() {
                for m in body.split(',') {
                    let (t, n) = m
                        .split_once(' ')
                        .ok_or_else(|| format!("member \"{m}\" is not \"type name\""))?;
                    members.push((t, n));
                }
            }
            raw.push((name, members));
            rest = &rest[close + 1..];
        }
        let names: Vec<&str> = raw.iter().map(|(n, _)| *n).collect();
        let mut defs = Vec::new();
        for (name, members) in &raw {
            if !is_identifier(name) || looks_atomic(name) || name == &DOMAIN_TYPE {
                return Err(format!("type name \"{name}\" is not allowed"));
            }
            if names.iter().filter(|n| *n == name).count() != 1 {
                return Err(format!("type {name} appears twice"));
            }
            if members.is_empty() {
                return Err(format!("type {name} has no members"));
            }
            let mut fields: Vec<Field> = Vec::new();
            for (t, n) in members {
                if !is_identifier(n) || fields.iter().any(|f| f.name == *n) {
                    return Err(format!(
                        "type {name} has a bad or repeated member name \"{n}\""
                    ));
                }
                fields.push(Field {
                    name: n.to_string(),
                    ty: parse_field_type(t, &names)?,
                });
            }
            defs.push(StructDef {
                name: name.to_string(),
                fields,
            });
        }
        let types = Types(defs);
        let primary = names.first().ok_or("empty type string")?;
        types.check_graph(primary)?;
        if types.encode_type(primary) != s {
            return Err("it is not the canonical encodeType of its first type".into());
        }
        Ok(types)
    }
}

// ---- values -----------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Address([u8; 20]),
    Bool(bool),
    Uint(U256),
    /// Sign (true for negative) and magnitude; zero is never negative.
    Int(bool, U256),
    FixedBytes(Vec<u8>),
    Bytes(Vec<u8>),
    String(String),
    /// Members in the struct's declared order.
    Struct(Vec<(String, Value)>),
    Array(Vec<Value>),
}

/// `u < 2^bits`.
fn fits(u: &U256, bits: u16) -> bool {
    if bits >= 256 {
        return true;
    }
    let be = u.to_be_bytes();
    let bits = usize::from(bits);
    let full = (256 - bits) / 8; // whole zero bytes required
    let partial = (256 - bits) % 8;
    be[..full].iter().all(|&b| b == 0) && (partial == 0 || be[full] >> (8 - partial) == 0)
}

fn sub_one(u: &U256) -> U256 {
    let mut be = u.to_be_bytes();
    for b in be.iter_mut().rev() {
        let (v, borrow) = b.overflowing_sub(1);
        *b = v;
        if !borrow {
            break;
        }
    }
    U256::from_be_slice(&be).unwrap_or(U256::ZERO)
}

/// A decimal or `0x` hex integer from a JSON number or string. Returns sign
/// and magnitude. Decimal: no leading zeros, no `+`, no `-0`. Hex: `0x` and 1
/// to 64 digits, never negative. JSON numbers must be plain integers.
fn parse_integer(v: &Json) -> std::result::Result<(bool, U256), String> {
    let (s, from_number) = match v {
        Json::Number(n) => (n.as_str(), true),
        Json::String(s) => (s.as_str(), false),
        other => return Err(format!("is {}, not an integer", other.kind())),
    };
    if !from_number {
        if let Some(h) = s.strip_prefix("0x") {
            if h.is_empty() || h.len() > 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!(
                    "\"{}\" is not a hex integer of up to 256 bits",
                    json::escape(s)
                ));
            }
            let padded = format!("{h:0>64}");
            let mut be = [0u8; 32];
            for (i, o) in be.iter_mut().enumerate() {
                *o = u8::from_str_radix(&padded[2 * i..2 * i + 2], 16).map_err(|_| "bad hex")?;
            }
            return Ok((false, U256::from_be_slice(&be).unwrap_or(U256::ZERO)));
        }
    }
    let (neg, digits) = match s.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, s),
    };
    if digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0'))
        || digits.len() > 78
    {
        return Err(format!(
            "\"{}\" is not a plain decimal or 0x integer",
            json::escape(s)
        ));
    }
    let mut acc = U256::ZERO;
    for c in digits.bytes() {
        acc = acc
            .checked_mul(&U256::from_u64(10))
            .and_then(|a| a.checked_add(&U256::from_u64(u64::from(c - b'0'))))
            .ok_or_else(|| format!("{s} does not fit 256 bits"))?;
    }
    if neg && acc.is_zero() {
        return Err("-0 is not a canonical integer".into());
    }
    Ok((neg, acc))
}

fn parse_hex_bytes(s: &str) -> std::result::Result<Vec<u8>, String> {
    let h = s
        .strip_prefix("0x")
        .ok_or_else(|| format!("\"{}\" is not 0x-prefixed hex", json::escape(s)))?;
    if h.len() % 2 != 0 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("\"{}\" is not whole bytes of hex", json::escape(s)));
    }
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).map_err(|_| "bad hex".to_string()))
        .collect()
}

/// An address: `0x` and 40 hex digits, all lower case, all upper case, or a
/// valid EIP-55 checksum.
pub fn parse_address_text(s: &str) -> std::result::Result<[u8; 20], String> {
    let b = parse_hex_bytes(s)?;
    let a: [u8; 20] = b
        .try_into()
        .map_err(|_| format!("\"{}\" is not a 20-byte address", json::escape(s)))?;
    let h = &s[2..];
    let mixed =
        h.bytes().any(|c| c.is_ascii_lowercase()) && h.bytes().any(|c| c.is_ascii_uppercase());
    if mixed && checksum_address(&a) != s {
        return Err(format!("{s} has a wrong EIP-55 checksum"));
    }
    Ok(a)
}

struct Builder<'a> {
    types: &'a Types,
    leaves: usize,
}

impl Builder<'_> {
    fn leaf(&mut self) -> std::result::Result<(), String> {
        self.leaves += 1;
        if self.leaves > MAX_LEAVES {
            return Err(format!("it has more than {MAX_LEAVES} values"));
        }
        Ok(())
    }

    fn value(
        &mut self,
        ty: &FieldType,
        v: &Json,
        path: &str,
    ) -> std::result::Result<Value, String> {
        let at = |e: String| format!("{path}: {e}");
        match ty {
            FieldType::Struct(name) => self.structure(name, v, path),
            FieldType::Array(inner, len) => {
                let Json::Array(items) = v else {
                    return Err(at(format!("is {}, not an array", v.kind())));
                };
                if items.len() > MAX_ARRAY_LEN {
                    return Err(at(format!("has more than {MAX_ARRAY_LEN} elements")));
                }
                if let Some(n) = len {
                    if items.len() != *n {
                        return Err(at(format!("has {} elements, not {n}", items.len())));
                    }
                }
                if items.is_empty() {
                    self.leaf()?;
                }
                let mut out = Vec::new();
                for (i, x) in items.iter().enumerate() {
                    out.push(self.value(inner, x, &format!("{path}[{i}]"))?);
                }
                Ok(Value::Array(out))
            }
            FieldType::Atomic(a) => {
                self.leaf()?;
                atomic(*a, v).map_err(at)
            }
        }
    }

    fn structure(
        &mut self,
        name: &str,
        v: &Json,
        path: &str,
    ) -> std::result::Result<Value, String> {
        let def = self
            .types
            .get(name)
            .ok_or_else(|| format!("{path}: type {name} is not defined"))?;
        let Json::Object(members) = v else {
            return Err(format!(
                "{path}: is {}, not an object of type {name}",
                v.kind()
            ));
        };
        if let Some((k, _)) = members
            .iter()
            .find(|(k, _)| !def.fields.iter().any(|f| f.name == *k))
        {
            return Err(format!(
                "{path}: has a member \"{}\" that type {name} does not define",
                json::escape(k)
            ));
        }
        let mut out = Vec::new();
        for f in &def.fields {
            let x = v
                .get(&f.name)
                .ok_or_else(|| format!("{path}: member {} is missing", f.name))?;
            out.push((
                f.name.clone(),
                self.value(&f.ty, x, &format!("{path}.{}", f.name))?,
            ));
        }
        Ok(Value::Struct(out))
    }
}

fn atomic(a: Atomic, v: &Json) -> std::result::Result<Value, String> {
    let text = |v: &Json| -> std::result::Result<String, String> {
        match v {
            Json::String(s) => Ok(s.clone()),
            other => Err(format!("is {}, not a string", other.kind())),
        }
    };
    Ok(match a {
        Atomic::Address => Value::Address(parse_address_text(&text(v)?)?),
        Atomic::Bool => match v {
            Json::Bool(b) => Value::Bool(*b),
            other => return Err(format!("is {}, not true or false", other.kind())),
        },
        Atomic::Uint(bits) => {
            let (neg, u) = parse_integer(v)?;
            if neg {
                return Err(format!("a uint{bits} cannot be negative"));
            }
            if !fits(&u, bits) {
                return Err(format!("{} does not fit uint{bits}", u.to_dec_string()));
            }
            Value::Uint(u)
        }
        Atomic::Int(bits) => {
            let (neg, u) = parse_integer(v)?;
            let ok = if neg {
                fits(&sub_one(&u), bits - 1)
            } else {
                fits(&u, bits - 1)
            };
            if !ok {
                return Err(format!(
                    "{}{} does not fit int{bits}",
                    if neg { "-" } else { "" },
                    u.to_dec_string()
                ));
            }
            Value::Int(neg, u)
        }
        Atomic::FixedBytes(n) => {
            let b = parse_hex_bytes(&text(v)?)?;
            if b.len() != usize::from(n) {
                return Err(format!("has {} bytes, not the {n} of bytes{n}", b.len()));
            }
            Value::FixedBytes(b)
        }
        Atomic::Bytes => Value::Bytes(parse_hex_bytes(&text(v)?)?),
        Atomic::String => {
            let s = text(v)?;
            crate::text::check_printable(&s)
                .map_err(|e| format!("the text cannot be shown: {e}"))?;
            Value::String(s)
        }
    })
}

// ---- hashing ----------------------------------------------------------------------

fn word_of_int(neg: bool, mag: &U256) -> [u8; 32] {
    let mut be = mag.to_be_bytes();
    if neg {
        for b in be.iter_mut() {
            *b = !*b;
        }
        for b in be.iter_mut().rev() {
            let (v, carry) = b.overflowing_add(1);
            *b = v;
            if !carry {
                break;
            }
        }
    }
    be
}

impl Types {
    /// `encodeData` of one member value: one 32-byte word.
    pub fn encode_value(&self, ty: &FieldType, v: &Value) -> Result<[u8; 32]> {
        let mismatch = || BunkerError::internal("Typed data value does not match its type.");
        Ok(match (ty, v) {
            (FieldType::Struct(name), Value::Struct(_)) => self.hash_struct(name, v)?,
            (FieldType::Array(inner, _), Value::Array(items)) => {
                let mut buf = Vec::with_capacity(32 * items.len());
                for x in items {
                    buf.extend(self.encode_value(inner, x)?);
                }
                keccak256(&buf)
            }
            (FieldType::Atomic(_), Value::Address(a)) => {
                let mut w = [0u8; 32];
                w[12..].copy_from_slice(a);
                w
            }
            (FieldType::Atomic(_), Value::Bool(b)) => {
                let mut w = [0u8; 32];
                w[31] = u8::from(*b);
                w
            }
            (FieldType::Atomic(_), Value::Uint(u)) => u.to_be_bytes(),
            (FieldType::Atomic(_), Value::Int(neg, u)) => word_of_int(*neg, u),
            (FieldType::Atomic(_), Value::FixedBytes(b)) => {
                let mut w = [0u8; 32];
                w[..b.len()].copy_from_slice(b);
                w
            }
            (FieldType::Atomic(_), Value::Bytes(b)) => keccak256(b),
            (FieldType::Atomic(_), Value::String(s)) => keccak256(s.as_bytes()),
            _ => return Err(mismatch()),
        })
    }

    /// `hashStruct(name, value)`.
    pub fn hash_struct(&self, name: &str, v: &Value) -> Result<[u8; 32]> {
        let def = self
            .get(name)
            .ok_or_else(|| BunkerError::internal("Typed data struct is not defined."))?;
        let Value::Struct(members) = v else {
            return Err(BunkerError::internal("Typed data value is not a struct."));
        };
        if members.len() != def.fields.len() {
            return Err(BunkerError::internal(
                "Typed data struct has the wrong members.",
            ));
        }
        let mut buf = Vec::with_capacity(32 * (members.len() + 1));
        buf.extend(self.type_hash(name));
        for (f, (n, x)) in def.fields.iter().zip(members) {
            if f.name != *n {
                return Err(BunkerError::internal(
                    "Typed data struct has the wrong members.",
                ));
            }
            buf.extend(self.encode_value(&f.ty, x)?);
        }
        Ok(keccak256(&buf))
    }
}

// ---- documents --------------------------------------------------------------------

/// The `EIP712Domain` values, as given.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Domain {
    pub name: Option<String>,
    pub version: Option<String>,
    pub chain_id: Option<U256>,
    pub verifying_contract: Option<[u8; 20]>,
    pub salt: Option<[u8; 32]>,
}

/// A parsed and hashed typed-data document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedData {
    pub types: Types,
    pub primary_type: String,
    pub domain: Domain,
    /// The domain as a struct value of [`DOMAIN_TYPE`].
    pub domain_value: Value,
    /// The message as a struct value of `primary_type`.
    pub message: Value,
    pub domain_separator: [u8; 32],
    pub message_hash: [u8; 32],
    /// keccak256(0x19 0x01 || domain_separator || message_hash): what is signed.
    pub digest: [u8; 32],
}

impl TypedData {
    /// `encodeType` of the primary type.
    pub fn encode_type(&self) -> String {
        self.types.encode_type(&self.primary_type)
    }
}

/// Parse and hash a typed-data document (the `sign-data` of an ERC-4527
/// request with data type 2). Does not check the chain.
pub fn parse(bytes: &[u8]) -> Result<TypedData> {
    if bytes.len() > MAX_TYPED_DATA_BYTES {
        return Err(bad(format_args!(
            "it is {} bytes, more than the {MAX_TYPED_DATA_BYTES} Bunker accepts",
            bytes.len()
        )));
    }
    let doc = json::parse(
        bytes,
        Limits {
            max_depth: MAX_JSON_DEPTH,
            max_values: MAX_JSON_VALUES,
        },
    )
    .map_err(bad)?;
    let Json::Object(top) = &doc else {
        return Err(bad("it is not a JSON object"));
    };
    for (k, _) in top {
        if !["types", "primaryType", "domain", "message"].contains(&k.as_str()) {
            return Err(bad(format_args!(
                "it has a top-level member \"{}\", which EIP-712 does not define",
                json::escape(k)
            )));
        }
    }
    let member = |k: &str| {
        doc.get(k)
            .ok_or_else(|| bad(format_args!("member {k} is missing")))
    };
    let types = Types::from_json(member("types")?).map_err(bad)?;
    let primary = match member("primaryType")? {
        Json::String(s) => s.clone(),
        other => {
            return Err(bad(format_args!(
                "primaryType is {}, not a string",
                other.kind()
            )))
        }
    };
    if primary == DOMAIN_TYPE {
        return Err(bad(
            "the primary type is EIP712Domain, so there is no message",
        ));
    }
    if types.get(&primary).is_none() {
        return Err(bad(format_args!(
            "the primary type \"{}\" is not defined",
            json::escape(&primary)
        )));
    }
    let domain_def = types
        .get(DOMAIN_TYPE)
        .ok_or_else(|| bad("type EIP712Domain is not defined"))?;
    for f in &domain_def.fields {
        match DOMAIN_FIELDS.iter().find(|(n, _)| *n == f.name) {
            None => {
                return Err(bad(format_args!(
                    "EIP712Domain has a member {}, which EIP-712 does not define",
                    f.name
                )))
            }
            Some((_, t)) if *t != f.ty.text() => {
                return Err(bad(format_args!(
                    "EIP712Domain member {} is {}, not {t}",
                    f.name,
                    f.ty.text()
                )))
            }
            Some(_) => {}
        }
    }
    types.check_graph(&primary).map_err(bad)?;

    let mut b = Builder {
        types: &types,
        leaves: 0,
    };
    let domain_value = b
        .structure(DOMAIN_TYPE, member("domain")?, "domain")
        .map_err(bad)?;
    let message = b
        .structure(&primary, member("message")?, "message")
        .map_err(bad)?;

    let mut domain = Domain::default();
    let Value::Struct(members) = &domain_value else {
        return Err(BunkerError::internal("Domain is not a struct."));
    };
    for (n, v) in members {
        match (n.as_str(), v) {
            ("name", Value::String(s)) => domain.name = Some(s.clone()),
            ("version", Value::String(s)) => domain.version = Some(s.clone()),
            ("chainId", Value::Uint(u)) => domain.chain_id = Some(*u),
            ("verifyingContract", Value::Address(a)) => domain.verifying_contract = Some(*a),
            ("salt", Value::FixedBytes(s)) => domain.salt = s.as_slice().try_into().ok(),
            _ => {
                return Err(BunkerError::internal(
                    "Domain member has an unexpected type.",
                ))
            }
        }
    }
    let domain_separator = types.hash_struct(DOMAIN_TYPE, &domain_value)?;
    let message_hash = types.hash_struct(&primary, &message)?;
    let mut pre = Vec::with_capacity(66);
    pre.extend([0x19, 0x01]);
    pre.extend(domain_separator);
    pre.extend(message_hash);
    let digest = keccak256(&pre);
    Ok(TypedData {
        types,
        primary_type: primary,
        domain,
        domain_value,
        message,
        domain_separator,
        message_hash,
        digest,
    })
}

// ---- leaves -----------------------------------------------------------------------

/// One atomic value of a struct value, or an empty array (which has none but
/// must still appear on the review).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaf<'a> {
    /// e.g. `details[0].amount`, `witness.outputs[1].recipient`.
    pub path: String,
    /// The nearest member name above it.
    pub name: &'a str,
    /// None for an empty array.
    pub value: Option<&'a Value>,
}

/// Every leaf of a struct value, in declared order, paths relative to it.
pub fn leaves(v: &Value) -> Vec<Leaf<'_>> {
    fn walk<'a>(v: &'a Value, path: String, name: &'a str, out: &mut Vec<Leaf<'a>>) {
        match v {
            Value::Struct(ms) => {
                for (n, x) in ms {
                    let p = if path.is_empty() {
                        n.clone()
                    } else {
                        format!("{path}.{n}")
                    };
                    walk(x, p, n, out);
                }
            }
            Value::Array(items) if items.is_empty() => out.push(Leaf {
                path,
                name,
                value: None,
            }),
            Value::Array(items) => {
                for (i, x) in items.iter().enumerate() {
                    walk(x, format!("{path}[{i}]"), name, out);
                }
            }
            _ => out.push(Leaf {
                path,
                name,
                value: Some(v),
            }),
        }
    }
    let mut out = Vec::new();
    walk(v, String::new(), "", &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// The example of the EIP-712 specification (assets/eip-712/Example.js),
    /// with its published intermediate values.
    pub(crate) const MAIL: &str = r#"{
      "types": {
        "EIP712Domain": [
          {"name": "name", "type": "string"},
          {"name": "version", "type": "string"},
          {"name": "chainId", "type": "uint256"},
          {"name": "verifyingContract", "type": "address"}
        ],
        "Person": [{"name": "name", "type": "string"}, {"name": "wallet", "type": "address"}],
        "Mail": [{"name": "from", "type": "Person"}, {"name": "to", "type": "Person"}, {"name": "contents", "type": "string"}]
      },
      "primaryType": "Mail",
      "domain": {"name": "Ether Mail", "version": "1", "chainId": 1, "verifyingContract": "0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC"},
      "message": {
        "from": {"name": "Cow", "wallet": "0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826"},
        "to": {"name": "Bob", "wallet": "0xbBbBBBBbbBBBbbbBbbBbbbbBBbBbbbbBbBbbBBbB"},
        "contents": "Hello, Bob!"
      }
    }"#;

    #[test]
    fn eip712_spec_mail_example() {
        let td = parse(MAIL.as_bytes()).unwrap();
        assert_eq!(
            td.encode_type(),
            "Mail(Person from,Person to,string contents)Person(string name,address wallet)"
        );
        assert_eq!(
            h(&td.types.type_hash("Mail")),
            "a0cedeb2dc280ba39b857546d74f5549c3a1d7bdc2dd96bf881f76108e23dac2"
        );
        assert_eq!(
            h(&td.domain_separator),
            "f2cee375fa42b42143804025fc449deafd50cc031ca257e0b194a650a912090f"
        );
        assert_eq!(
            h(&td.message_hash),
            "c52c0ee5d84264471806290a3f2c4cecfc5490626bf912d01f240d7a274b371e"
        );
        assert_eq!(
            h(&td.digest),
            "be609aee343fb3c4b28e1df9e632fca64fcfaede20f02e86244efddf30957bd2"
        );
        assert_eq!(td.domain.chain_id, Some(U256::from_u64(1)));
        assert_eq!(td.domain.name.as_deref(), Some("Ether Mail"));
        let paths: Vec<String> = leaves(&td.message).into_iter().map(|l| l.path).collect();
        assert_eq!(
            paths,
            [
                "from.name",
                "from.wallet",
                "to.name",
                "to.wallet",
                "contents"
            ]
        );
    }

    #[test]
    fn integers() {
        let n = |s: &str| Json::Number(s.into());
        let t = |s: &str| Json::String(s.into());
        assert_eq!(
            atomic(Atomic::Uint(256), &n("56")).unwrap(),
            Value::Uint(U256::from_u64(56))
        );
        assert_eq!(
            atomic(Atomic::Uint(256), &t("56")).unwrap(),
            Value::Uint(U256::from_u64(56))
        );
        assert_eq!(
            atomic(Atomic::Uint(256), &t("0x38")).unwrap(),
            Value::Uint(U256::from_u64(56))
        );
        assert_eq!(
            atomic(Atomic::Uint(8), &n("255")).unwrap(),
            Value::Uint(U256::from_u64(255))
        );
        assert!(atomic(Atomic::Uint(8), &n("256"))
            .unwrap_err()
            .contains("does not fit uint8"));
        assert!(atomic(Atomic::Uint(160), &t(&format!("0x1{}", "0".repeat(40)))).is_err());
        assert!(atomic(Atomic::Uint(160), &t(&format!("0x{}", "f".repeat(40)))).is_ok());
        assert_eq!(
            atomic(Atomic::Int(8), &n("-128")).unwrap(),
            Value::Int(true, U256::from_u64(128))
        );
        assert!(atomic(Atomic::Int(8), &n("-129")).is_err());
        assert!(atomic(Atomic::Int(8), &n("128")).is_err());
        assert!(atomic(Atomic::Int(8), &t("127")).is_ok());
        for bad in [
            n("1.0"),
            n("1e3"),
            n("-0"),
            t("01"),
            t(" 1"),
            t("+1"),
            t("0x"),
            t("0X1"),
            t("-0x1"),
            t(""),
            Json::Null,
            Json::Bool(true),
        ] {
            assert!(atomic(Atomic::Uint(256), &bad).is_err(), "{bad:?}");
        }
        assert!(atomic(Atomic::Uint(256), &t(&"9".repeat(78)))
            .unwrap_err()
            .contains("does not fit 256 bits"));
        assert!(atomic(Atomic::Uint(256), &t(&U256::MAX.to_dec_string())).is_ok());
        assert_eq!(word_of_int(true, &U256::from_u64(1)), [0xff; 32]);
        let mut w = [0xff; 32];
        w[31] = 0x80;
        assert_eq!(word_of_int(true, &U256::from_u64(128)), w);
    }

    #[test]
    fn addresses_and_bytes() {
        let t = |s: &str| Json::String(s.into());
        assert!(atomic(
            Atomic::Address,
            &t("0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD826")
        )
        .is_ok());
        assert!(atomic(
            Atomic::Address,
            &t("0xcd2a3d9f938e13cd947ec05abc7fe734df8dd826")
        )
        .is_ok());
        assert!(atomic(
            Atomic::Address,
            &t("0xCD2A3D9F938E13CD947EC05ABC7FE734DF8DD826")
        )
        .is_ok());
        assert!(atomic(
            Atomic::Address,
            &t("0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD827")
        )
        .unwrap_err()
        .contains("checksum"));
        assert!(atomic(
            Atomic::Address,
            &t("0xCD2a3d9F938E13CD947Ec05AbC7FE734Df8DD8")
        )
        .is_err());
        assert!(atomic(Atomic::FixedBytes(4), &t("0xdeadbeef")).is_ok());
        assert!(atomic(Atomic::FixedBytes(4), &t("0xdeadbe")).is_err());
        assert!(atomic(Atomic::Bytes, &t("0x")).is_ok());
        assert!(atomic(Atomic::Bytes, &t("0x0")).is_err());
        assert!(atomic(Atomic::Bytes, &t("hello")).is_err());
        assert!(atomic(Atomic::String, &t("a\u{202e}b"))
            .unwrap_err()
            .contains("cannot be shown"));
    }

    #[test]
    fn field_types() {
        let s = ["Person"];
        assert_eq!(
            parse_field_type("Person[2][]", &s).unwrap().text(),
            "Person[2][]"
        );
        assert_eq!(
            parse_field_type("uint256", &s).unwrap(),
            FieldType::Atomic(Atomic::Uint(256))
        );
        for bad in [
            "uint",
            "uint7",
            "uint264",
            "bytes0",
            "bytes33",
            "Animal",
            "Person[0]",
            "Person[01]",
            "Person[",
            "Person]",
            "Person[]x",
            "Person[65]",
            "uint256 ",
            "u[1][1][1][1][1]",
        ] {
            assert!(parse_field_type(bad, &s).is_err(), "{bad}");
        }
        assert!(
            looks_atomic("uint7")
                && looks_atomic("bytes40")
                && looks_atomic("uint")
                && !looks_atomic("Unit")
        );
    }

    fn doc(types: &str, primary: &str, domain: &str, message: &str) -> String {
        format!(
            r#"{{"types":{{"EIP712Domain":[{{"name":"chainId","type":"uint256"}}],{types}}},"primaryType":"{primary}","domain":{domain},"message":{message}}}"#
        )
    }

    #[test]
    fn strictness() {
        let good = doc(
            r#""A":[{"name":"x","type":"uint8"}]"#,
            "A",
            r#"{"chainId":56}"#,
            r#"{"x":1}"#,
        );
        parse(good.as_bytes()).unwrap();
        let cases = [
            (
                good.replace(r#""message""#, r#""extra":1,"message""#),
                "top-level member",
            ),
            (
                good.replace(r#""x":1"#, r#""x":1,"y":2"#),
                "does not define",
            ),
            (good.replace(r#""x":1"#, r#""x":null"#), "null"),
            (good.replace(r#"{"x":1}"#, "{}"), "missing"),
            (
                good.replace(r#""chainId":56"#, r#""chainId":56,"chainId":56"#),
                "twice",
            ),
            (
                good.replace(
                    r#""chainId","type":"uint256""#,
                    r#""chainid","type":"uint256""#,
                ),
                "does not define",
            ),
            (
                good.replace(
                    r#""chainId","type":"uint256""#,
                    r#""chainId","type":"uint64""#,
                ),
                "not uint256",
            ),
            (
                good.replace(r#""primaryType":"A""#, r#""primaryType":"B""#),
                "not defined",
            ),
            (
                good.replace(r#""primaryType":"A""#, r#""primaryType":"EIP712Domain""#),
                "no message",
            ),
            (
                good.replace(r#""A":["#, r#""B":[{"name":"y","type":"bool"}],"A":["#),
                "not used",
            ),
            (good.replace(r#""type":"uint8""#, r#""type":"A""#), "cyclic"),
            (
                good.replace(r#""type":"uint8""#, r#""type":"Foo""#),
                "not defined",
            ),
            (
                good.replace(r#""type":"uint8""#, r#""type":"uint9""#),
                "not defined",
            ),
            (good.replace(r#""x":1"#, r#""x":256"#), "does not fit"),
            (good.replace(r#""x":1"#, r#""x":1.0"#), "not a plain"),
            (
                good.replace(r#""A":[{"name":"x","type":"uint8"}]"#, r#""A":[]"#),
                "no members",
            ),
            (
                good.replace(
                    r#"{"name":"x","type":"uint8"}"#,
                    r#"{"name":"x","type":"uint8","extra":1}"#,
                ),
                "exactly",
            ),
        ];
        for (d, want) in cases {
            let e = parse(d.as_bytes()).unwrap_err();
            assert!(matches!(e, BunkerError::Malformed { .. }), "{d}: {e:?}");
            assert!(e.message().contains(want), "{d}: {e}");
        }
        // Mutual recursion is a cycle too.
        let d = doc(
            r#""A":[{"name":"b","type":"B"}],"B":[{"name":"a","type":"A[]"}]"#,
            "A",
            r#"{"chainId":56}"#,
            r#"{"b":{"a":[]}}"#,
        );
        assert!(parse(d.as_bytes())
            .unwrap_err()
            .message()
            .contains("cyclic"));
        // Oversize.
        let big = good.replace(
            r#""chainId":56"#,
            &format!(r#""chainId":56{}"#, " ".repeat(MAX_TYPED_DATA_BYTES)),
        );
        assert!(parse(big.as_bytes())
            .unwrap_err()
            .message()
            .contains("more than"));
    }

    #[test]
    fn encode_type_round_trip() {
        let k = "PermitSingle(PermitDetails details,address spender,uint256 sigDeadline)PermitDetails(address token,uint160 amount,uint48 expiration,uint48 nonce)";
        let t = Types::from_encode_type(k).unwrap();
        assert_eq!(t.encode_type("PermitSingle"), k);
        // Dependencies out of order, a stray space, an unused struct: refused.
        assert!(Types::from_encode_type("A(B b,C c)C(uint8 x)B(uint8 y)").is_err());
        assert!(Types::from_encode_type("A(B b, uint8 c)B(uint8 y)").is_err());
        assert!(Types::from_encode_type("A(uint8 a)B(uint8 y)").is_err());
        assert!(Types::from_encode_type("A(B b,C c)B(uint8 y)C(uint8 x)").is_ok());
    }
}
