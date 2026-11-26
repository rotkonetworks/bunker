//! The signed token list: token symbols and decimals beyond the built-in
//! table, signed offline by the maintainer and scanned in as
//! `ur:bunker-token-list`.
//!
//! Wire format (all CBOR, definite lengths, shortest-form heads; both layers
//! must re-encode to the exact input bytes):
//!
//! ```text
//! envelope = [ body: bstr, signature: bstr .size 64 ]
//! body     = { 1: 1            ; format version
//!              2: chain id     ; 56, or 97 for testnet
//!              3: sequence     ; 1 ..= 2^63 - 1, raised by every new list
//!              4: issued at    ; unix seconds, shown only
//!              5: [* entry] }  ; sorted by address, strictly ascending
//! entry    = [ address: bstr .size 20, symbol: tstr, decimals: uint,
//!              name: tstr, issuer: tstr ]
//! ```
//!
//! The signature is Ed25519 (RFC 8032, checked with `verify_strict`) over
//! `"bunker-token-list-v1" || body` under [`TOKEN_LIST_PUBLIC_KEY`]. It is
//! checked before the body is parsed, so only the key holder can reach the
//! body parser.
//!
//! The core keeps no state: every review and every signature verifies the
//! list bytes it is given again. Rollback protection (refusing a lower
//! sequence than one already accepted) is the app's job.

use std::collections::HashSet;

use ed25519_dalek::{Signature, VerifyingKey};

use crate::cbor::{self, Value, Writer};
use crate::error::{BunkerError, Result};

/// The maintainer's Ed25519 token list public key, 32 bytes. All zero means
/// this build has no token list key: every list is refused. Set it with the
/// `const` line `bunker-tokenlist keygen` prints (see rust/core/README.md).
pub const TOKEN_LIST_PUBLIC_KEY: [u8; 32] = [0; 32];

/// Prepended to the body before signing, so a token list signature can never
/// be a signature over anything else made with the same key.
pub const DOMAIN: &[u8] = b"bunker-token-list-v1";
/// UR type of a signed list.
pub const UR_TOKEN_LIST: &str = "bunker-token-list";
pub const FORMAT_VERSION: u64 = 1;
pub const MAX_ENTRIES: usize = 5000;
/// Largest envelope, in bytes.
pub const MAX_LIST_BYTES: usize = 512 * 1024;
pub const MAX_SYMBOL_LEN: usize = 16;
/// Longest name or issuer.
pub const MAX_TEXT_LEN: usize = 64;
pub const MAX_DECIMALS: u8 = 36;
/// Largest sequence number: fits a signed 64-bit integer (Kotlin `Long`).
pub const MAX_SEQUENCE: u64 = i64::MAX as u64;
/// 9999-12-31 23:59:59 UTC.
pub const MAX_ISSUED_AT: u64 = 253_402_300_799;

const SIGNATURE_LEN: usize = 64;
/// Data items in a full body: map, 5 keys, 4 scalars, the entry array, and
/// 6 per entry (the entry array and its 5 members).
const MAX_BODY_ITEMS: usize = 11 + 6 * MAX_ENTRIES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenEntry {
    pub address: [u8; 20],
    pub symbol: String,
    pub decimals: u8,
    pub name: String,
    pub issuer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenList {
    pub chain_id: u64,
    pub sequence: u64,
    pub issued_at: u64,
    /// Sorted by address, strictly ascending.
    pub entries: Vec<TokenEntry>,
}

impl TokenList {
    pub fn get(&self, address: &[u8; 20]) -> Option<&TokenEntry> {
        self.entries
            .binary_search_by(|e| e.address.cmp(address))
            .ok()
            .map(|i| &self.entries[i])
    }
}

/// What the import screen shows about a verified list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TokenListInfo {
    /// The list's sequence number; the app refuses a lower one than it holds.
    pub sequence: u64,
    /// Unix seconds, as the maintainer wrote it; display only.
    pub issued_at: u64,
    /// Number of entries.
    pub count: u32,
    /// 56, or 97 for a testnet list (used only with testnet on).
    pub chain_id: u64,
    /// Entries Bunker will ignore because they contradict its built-in
    /// tokens, one message each.
    pub ignored: Vec<String>,
}

fn bad(m: impl std::fmt::Display) -> BunkerError {
    BunkerError::token_list(format!("The token list is not valid: {m}."))
}

pub(crate) fn disabled() -> BunkerError {
    BunkerError::token_list(
        "Token list signing key not set in this build, so no token list can be used.",
    )
}

// ---- encoding -----------------------------------------------------------------

/// The canonical CBOR body of `list`.
pub fn encode_body(list: &TokenList) -> Vec<u8> {
    let mut w = Writer::new();
    w.map(5);
    w.uint(1).uint(FORMAT_VERSION);
    w.uint(2).uint(list.chain_id);
    w.uint(3).uint(list.sequence);
    w.uint(4).uint(list.issued_at);
    w.uint(5).array(list.entries.len());
    for e in &list.entries {
        w.array(5)
            .bytes(&e.address)
            .text(&e.symbol)
            .uint(u64::from(e.decimals))
            .text(&e.name)
            .text(&e.issuer);
    }
    w.0
}

fn encode_envelope(body: &[u8], signature: &[u8]) -> Vec<u8> {
    let mut w = Writer::new();
    w.array(2).bytes(body).bytes(signature);
    w.0
}

/// The message the signature covers.
fn signed_message(body: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(DOMAIN.len() + body.len());
    m.extend_from_slice(DOMAIN);
    m.extend_from_slice(body);
    m
}

// ---- checks -------------------------------------------------------------------

/// Symbols: 1 to 16 characters from `A-Z a-z 0-9 . - _ + $`, at least one
/// letter, and never "BNB". No spaces, brackets, quotes, slashes or anything
/// outside ASCII, so a symbol cannot imitate another field or the native coin.
pub fn check_symbol(s: &str) -> std::result::Result<(), String> {
    if s.is_empty() || s.len() > MAX_SYMBOL_LEN {
        return Err(format!(
            "symbol {s:?} must be 1 to {MAX_SYMBOL_LEN} characters"
        ));
    }
    if !s
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b".-_+$".contains(&c))
    {
        return Err(format!(
            "symbol {s:?} has a character outside A-Z, a-z, 0-9 and . - _ + $"
        ));
    }
    if !s.bytes().any(|c| c.is_ascii_alphabetic()) {
        return Err(format!("symbol {s:?} has no letter"));
    }
    if s.eq_ignore_ascii_case("BNB") {
        return Err("symbol BNB is the native coin's".into());
    }
    Ok(())
}

/// Names and issuers: 1 to 64 printable ASCII characters, single spaces
/// between words, none at either end.
pub fn check_text(what: &str, s: &str) -> std::result::Result<(), String> {
    if s.is_empty() || s.len() > MAX_TEXT_LEN {
        return Err(format!(
            "{what} {s:?} must be 1 to {MAX_TEXT_LEN} characters"
        ));
    }
    if !s.bytes().all(|c| (0x20..=0x7e).contains(&c)) {
        return Err(format!(
            "{what} {s:?} has a character outside printable ASCII"
        ));
    }
    if s.starts_with(' ') || s.ends_with(' ') || s.contains("  ") {
        return Err(format!(
            "{what} {s:?} has leading, trailing or double spaces"
        ));
    }
    Ok(())
}

/// Every rule a list must meet, apart from its encoding and signature.
pub fn validate(list: &TokenList) -> Result<()> {
    if list.chain_id != crate::request::MAINNET && list.chain_id != crate::request::TESTNET {
        return Err(bad(format_args!(
            "it is for chain {}, and Bunker uses chain 56 (or 97 for testnet)",
            list.chain_id
        )));
    }
    if list.sequence == 0 || list.sequence > MAX_SEQUENCE {
        return Err(bad("the sequence number is out of range"));
    }
    if list.issued_at > MAX_ISSUED_AT {
        return Err(bad("the issue date is out of range"));
    }
    if list.entries.len() > MAX_ENTRIES {
        return Err(bad(format_args!("it has more than {MAX_ENTRIES} entries")));
    }
    let mut symbols = HashSet::new();
    for (i, e) in list.entries.iter().enumerate() {
        let at = |m: String| bad(format_args!("entry {i}: {m}"));
        if i > 0 && list.entries[i - 1].address >= e.address {
            return Err(at("addresses are not sorted or repeat".into()));
        }
        if e.address == [0; 20] {
            return Err(at("the zero address is not a token".into()));
        }
        check_symbol(&e.symbol).map_err(at)?;
        if !symbols.insert(e.symbol.to_ascii_uppercase()) {
            return Err(at(format!(
                "symbol {} appears twice (letter case ignored)",
                e.symbol
            )));
        }
        if e.decimals > MAX_DECIMALS {
            return Err(at(format!("decimals above {MAX_DECIMALS}")));
        }
        check_text("name", &e.name).map_err(at)?;
        check_text("issuer", &e.issuer).map_err(at)?;
    }
    Ok(())
}

// ---- parsing ------------------------------------------------------------------

fn uint(v: &Value, what: &str) -> Result<u64> {
    match v {
        Value::Uint(n) => Ok(*n),
        _ => Err(bad(format_args!("{what} is not an unsigned integer"))),
    }
}

fn text(v: &Value, what: &str) -> Result<String> {
    match v {
        Value::Text(s) => Ok(s.clone()),
        _ => Err(bad(format_args!("{what} is not text"))),
    }
}

fn parse_body(body: &[u8]) -> Result<TokenList> {
    let v =
        cbor::decode_bounded(body, MAX_LIST_BYTES, MAX_BODY_ITEMS).map_err(|e| bad(e.message()))?;
    let Value::Map(m) = &v else {
        return Err(bad("the body is not a map"));
    };
    let mut fields: [Option<&Value>; 5] = [None; 5];
    for (k, val) in m {
        match k {
            Value::Uint(k @ 1..=5) => fields[*k as usize - 1] = Some(val),
            _ => return Err(bad("the body has an unknown field")),
        }
    }
    let [Some(version), Some(chain), Some(seq), Some(issued), Some(Value::Array(entries))] = fields
    else {
        return Err(bad("the body is missing a field"));
    };
    if uint(version, "the format version")? != FORMAT_VERSION {
        return Err(bad("unknown format version"));
    }
    if entries.len() > MAX_ENTRIES {
        return Err(bad(format_args!("it has more than {MAX_ENTRIES} entries")));
    }
    let mut out = Vec::with_capacity(entries.len());
    for (i, e) in entries.iter().enumerate() {
        let Value::Array(f) = e else {
            return Err(bad(format_args!("entry {i} is not an array")));
        };
        let [Value::Bytes(addr), symbol, decimals, name, issuer] = f.as_slice() else {
            return Err(bad(format_args!("entry {i} does not have its 5 members")));
        };
        let address: [u8; 20] = addr
            .as_slice()
            .try_into()
            .map_err(|_| bad(format_args!("entry {i}: the address is not 20 bytes")))?;
        let decimals = uint(decimals, "decimals")?;
        out.push(TokenEntry {
            address,
            symbol: text(symbol, "a symbol")?,
            decimals: u8::try_from(decimals)
                .map_err(|_| bad(format_args!("entry {i}: decimals above {MAX_DECIMALS}")))?,
            name: text(name, "a name")?,
            issuer: text(issuer, "an issuer")?,
        });
    }
    let list = TokenList {
        chain_id: uint(chain, "the chain id")?,
        sequence: uint(seq, "the sequence number")?,
        issued_at: uint(issued, "the issue date")?,
        entries: out,
    };
    validate(&list)?;
    if encode_body(&list) != body {
        return Err(bad("the body is not in canonical form"));
    }
    Ok(list)
}

/// Verify a signed list under `key` and parse it. The FFI only ever passes
/// [`TOKEN_LIST_PUBLIC_KEY`]; tests and the maintainer tool pass their own.
pub(crate) fn verify_with_key(bytes: &[u8], key: &[u8; 32]) -> Result<TokenList> {
    // An all-zero key must never reach the curve code: it decodes to a
    // small-order point.
    if *key == [0; 32] {
        return Err(disabled());
    }
    if bytes.len() > MAX_LIST_BYTES {
        return Err(bad(format_args!(
            "it is larger than {} KiB",
            MAX_LIST_BYTES / 1024
        )));
    }
    let v = cbor::decode_bounded(bytes, MAX_LIST_BYTES, 3).map_err(|e| bad(e.message()))?;
    let Value::Array(items) = &v else {
        return Err(bad("it is not a signed list"));
    };
    let [Value::Bytes(body), Value::Bytes(sig)] = items.as_slice() else {
        return Err(bad("it is not a signed list"));
    };
    let sig: &[u8; SIGNATURE_LEN] = sig
        .as_slice()
        .try_into()
        .map_err(|_| bad("the signature is not 64 bytes"))?;
    if encode_envelope(body, sig) != bytes {
        return Err(bad("the envelope is not in canonical form"));
    }
    let vk = VerifyingKey::from_bytes(key).map_err(|_| {
        BunkerError::token_list("The token list key in this build is not a valid Ed25519 key.")
    })?;
    vk.verify_strict(&signed_message(body), &Signature::from_bytes(sig))
        .map_err(|_| {
            BunkerError::token_list(
                "The token list's signature does not match the token list key. It was not used.",
            )
        })?;
    parse_body(body)
}

/// The list to use for a review or signature on `chain_id`: `None` when no
/// list was given or when it is for the other chain (a mainnet list is not
/// used on testnet and the other way round). A list that fails verification
/// is an error, never silently dropped.
pub(crate) fn load_for_chain(
    bytes: Option<&[u8]>,
    chain_id: u64,
    key: &[u8; 32],
) -> Result<Option<TokenList>> {
    match bytes {
        None => Ok(None),
        Some(b) => Ok(Some(verify_with_key(b, key)?).filter(|l| l.chain_id == chain_id)),
    }
}

pub(crate) fn info_of(list: &TokenList) -> TokenListInfo {
    TokenListInfo {
        sequence: list.sequence,
        issued_at: list.issued_at,
        count: list.entries.len() as u32,
        chain_id: list.chain_id,
        ignored: crate::display::list_conflicts(list)
            .into_iter()
            .map(|(_, m)| m)
            .collect(),
    }
}

// ---- maintainer side ----------------------------------------------------------

/// Building and signing lists. Compiled for tests and the host-only
/// `bunker-tokenlist` tool (`--features tools`), never for the app.
#[cfg(any(test, feature = "tools"))]
pub mod tools {
    use ed25519_dalek::{Signer, SigningKey};

    use super::*;

    /// The Ed25519 public key of a 32-byte secret key.
    pub fn public_key(secret: &[u8; 32]) -> [u8; 32] {
        SigningKey::from_bytes(secret).verifying_key().to_bytes()
    }

    /// Validate, encode and sign `list` (entries must already be sorted).
    pub fn sign(list: &TokenList, secret: &[u8; 32]) -> Result<Vec<u8>> {
        validate(list)?;
        Ok(sign_body(&encode_body(list), secret))
    }

    /// Sign arbitrary body bytes: tests use it to sign malformed bodies.
    pub fn sign_body(body: &[u8], secret: &[u8; 32]) -> Vec<u8> {
        let sig = SigningKey::from_bytes(secret).sign(&signed_message(body));
        encode_envelope(body, &sig.to_bytes())
    }

    /// The `ur:bunker-token-list` frames for a signed list: one static frame,
    /// or every pure fragment followed by as many fountain frames.
    /// Refused when the app's decoder would refuse the part count.
    pub fn ur_frames(signed: &[u8], max_fragment_len: u32) -> Result<Vec<String>> {
        let enc = crate::ur_io::UrEncoder::new(signed, UR_TOKEN_LIST, max_fragment_len)?;
        if u64::from(enc.part_count()) > crate::ur_io::MAX_TOKEN_LIST_PARTS {
            return Err(bad(format_args!(
                "{} QR parts at this fragment size, above the app's limit of {}; use a larger fragment",
                enc.part_count(),
                crate::ur_io::MAX_TOKEN_LIST_PARTS
            )));
        }
        let n = enc.part_count() as usize;
        (0..if n <= 1 { 1 } else { 2 * n })
            .map(|_| enc.next_part())
            .collect()
    }

    /// Verify a list against a given public key (`bunker-tokenlist inspect`).
    #[cfg(feature = "tools")]
    pub fn verify(bytes: &[u8], key: &[u8; 32]) -> Result<TokenList> {
        verify_with_key(bytes, key)
    }

    /// [`super::TokenListInfo`] for a verified list.
    #[cfg(feature = "tools")]
    pub fn info(list: &TokenList) -> TokenListInfo {
        info_of(list)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::tools::{public_key, sign, sign_body, ur_frames};
    use super::*;

    pub(crate) const SECRET: [u8; 32] = [7; 32];
    pub(crate) fn key() -> [u8; 32] {
        public_key(&SECRET)
    }

    pub(crate) fn entry(addr_byte: u8, symbol: &str, decimals: u8) -> TokenEntry {
        TokenEntry {
            address: [addr_byte; 20],
            symbol: symbol.into(),
            decimals,
            name: format!("{symbol} Token"),
            issuer: "Example Issuer".into(),
        }
    }

    pub(crate) fn list(chain_id: u64, sequence: u64, entries: Vec<TokenEntry>) -> TokenList {
        TokenList {
            chain_id,
            sequence,
            issued_at: 1_764_028_800,
            entries,
        }
    }

    fn sample() -> TokenList {
        list(
            56,
            7,
            vec![
                entry(0x11, "FOO", 6),
                entry(0x22, "BAR.x", 0),
                entry(0x33, "$Baz", 36),
            ],
        )
    }

    fn err_of(bytes: &[u8]) -> String {
        verify_with_key(bytes, &key())
            .unwrap_err()
            .message()
            .to_string()
    }

    #[test]
    fn valid_list() {
        let l = sample();
        let signed = sign(&l, &SECRET).unwrap();
        assert_eq!(verify_with_key(&signed, &key()).unwrap(), l);
        let info = info_of(&l);
        assert_eq!(
            (info.sequence, info.issued_at, info.count, info.chain_id),
            (7, 1_764_028_800, 3, 56)
        );
        assert!(info.ignored.is_empty());
        assert_eq!(l.get(&[0x22; 20]).unwrap().symbol, "BAR.x");
        assert!(l.get(&[0x23; 20]).is_none());
        // An empty list is a valid list.
        let empty = list(97, 1, vec![]);
        assert_eq!(
            verify_with_key(&sign(&empty, &SECRET).unwrap(), &key()).unwrap(),
            empty
        );
    }

    #[test]
    fn disabled_default_key() {
        let signed = sign(&sample(), &SECRET).unwrap();
        assert_eq!(TOKEN_LIST_PUBLIC_KEY, [0; 32]);
        let e = verify_with_key(&signed, &TOKEN_LIST_PUBLIC_KEY).unwrap_err();
        assert!(matches!(e, BunkerError::InvalidTokenList { .. }));
        assert!(
            e.message().contains("signing key not set in this build"),
            "{e}"
        );
        // The FFI entry point uses the built-in key.
        assert!(crate::verify_token_list(signed)
            .unwrap_err()
            .message()
            .contains("signing key not set"));
        assert!(!crate::token_list_key_set());
    }

    #[test]
    fn wrong_key() {
        let signed = sign(&sample(), &SECRET).unwrap();
        assert!(err_of(&sign(&sample(), &[8; 32]).unwrap()).contains("signature"));
        assert!(verify_with_key(&signed, &public_key(&[9; 32]))
            .unwrap_err()
            .message()
            .contains("signature"));
    }

    /// Every single-bit flip anywhere in a signed list is refused.
    #[test]
    fn every_bit_flip_is_refused() {
        let signed = sign(
            &list(56, 3, vec![entry(0x11, "FOO", 6), entry(0x22, "BAR", 18)]),
            &SECRET,
        )
        .unwrap();
        for i in 0..signed.len() {
            for b in 0..8 {
                let mut m = signed.clone();
                m[i] ^= 1 << b;
                assert!(verify_with_key(&m, &key()).is_err(), "byte {i} bit {b}");
            }
        }
        for n in 0..signed.len() {
            assert!(
                verify_with_key(&signed[..n], &key()).is_err(),
                "truncated to {n}"
            );
        }
    }

    #[test]
    fn trailing_bytes() {
        let mut signed = sign(&sample(), &SECRET).unwrap();
        signed.push(0);
        assert!(err_of(&signed).contains("trailing"));
        // Trailing bytes inside the signed body.
        let mut body = encode_body(&sample());
        body.push(0);
        assert!(err_of(&sign_body(&body, &SECRET)).contains("trailing"));
    }

    #[test]
    fn duplicates_are_refused() {
        let dup_addr = list(56, 1, vec![entry(0x11, "FOO", 6), entry(0x11, "BAR", 6)]);
        assert!(sign(&dup_addr, &SECRET).is_err());
        assert!(
            err_of(&sign_body(&encode_body(&dup_addr), &SECRET)).contains("not sorted or repeat")
        );
        let unsorted = list(56, 1, vec![entry(0x22, "FOO", 6), entry(0x11, "BAR", 6)]);
        assert!(err_of(&sign_body(&encode_body(&unsorted), &SECRET)).contains("not sorted"));
        let dup_sym = list(56, 1, vec![entry(0x11, "FOO", 6), entry(0x22, "foo", 6)]);
        assert!(err_of(&sign_body(&encode_body(&dup_sym), &SECRET)).contains("appears twice"));
    }

    #[test]
    fn oversize_is_refused() {
        let many: Vec<TokenEntry> = (0..=MAX_ENTRIES as u32)
            .map(|i| {
                let mut a = [0u8; 20];
                a[16..].copy_from_slice(&(i + 1).to_be_bytes());
                TokenEntry {
                    address: a,
                    symbol: format!("T{i}"),
                    decimals: 18,
                    name: "N".into(),
                    issuer: "I".into(),
                }
            })
            .collect();
        let l = list(56, 1, many);
        let e = err_of(&sign_body(&encode_body(&l), &SECRET));
        assert!(
            e.contains("too many items") || e.contains("more than 5000"),
            "{e}"
        );
        let ok = list(56, 1, l.entries[..MAX_ENTRIES].to_vec());
        assert_eq!(
            verify_with_key(&sign(&ok, &SECRET).unwrap(), &key())
                .unwrap()
                .entries
                .len(),
            MAX_ENTRIES
        );
        // Over the byte cap, before any parsing.
        let big = vec![0u8; MAX_LIST_BYTES + 1];
        assert!(err_of(&big).contains("larger than 512 KiB"));
    }

    #[test]
    fn non_canonical_cbor_is_refused() {
        let l = sample();
        let body = encode_body(&l);
        // Sequence 7 written as a one-byte argument (0x18 0x07) instead of 0x07.
        let pos = body.windows(2).position(|w| w == [0x03, 0x07]).unwrap();
        let mut long = body.clone();
        long.splice(pos + 1..pos + 2, [0x18, 0x07]);
        assert!(err_of(&sign_body(&long, &SECRET)).contains("canonical"));
        // Map keys out of order: 2 before 1.
        let mut w = Writer::new();
        w.map(5)
            .uint(2)
            .uint(56)
            .uint(1)
            .uint(1)
            .uint(3)
            .uint(7)
            .uint(4)
            .uint(0)
            .uint(5)
            .array(0);
        assert!(err_of(&sign_body(&w.0, &SECRET)).contains("canonical"));
        // Unknown body key, and a missing one.
        let mut w = Writer::new();
        w.map(6)
            .uint(1)
            .uint(1)
            .uint(2)
            .uint(56)
            .uint(3)
            .uint(7)
            .uint(4)
            .uint(0)
            .uint(5)
            .array(0)
            .uint(6)
            .uint(0);
        assert!(err_of(&sign_body(&w.0, &SECRET)).contains("unknown field"));
        let mut w = Writer::new();
        w.map(4)
            .uint(1)
            .uint(1)
            .uint(2)
            .uint(56)
            .uint(3)
            .uint(7)
            .uint(5)
            .array(0);
        assert!(err_of(&sign_body(&w.0, &SECRET)).contains("missing"));
        // Envelope with a non-shortest length head for the body.
        let signed = sign(&l, &SECRET).unwrap();
        let Value::Array(items) = cbor::decode_bounded(&signed, MAX_LIST_BYTES, 3).unwrap() else {
            panic!()
        };
        let [Value::Bytes(b), Value::Bytes(s)] = items.as_slice() else {
            panic!()
        };
        let mut env = vec![0x82, 0x59];
        env.extend((b.len() as u16).to_be_bytes());
        env.extend(b);
        env.extend([0x58, 64]);
        env.extend(s);
        assert!(b.len() < 256, "test assumes a short body");
        assert!(err_of(&env).contains("canonical"));
        // Indefinite-length entry array.
        let mut w = Writer::new();
        w.map(5)
            .uint(1)
            .uint(1)
            .uint(2)
            .uint(56)
            .uint(3)
            .uint(7)
            .uint(4)
            .uint(0)
            .uint(5);
        let mut indef = w.0;
        indef.extend([0x9f, 0xff]);
        assert!(verify_with_key(&sign_body(&indef, &SECRET), &key()).is_err());
    }

    #[test]
    fn bad_symbols_and_text_are_refused() {
        for s in [
            "",
            "FOO BAR",
            "USD\u{20ae}",
            "F\u{0430}O",
            "(FOO)",
            "FOO/BAR",
            "a\"b",
            "12345",
            "bnb",
            "BNB",
            "ABCDEFGHIJKLMNOPQ",
            "FOO\n",
            "F:O",
        ] {
            let l = list(56, 1, vec![entry(0x11, s, 6)]);
            assert!(sign(&l, &SECRET).is_err(), "{s:?}");
            assert!(
                verify_with_key(&sign_body(&encode_body(&l), &SECRET), &key()).is_err(),
                "{s:?}"
            );
        }
        for s in [
            "1INCH",
            "BTC.b",
            "Cake-LP",
            "$WIF",
            "USD+",
            "a_b",
            "ABCDEFGHIJKLMNOP",
        ] {
            assert!(check_symbol(s).is_ok(), "{s:?}");
        }
        for (name, issuer) in [
            ("Foo\nWarning", "X"),
            (" Foo", "X"),
            ("Foo  Bar", "X"),
            ("Foo", ""),
            ("F\u{f6}o", "X"),
            ("Foo", "x".repeat(65).as_str()),
        ] {
            let mut e = entry(0x11, "FOO", 6);
            e.name = name.into();
            e.issuer = issuer.to_string();
            assert!(
                verify_with_key(
                    &sign_body(&encode_body(&list(56, 1, vec![e])), &SECRET),
                    &key()
                )
                .is_err(),
                "{name:?}"
            );
        }
        let mut e = entry(0x11, "FOO", 37);
        assert!(err_of(&sign_body(
            &encode_body(&list(56, 1, vec![e.clone()])),
            &SECRET
        ))
        .contains("decimals"));
        e.decimals = 36;
        assert!(sign(&list(56, 1, vec![e]), &SECRET).is_ok());
        assert!(sign(&list(56, 1, vec![entry(0, "ZERO", 6)]), &SECRET).is_err());
    }

    #[test]
    fn wrong_chain_and_ranges_are_refused() {
        for chain in [0, 1, 55, 57, 96, 98] {
            let l = list(chain, 1, vec![entry(0x11, "FOO", 6)]);
            assert!(
                err_of(&sign_body(&encode_body(&l), &SECRET)).contains(&format!("chain {chain}"))
            );
        }
        assert!(
            err_of(&sign_body(&encode_body(&list(56, 0, vec![])), &SECRET)).contains("sequence")
        );
        assert!(err_of(&sign_body(
            &encode_body(&list(56, MAX_SEQUENCE + 1, vec![])),
            &SECRET
        ))
        .contains("sequence"));
        assert!(sign(&list(56, MAX_SEQUENCE, vec![]), &SECRET).is_ok());
        let mut l = list(56, 1, vec![]);
        l.issued_at = MAX_ISSUED_AT + 1;
        assert!(err_of(&sign_body(&encode_body(&l), &SECRET)).contains("issue date"));
        // Version 2 is refused.
        let mut body = encode_body(&list(56, 1, vec![]));
        assert_eq!(&body[..3], [0xa5, 0x01, 0x01]);
        body[2] = 0x02;
        assert!(err_of(&sign_body(&body, &SECRET)).contains("version"));
    }

    #[test]
    fn load_for_chain_ignores_the_other_chain() {
        let main = sign(&sample(), &SECRET).unwrap();
        assert!(load_for_chain(Some(&main), 56, &key()).unwrap().is_some());
        assert!(load_for_chain(Some(&main), 97, &key()).unwrap().is_none());
        assert!(load_for_chain(None, 56, &key()).unwrap().is_none());
        let mut bad = main.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(load_for_chain(Some(&bad), 97, &key()).is_err());
    }

    /// Frames from the maintainer tool's encoder decode with the app's
    /// decoder back to the signed bytes, at the size of a real list.
    #[test]
    fn ur_round_trip_at_realistic_size() {
        let entries: Vec<TokenEntry> = (0..700u32)
            .map(|i| {
                let mut a = [0x42u8; 20];
                a[16..].copy_from_slice(&i.to_be_bytes());
                TokenEntry {
                    address: a,
                    symbol: format!("TKN{i}on"),
                    decimals: 18,
                    name: format!("Example Corp Class A {i} Tokenized Stock"),
                    issuer: "Example Markets".into(),
                }
            })
            .collect();
        let signed = sign(&list(56, 2, entries), &SECRET).unwrap();
        let frames = ur_frames(&signed, 400).unwrap();
        assert_eq!(
            frames.len(),
            2 * signed.len().div_ceil(400),
            "{} bytes",
            signed.len()
        );
        let dec = crate::ur_io::UrDecoder::new();
        // The frames loop on the maintainer's screen. The camera misses every
        // third one on the first pass and catches up on the second.
        let mut done = false;
        let first = frames
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 3 != 1)
            .map(|(_, f)| f);
        for f in first.chain(frames.iter()) {
            if dec.receive(f.clone()).unwrap().complete {
                done = true;
                break;
            }
        }
        assert!(done, "{} bytes, {} frames", signed.len(), frames.len());
        let r = dec.result().unwrap();
        assert_eq!(r.ur_type, UR_TOKEN_LIST);
        assert_eq!(r.cbor, signed);
        // A single-part list.
        let small = sign(&sample(), &SECRET).unwrap();
        let frames = ur_frames(&small, 2000).unwrap();
        assert_eq!(frames.len(), 1);
        assert!(frames[0].starts_with("ur:bunker-token-list/"));
        // More parts than the app accepts: refused at build time.
        assert!(ur_frames(&vec![0u8; 2049 * 100], 100)
            .unwrap_err()
            .message()
            .contains("above the app's limit"));
    }
}
