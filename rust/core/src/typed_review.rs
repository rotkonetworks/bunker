//! What the review screen shows for EIP-712 typed data.
//!
//! A typed-data signature sends no transaction, but whoever holds it can use
//! it later (a permit, an order), so the rules are the same as for contract
//! calls: show everything or refuse. In order:
//!
//! 1. A built-in handler for EIP-2612 `Permit(address owner,address
//!    spender,uint256 value,uint256 nonce,uint256 deadline)` on any token
//!    contract (the domain's `verifyingContract`).
//! 2. ERC-7730 `eip712` descriptors, vendored from the clear-signing registry
//!    or written for Bunker (`erc7730/local/`, CC0). A descriptor applies only
//!    when the domain's `chainId` and `verifyingContract` are one of its
//!    deployments, its `context.eip712.domain` values (name, version) equal
//!    the domain's, and the `encodeType` of the message's primary type,
//!    recomputed from the message's own `types`, equals the format key
//!    (parsed and re-encoded here; the descriptor's text is never trusted).
//! 3. Anything else is refused: "Bunker can't show this typed data, so it
//!    won't sign it." There is no raw-JSON fallback.
//!
//! Every leaf of the message and of the domain is either shown by a field or
//! listed in the details with its path (`details[0].nonce`, `domain.name`).
//! The domain's chain is the review's chain; its `verifyingContract` is the
//! "Contract" (or "Token") field.
//!
//! ERC-7730 subset for `eip712` descriptors (anything else refuses the
//! descriptor's format): formats `raw`, `addressName`, `tokenAmount`,
//! `amount`, `date` (timestamp); paths of member names, `[i]` and `[]`
//! (iteration, also as a group path), `#.`, `@.to` (the verifying contract)
//! and `@.from` (the signing account); `visible` absent, `always`,
//! `optional` and `never`; groups with only `path` and `fields`.

use std::sync::OnceLock;

use serde_json::{Map, Value as JsonValue};

use crate::display::{near_unlimited, FieldKind, ReviewField, Tokens, UNKNOWN_CONTRACT_WARNING};
use crate::eip712::{Atomic, FieldType, TypedData, Types, Value};
use crate::erc7730::{self, format_date_of, hex, parse_address, parse_u256, threshold_warning};
use crate::error::{BunkerError, Result};
use crate::keys::checksum_address;
use crate::uint::U256;

/// The refusal for typed data that no handler shows.
pub const CANNOT_SHOW: &str = "Bunker can't show this typed data, so it won't sign it.";

fn refuse(why: impl std::fmt::Display) -> BunkerError {
    BunkerError::cannot_display(format!("{CANNOT_SHOW} ({why}.)"))
}

/// `encodeType` of the EIP-2612 permit.
pub const PERMIT_2612: &str =
    "Permit(address owner,address spender,uint256 value,uint256 nonce,uint256 deadline)";

/// What a typed-data review shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedDisplay {
    pub title: String,
    pub fields: Vec<ReviewField>,
    pub details: Vec<ReviewField>,
    pub warnings: Vec<String>,
    /// The prominent off-chain notice.
    pub notice: String,
}

/// A render plus the concrete paths its shown fields cover (for tests).
struct Rendered {
    display: TypedDisplay,
    #[cfg_attr(not(test), allow(dead_code))]
    covered: Vec<String>,
}

/// Describe typed data whose domain chain is `chain_id` (already checked by
/// the caller) for the signing account `from`.
pub fn describe(
    td: &TypedData,
    chain_id: u64,
    from: &[u8; 20],
    tokens: &Tokens,
) -> Result<TypedDisplay> {
    Ok(render(td, chain_id, from, tokens)?.display)
}

fn render(td: &TypedData, chain_id: u64, from: &[u8; 20], tokens: &Tokens) -> Result<Rendered> {
    let contract = td
        .domain
        .verifying_contract
        .ok_or_else(|| refuse("the domain names no verifyingContract"))?;
    let mut r = if td.encode_type() == PERMIT_2612 {
        permit_2612(td, chain_id, &contract, from, tokens)?
    } else {
        let (d, f) = find(chain_id, &contract, td)?.ok_or_else(|| {
            refuse(format_args!(
                "no descriptor for {} on {}",
                td.primary_type,
                checksum_address(&contract)
            ))
        })?;
        render_descriptor(d, f, td, chain_id, &contract, from, tokens)?
    };
    // The domain: the chain is the review's, the contract a field; the rest
    // goes to the details.
    r.covered.push("domain.chainId".into());
    r.covered.push("domain.verifyingContract".into());
    let mut details = Vec::new();
    for leaf in crate::eip712::leaves(&td.domain_value) {
        let path = format!("domain.{}", leaf.path);
        if !r.covered.contains(&path) {
            details.push(ReviewField::new(
                &path,
                detail_text(leaf.value, from),
                FieldKind::Raw,
            ));
        }
    }
    details.push(ReviewField::new(
        "Primary type",
        td.primary_type.clone(),
        FieldKind::Raw,
    ));
    details.push(ReviewField::new(
        "Domain hash",
        hex(&td.domain_separator),
        FieldKind::Raw,
    ));
    details.push(ReviewField::new(
        "Message hash",
        hex(&td.message_hash),
        FieldKind::Raw,
    ));
    r.display.details.extend(details);
    r.display.warnings.extend(tokens.take_warnings());
    Ok(r)
}

/// The off-chain notice: names the spender when the message has a top-level
/// `spender` address.
fn notice(td: &TypedData) -> String {
    let spender = match &td.message {
        Value::Struct(ms) => ms.iter().find_map(|(n, v)| match (n.as_str(), v) {
            ("spender", Value::Address(a)) => Some(*a),
            _ => None,
        }),
        _ => None,
    };
    match spender {
        Some(s) => format!(
            "Off-chain signature. Signing this can let {} take tokens from this account later, without another \
             approval or transaction.",
            checksum_address(&s)
        ),
        None => "Off-chain signature. Nothing is sent now, but this signature can be used later to move funds from \
                 this account, without another approval or transaction."
            .into(),
    }
}

// ---- values -------------------------------------------------------------------------

fn address_text(a: &[u8; 20], from: &[u8; 20]) -> (String, FieldKind) {
    if a == from {
        (
            format!("{} (this account)", checksum_address(a)),
            FieldKind::Raw,
        )
    } else if *a == [0; 20] {
        (
            format!("{} (zero address)", checksum_address(a)),
            FieldKind::Raw,
        )
    } else {
        (checksum_address(a), FieldKind::Address)
    }
}

fn int_text(neg: bool, u: &U256) -> String {
    format!("{}{}", if neg { "-" } else { "" }, u.to_dec_string())
}

/// A raw value for a `raw` field or the details. Strings were checked
/// printable by the parser.
fn raw_text(v: &Value, from: &[u8; 20]) -> (String, FieldKind) {
    match v {
        Value::Address(a) => address_text(a, from),
        Value::Bool(b) => (b.to_string(), FieldKind::Raw),
        Value::Uint(u) => (u.to_dec_string(), FieldKind::Raw),
        Value::Int(n, u) => (int_text(*n, u), FieldKind::Raw),
        Value::FixedBytes(b) => (hex(b), FieldKind::Raw),
        Value::Bytes(b) if b.is_empty() => ("empty (0 bytes)".into(), FieldKind::Raw),
        Value::Bytes(b) if b.len() <= erc7730::MAX_DETAIL_BYTES => {
            (format!("{} ({} bytes)", hex(b), b.len()), FieldKind::Raw)
        }
        Value::Bytes(b) => (
            format!(
                "{}... ({} bytes, first {} shown)",
                hex(&b[..erc7730::MAX_DETAIL_BYTES]),
                b.len(),
                erc7730::MAX_DETAIL_BYTES
            ),
            FieldKind::Raw,
        ),
        Value::String(s) if s.is_empty() => ("empty text".into(), FieldKind::Raw),
        Value::String(s) => (s.clone(), FieldKind::Raw),
        Value::Struct(_) | Value::Array(_) => ("(nested value)".into(), FieldKind::Raw),
    }
}

fn detail_text(v: Option<&Value>, from: &[u8; 20]) -> String {
    match v {
        None => "empty list".into(),
        Some(v) => raw_text(v, from).0,
    }
}

fn member<'a>(td: &'a TypedData, name: &str) -> Result<&'a Value> {
    match &td.message {
        Value::Struct(ms) => ms.iter().find(|(n, _)| n == name).map(|(_, v)| v),
        _ => None,
    }
    .ok_or_else(|| BunkerError::internal("Typed data member missing."))
}

// ---- EIP-2612 permit ------------------------------------------------------------------

fn permit_2612(
    td: &TypedData,
    chain_id: u64,
    token: &[u8; 20],
    from: &[u8; 20],
    tokens: &Tokens,
) -> Result<Rendered> {
    let (
        Value::Address(owner),
        Value::Address(spender),
        Value::Uint(value),
        Value::Uint(nonce),
        Value::Uint(deadline),
    ) = (
        member(td, "owner")?,
        member(td, "spender")?,
        member(td, "value")?,
        member(td, "nonce")?,
        member(td, "deadline")?,
    )
    else {
        return Err(BunkerError::internal(
            "Permit members have unexpected types.",
        ));
    };
    let info = tokens.info(chain_id, token);
    let mut warnings = Vec::new();
    if info.is_none() {
        warnings.push(UNKNOWN_CONTRACT_WARNING.to_string());
    }
    let unlimited = value.top_bit();
    let allowance = if unlimited {
        "Unlimited".to_string()
    } else {
        match &info {
            Some(t) => t.amount(value),
            None => format!("{} (raw units of an unknown token)", value.to_dec_string()),
        }
    };
    if unlimited {
        warnings.push("Unlimited permit: the spender can move all of this token from this account, now and later.".into());
    } else if near_unlimited(value, info.as_ref().map(|t| t.decimals)) {
        warnings.push(
            "Near-unlimited permit: the amount is far more than any real balance, so the spender can move all of this \
             token from this account, now and later."
                .into(),
        );
    } else if !value.is_zero() {
        warnings.push(
            "The spender will be able to move this amount of the token from this account.".into(),
        );
    }
    if owner != from {
        warnings.push(format!(
            "The permit's owner is {}, not this account ({}). A permit works only when its owner signs it, so this \
             request is not what it seems.",
            checksum_address(owner),
            checksum_address(from)
        ));
    }
    let token_label = match &info {
        Some(t) => t.label(token),
        None => format!("Unknown token {}", checksum_address(token)),
    };
    let (owner_text, owner_kind) = address_text(owner, from);
    let deadline_text = if deadline.top_bit()
        || format_date_of(deadline, 256).ends_with("(not a date before the year 10000)")
    {
        format!("never expires ({})", deadline.to_dec_string())
    } else {
        format_date_of(deadline, 256)
    };
    let fields = vec![
        ReviewField::new("Token", token_label, FieldKind::Raw),
        ReviewField::new("Owner", owner_text, owner_kind),
        ReviewField::new("Spender", checksum_address(spender), FieldKind::Address),
        ReviewField::new("Allowance", allowance, FieldKind::TokenAmount),
        ReviewField::new("Valid until", deadline_text, FieldKind::Raw),
        ReviewField::new("Permit nonce", nonce.to_dec_string(), FieldKind::Raw),
    ];
    let what = info
        .as_ref()
        .map(|t| t.symbol.clone())
        .unwrap_or_else(|| "tokens".into());
    let notice = if value.is_zero() {
        format!(
            "Off-chain signature. Signing this sets the allowance of {} for {what} to zero once anyone submits it.",
            checksum_address(spender)
        )
    } else {
        format!(
            "Off-chain signature. Signing this can let {} take {what} from this account later, without another \
             approval or transaction.",
            checksum_address(spender)
        )
    };
    Ok(Rendered {
        display: TypedDisplay {
            title: if value.is_zero() {
                "Permit: revoke token allowance"
            } else {
                "Permit token spending"
            }
            .into(),
            fields,
            details: Vec::new(),
            warnings,
            notice,
        },
        covered: ["owner", "spender", "value", "nonce", "deadline"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
    })
}

// ---- descriptors ----------------------------------------------------------------------

/// Vendored and local `eip712` descriptors. Include-only files are listed so
/// that `includes` resolves.
const EIP712_FILES: &[(&str, &str)] = &[
    (
        "uniswap--common-eip712-uniswap.json",
        include_str!("../erc7730/descriptors/uniswap--common-eip712-uniswap.json"),
    ),
    (
        "uniswap--eip712-uniswap-permit2.json",
        include_str!("../erc7730/descriptors/uniswap--eip712-uniswap-permit2.json"),
    ),
    (
        "1inch--eip712-1inch-limit-order.json",
        include_str!("../erc7730/descriptors/1inch--eip712-1inch-limit-order.json"),
    ),
    (
        "1inch--eip712-AggregationRouterV6.json",
        include_str!("../erc7730/descriptors/1inch--eip712-AggregationRouterV6.json"),
    ),
    // Bunker's own (erc7730/local/, CC0). PancakeSwap's Permit2: BSC row of
    // https://developer.pancakeswap.finance/contracts/permit2/addresses
    // (fetched 2026-11-26). Its DOMAIN_SEPARATOR() on chain 56 equals
    // hashStruct(EIP712Domain{name: "Permit2", chainId: 56,
    // verifyingContract}) (0x024cdb51...). Chain 97: the "BSC testnet" row
    // of the same page (fetched 2026-11-27), the same address; its
    // DOMAIN_SEPARATOR() on chain 97 equals the hash of the domain with
    // chainId 97 (0xdf608d70...). The display section is the registry's
    // Uniswap Permit2 one.
    (
        PANCAKE_PERMIT2,
        include_str!("../erc7730/local/pancakeswap--eip712-Permit2.json"),
    ),
];

const PANCAKE_PERMIT2: &str = "pancakeswap--eip712-Permit2.json";

/// Files of [`EIP712_FILES`] in `erc7730/local/`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const LOCAL_EIP712_FILES: &[&str] = &[PANCAKE_PERMIT2];

pub struct Descriptor {
    pub file: &'static str,
    pub owner: String,
    pub contract_name: Option<String>,
    pub deployments: Vec<(u64, [u8; 20])>,
    /// `context.eip712.domain` constraints.
    pub domain_name: Option<String>,
    pub domain_version: Option<String>,
    pub formats: Vec<Format>,
    root: JsonValue,
}

pub struct Format {
    /// The `display.formats` key.
    pub key: String,
    pub types: Types,
    pub primary: String,
    pub type_hash: [u8; 32],
}

static REGISTRY: OnceLock<std::result::Result<Vec<Descriptor>, String>> = OnceLock::new();

/// All `eip712` descriptors.
pub fn descriptors() -> Result<&'static [Descriptor]> {
    REGISTRY
        .get_or_init(load)
        .as_deref()
        .map_err(|e| BunkerError::internal(format!("EIP-712 descriptors failed to load: {e}")))
}

fn load() -> std::result::Result<Vec<Descriptor>, String> {
    let mut parsed = Vec::new();
    for (name, text) in EIP712_FILES {
        let v: JsonValue = serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))?;
        let schema = v.get("$schema").and_then(JsonValue::as_str).unwrap_or("");
        if !schema.ends_with("erc7730-v2.schema.json") {
            return Err(format!("{name}: schema {schema:?} is not ERC-7730 line 2"));
        }
        parsed.push((*name, v));
    }
    let mut out: Vec<Descriptor> = Vec::new();
    for (name, v) in &parsed {
        if v.get("display").is_none() {
            continue; // include-only
        }
        let root = erc7730::resolve_includes(name, v, &parsed, 0)?;
        out.push(build(name, root).map_err(|e| format!("{name}: {e}"))?);
    }
    let mut seen = std::collections::HashSet::new();
    for d in &out {
        for dep in &d.deployments {
            for f in &d.formats {
                if !seen.insert((*dep, f.type_hash)) {
                    return Err(format!(
                        "{}: {} on {dep:?} is bound by two descriptors",
                        d.file, f.primary
                    ));
                }
            }
        }
    }
    Ok(out)
}

fn build(file: &'static str, root: JsonValue) -> std::result::Result<Descriptor, String> {
    let ctx = root
        .get("context")
        .and_then(JsonValue::as_object)
        .ok_or("no context")?;
    if let Some(k) = ctx.keys().find(|k| *k != "eip712" && *k != "$id") {
        return Err(format!("context key {k} is not supported"));
    }
    let e = ctx
        .get("eip712")
        .and_then(JsonValue::as_object)
        .ok_or("no context.eip712")?;
    if let Some(k) = e.keys().find(|k| *k != "deployments" && *k != "domain") {
        // domainSeparator, schemas, and anything newer.
        return Err(format!("context.eip712.{k} is not supported"));
    }
    let mut deployments = Vec::new();
    for d in e
        .get("deployments")
        .and_then(JsonValue::as_array)
        .ok_or("no deployments")?
    {
        let chain = d
            .get("chainId")
            .and_then(JsonValue::as_u64)
            .ok_or("deployment without chainId")?;
        let addr = d
            .get("address")
            .and_then(JsonValue::as_str)
            .and_then(parse_address)
            .ok_or("deployment without a valid address")?;
        deployments.push((chain, addr));
    }
    if deployments.is_empty() {
        return Err("no deployments".into());
    }
    let (mut domain_name, mut domain_version) = (None, None);
    if let Some(dom) = e.get("domain") {
        for (k, v) in dom.as_object().ok_or("domain is not an object")? {
            let s = v
                .as_str()
                .ok_or_else(|| format!("domain.{k} is not a string"))?
                .to_string();
            match k.as_str() {
                "name" => domain_name = Some(s),
                "version" => domain_version = Some(s),
                other => return Err(format!("domain constraint {other} is not supported")),
            }
        }
    }
    let owner = root
        .pointer("/metadata/owner")
        .and_then(JsonValue::as_str)
        .ok_or("no metadata.owner")?
        .to_string();
    let contract_name = root
        .pointer("/metadata/contractName")
        .and_then(JsonValue::as_str)
        .map(str::to_string);
    let mut formats = Vec::new();
    for key in root
        .pointer("/display/formats")
        .and_then(JsonValue::as_object)
        .ok_or("no display.formats")?
        .keys()
    {
        let types = Types::from_encode_type(key).map_err(|e| format!("format key {key}: {e}"))?;
        let primary = types.0[0].name.clone();
        let type_hash = types.type_hash(&primary);
        if formats.iter().any(|f: &Format| f.type_hash == type_hash) {
            return Err(format!("two formats for {primary}"));
        }
        formats.push(Format {
            key: key.clone(),
            types,
            primary,
            type_hash,
        });
    }
    Ok(Descriptor {
        file,
        owner,
        contract_name,
        deployments,
        domain_name,
        domain_version,
        formats,
        root,
    })
}

/// The descriptor and format for this message, if one is bound to its
/// deployment and type. A bound descriptor whose domain constraint differs is
/// a refusal, not a miss.
fn find(
    chain_id: u64,
    contract: &[u8; 20],
    td: &TypedData,
) -> Result<Option<(&'static Descriptor, &'static Format)>> {
    let th = td.types.type_hash(&td.primary_type);
    for d in descriptors()? {
        if !d.deployments.contains(&(chain_id, *contract)) {
            continue;
        }
        let Some(f) = d.formats.iter().find(|f| f.type_hash == th) else {
            continue;
        };
        for (what, want, got) in [
            ("name", &d.domain_name, &td.domain.name),
            ("version", &d.domain_version, &td.domain.version),
        ] {
            if let Some(w) = want {
                if got.as_ref() != Some(w) {
                    return Err(refuse(format_args!(
                        "the domain {what} is {}, but {}'s descriptor requires \"{w}\"",
                        got.as_ref()
                            .map(|g| format!("\"{g}\""))
                            .unwrap_or_else(|| "missing".into()),
                        d.owner
                    )));
                }
            }
        }
        return Ok(Some((d, f)));
    }
    Ok(None)
}

// ---- descriptor paths -----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Seg {
    Name(String),
    Index(i64),
    /// `[]`: every element.
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Path {
    /// `@.to`: the verifying contract.
    To,
    /// `@.from`: the signing account.
    From,
    Message(Vec<Seg>),
}

fn parse_path(p: &str) -> std::result::Result<Path, String> {
    match p {
        "@.to" => return Ok(Path::To),
        "@.from" => return Ok(Path::From),
        _ => {}
    }
    if p.starts_with('@') || p.starts_with('$') {
        return Err(format!("path {p} is not supported"));
    }
    Ok(Path::Message(parse_segments(
        p.strip_prefix("#.").unwrap_or(p),
    )?))
}

fn parse_segments(rel: &str) -> std::result::Result<Vec<Seg>, String> {
    let mut segs = Vec::new();
    for part in rel.split('.') {
        let (name, mut rest) = match part.find('[') {
            Some(i) => (&part[..i], &part[i..]),
            None => (part, ""),
        };
        if !name.is_empty() {
            if !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
            {
                return Err(format!("path {rel} is not supported"));
            }
            segs.push(Seg::Name(name.to_string()));
        } else if rest.is_empty() {
            return Err(format!("path {rel} is not supported"));
        }
        while !rest.is_empty() {
            let close = rest
                .find(']')
                .ok_or_else(|| format!("path {rel} is not supported"))?;
            if !rest.starts_with('[') {
                return Err(format!("path {rel} is not supported"));
            }
            let inner = &rest[1..close];
            if inner.is_empty() {
                segs.push(Seg::All);
            } else {
                let digits = inner.strip_prefix('-').unwrap_or(inner);
                if digits.is_empty()
                    || digits.len() > 4
                    || !digits.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(format!("path {rel} uses a slice, which is not supported"));
                }
                segs.push(Seg::Index(
                    inner
                        .parse()
                        .map_err(|_| format!("path {rel} is not supported"))?,
                ));
            }
            rest = &rest[close + 1..];
        }
    }
    if !matches!(segs.first(), Some(Seg::Name(_))) {
        return Err(format!("path {rel} is not supported"));
    }
    Ok(segs)
}

/// The type at `segs` from the primary type.
fn path_type(f: &Format, segs: &[Seg]) -> std::result::Result<FieldType, String> {
    let mut cur = FieldType::Struct(f.primary.clone());
    for s in segs {
        cur = match (s, &cur) {
            (Seg::Name(n), FieldType::Struct(st)) => f
                .types
                .get(st)
                .and_then(|d| d.fields.iter().find(|x| x.name == *n))
                .map(|x| x.ty.clone())
                .ok_or_else(|| format!("member {n} is not in {st}"))?,
            (Seg::Index(_) | Seg::All, FieldType::Array(t, _)) => (**t).clone(),
            _ => return Err("a path does not match the message type".into()),
        };
    }
    Ok(cur)
}

fn iterations(segs: &[Seg]) -> usize {
    segs.iter().filter(|s| **s == Seg::All).count()
}

/// Resolve `segs` against the message, `[]` taking the indices of `binding`
/// in order. Returns the value and its concrete path (`details[1].amount`).
fn resolve<'a>(msg: &'a Value, segs: &[Seg], binding: &[usize]) -> Result<(&'a Value, String)> {
    let mismatch = || refuse("a descriptor path does not match the message");
    let mut v = msg;
    let mut at = String::new();
    let mut b = binding.iter();
    for s in segs {
        v = match (s, v) {
            (Seg::Name(n), Value::Struct(ms)) => {
                at = if at.is_empty() {
                    n.clone()
                } else {
                    format!("{at}.{n}")
                };
                ms.iter()
                    .find(|(k, _)| k == n)
                    .map(|(_, x)| x)
                    .ok_or_else(mismatch)?
            }
            (Seg::Index(i), Value::Array(xs)) => {
                let len = xs.len() as i64;
                let idx = if *i < 0 { len + i } else { *i };
                if idx < 0 || idx >= len {
                    return Err(refuse("a descriptor path points past the end of an array"));
                }
                at = format!("{at}[{idx}]");
                &xs[idx as usize]
            }
            (Seg::All, Value::Array(xs)) => {
                let i = *b.next().ok_or_else(mismatch)?;
                at = format!("{at}[{i}]");
                xs.get(i).ok_or_else(mismatch)?
            }
            _ => return Err(mismatch()),
        };
    }
    Ok((v, at))
}

/// Every binding of the `[]` segments of `segs` (one empty binding if none).
fn bindings(msg: &Value, segs: &[Seg]) -> Result<Vec<Vec<usize>>> {
    let mut out = vec![Vec::new()];
    for (k, s) in segs.iter().enumerate() {
        if *s != Seg::All {
            continue;
        }
        let mut next = Vec::new();
        for b in &out {
            let (v, _) = resolve(msg, &segs[..k], b)?;
            let Value::Array(xs) = v else {
                return Err(refuse("a descriptor iterates over a non-array"));
            };
            for i in 0..xs.len() {
                let mut nb = b.clone();
                nb.push(i);
                next.push(nb);
            }
        }
        out = next;
    }
    Ok(out)
}

// ---- field plans ----------------------------------------------------------------------

#[derive(Debug, Clone)]
enum TokenRef {
    Path(Path),
    Const([u8; 20]),
}

#[derive(Debug, Clone)]
enum Fmt {
    Raw,
    AddressName {
        sender: Vec<[u8; 20]>,
        token: bool,
    },
    TokenAmount {
        token: TokenRef,
        native: Vec<[u8; 20]>,
        threshold: Option<U256>,
        message: String,
    },
    Amount {
        threshold: Option<U256>,
        message: String,
    },
    /// Bit width of the member, to recognise its all-ones "never" value.
    Date {
        bits: u16,
    },
}

#[derive(Debug, Clone)]
struct FieldPlan {
    label: String,
    path: Path,
    /// None for `visible: never`.
    format: Option<Fmt>,
}

#[derive(Debug, Clone)]
enum Plan {
    Field(FieldPlan),
    /// An iterated group: its members are rendered element by element.
    Group {
        prefix: Vec<Seg>,
        fields: Vec<FieldPlan>,
    },
}

const FIELD_KEYS: &[&str] = &["path", "label", "format", "params", "visible", "$id"];

fn str_param<'a>(
    params: &'a Map<String, JsonValue>,
    k: &str,
) -> std::result::Result<Option<&'a str>, String> {
    match params.get(k) {
        None => Ok(None),
        Some(JsonValue::String(s)) => Ok(Some(s)),
        Some(_) => Err(format!("parameter {k} is not a string")),
    }
}

fn constant_address(root: &JsonValue, v: &JsonValue) -> std::result::Result<[u8; 20], String> {
    let s = v.as_str().ok_or("address constant is not a string")?;
    let s = match s.strip_prefix("$.metadata.constants.") {
        Some(name) => root
            .pointer("/metadata/constants")
            .and_then(|c| c.get(name))
            .and_then(JsonValue::as_str)
            .ok_or_else(|| format!("constant {name} is not defined"))?,
        None => s,
    };
    parse_address(s).ok_or_else(|| format!("{s} is not an address"))
}

fn address_list(
    root: &JsonValue,
    v: Option<&JsonValue>,
) -> std::result::Result<Vec<[u8; 20]>, String> {
    match v {
        None => Ok(Vec::new()),
        Some(JsonValue::Array(a)) => a.iter().map(|x| constant_address(root, x)).collect(),
        Some(x) => Ok(vec![constant_address(root, x)?]),
    }
}

fn threshold(v: Option<&JsonValue>) -> std::result::Result<Option<U256>, String> {
    match v {
        None => Ok(None),
        Some(JsonValue::String(s)) => parse_u256(s)
            .map(Some)
            .ok_or_else(|| format!("bad threshold {s}")),
        Some(JsonValue::Number(n)) => n
            .as_u64()
            .map(|x| Some(U256::from_u64(x)))
            .ok_or_else(|| "bad threshold".into()),
        Some(_) => Err("bad threshold".into()),
    }
}

fn uint_bits(t: &FieldType) -> Option<u16> {
    match t {
        FieldType::Atomic(Atomic::Uint(b)) => Some(*b),
        _ => None,
    }
}

fn is_address(t: &FieldType) -> bool {
    *t == FieldType::Atomic(Atomic::Address)
}

/// `prefix` is the group's path for a member of a group.
fn compile_field(
    d: &Descriptor,
    f: &Format,
    field: &JsonValue,
    prefix: Option<&[Seg]>,
) -> std::result::Result<FieldPlan, String> {
    let obj = field.as_object().ok_or("a field is not an object")?;
    if let Some(k) = obj.keys().find(|k| !FIELD_KEYS.contains(&k.as_str())) {
        return Err(format!("field key {k} is not supported"));
    }
    let path_str = obj
        .get("path")
        .and_then(JsonValue::as_str)
        .ok_or("a field has no path")?;
    let join = |p: &str| -> std::result::Result<Path, String> {
        match (prefix, p.starts_with(['#', '@', '$'])) {
            (Some(pre), false) => {
                let mut segs = pre.to_vec();
                segs.extend(parse_segments(p)?);
                Ok(Path::Message(segs))
            }
            _ => parse_path(p),
        }
    };
    let path = join(path_str)?;
    let leaf = match &path {
        Path::To | Path::From => FieldType::Atomic(Atomic::Address),
        Path::Message(segs) => path_type(f, segs).map_err(|e| format!("{path_str}: {e}"))?,
    };
    if let (Some(pre), Path::Message(segs)) = (prefix, &path) {
        if iterations(segs) != iterations(pre) {
            return Err(format!(
                "{path_str}: iteration inside an iterated group is not supported"
            ));
        }
    }
    let hidden = match obj.get("visible") {
        None => false,
        Some(JsonValue::String(s)) if s == "always" || s == "optional" => false,
        Some(JsonValue::String(s)) if s == "never" => true,
        Some(_) => return Err(format!("{path_str}: visibility rule is not supported")),
    };
    let label = obj
        .get("label")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();
    if hidden {
        return Ok(FieldPlan {
            label,
            path,
            format: None,
        });
    }
    if label.is_empty() {
        return Err(format!("{path_str}: shown field has no label"));
    }
    let fmt = obj
        .get("format")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| format!("{path_str}: shown field has no format"))?;
    let empty = Map::new();
    let params = match obj.get("params") {
        None => &empty,
        Some(JsonValue::Object(p)) => p,
        Some(_) => return Err("params is not an object".into()),
    };
    let allowed: &[&str] = match fmt {
        "raw" => &[],
        "date" => &["encoding"],
        "addressName" => &["types", "sources", "senderAddress"],
        "tokenAmount" => &[
            "tokenPath",
            "token",
            "nativeCurrencyAddress",
            "threshold",
            "message",
        ],
        "amount" => &["threshold", "message"],
        other => return Err(format!("format {other} is not supported")),
    };
    if let Some(k) = params.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(format!(
            "{path_str}: parameter {k} of format {fmt} is not supported"
        ));
    }
    let need_uint = || {
        uint_bits(&leaf)
            .ok_or_else(|| format!("{path_str}: format {fmt} needs an unsigned integer"))
    };
    let format = match fmt {
        "raw" => {
            if !matches!(leaf, FieldType::Atomic(_)) {
                return Err(format!(
                    "{path_str}: raw display of a struct or array is not supported"
                ));
            }
            Fmt::Raw
        }
        "addressName" => {
            if !is_address(&leaf) {
                return Err(format!("{path_str}: addressName needs an address"));
            }
            let token = match params.get("types") {
                None => false,
                Some(JsonValue::Array(a)) => a.iter().any(|t| t.as_str() == Some("token")),
                Some(_) => return Err("types is not an array".into()),
            };
            Fmt::AddressName {
                sender: address_list(&d.root, params.get("senderAddress"))?,
                token,
            }
        }
        "tokenAmount" => {
            need_uint()?;
            let token = match (str_param(params, "tokenPath")?, params.get("token")) {
                (Some(p), None) => {
                    let tp = join(p)?;
                    match &tp {
                        Path::To => {}
                        Path::From => return Err(format!("token path {p} is not supported")),
                        Path::Message(segs) => {
                            if !is_address(&path_type(f, segs).map_err(|e| format!("{p}: {e}"))?) {
                                return Err(format!("token path {p} is not an address"));
                            }
                            let fi = match &path {
                                Path::Message(s) => iterations(s),
                                _ => 0,
                            };
                            if iterations(segs) > fi {
                                return Err(format!(
                                    "token path {p} iterates more than its amount"
                                ));
                            }
                        }
                    }
                    TokenRef::Path(tp)
                }
                (None, Some(c)) => TokenRef::Const(constant_address(&d.root, c)?),
                _ => {
                    return Err(format!(
                        "{path_str}: tokenAmount needs exactly one of tokenPath and token"
                    ))
                }
            };
            Fmt::TokenAmount {
                token,
                native: address_list(&d.root, params.get("nativeCurrencyAddress"))?,
                threshold: threshold(params.get("threshold"))?,
                message: str_param(params, "message")?
                    .unwrap_or("Unlimited")
                    .to_string(),
            }
        }
        "amount" => {
            need_uint()?;
            Fmt::Amount {
                threshold: threshold(params.get("threshold"))?,
                message: str_param(params, "message")?.unwrap_or("All").to_string(),
            }
        }
        "date" => {
            let bits = need_uint()?;
            if str_param(params, "encoding")? != Some("timestamp") {
                return Err(format!("{path_str}: only timestamp dates are supported"));
            }
            Fmt::Date { bits }
        }
        _ => unreachable!("checked above"),
    };
    Ok(FieldPlan {
        label,
        path,
        format: Some(format),
    })
}

fn compile(d: &Descriptor, f: &Format) -> std::result::Result<Vec<Plan>, String> {
    let spec = d
        .root
        .pointer("/display/formats")
        .and_then(|x| x.get(&f.key))
        .and_then(JsonValue::as_object)
        .ok_or("format entry missing")?;
    if let Some(k) = spec
        .keys()
        .find(|k| !["$id", "intent", "interpolatedIntent", "fields"].contains(&k.as_str()))
    {
        return Err(format!("format key {k} is not supported"));
    }
    if !spec.get("intent").is_some_and(JsonValue::is_string) {
        return Err("intent is missing or not a plain string".into());
    }
    let mut plans = Vec::new();
    for x in spec
        .get("fields")
        .and_then(JsonValue::as_array)
        .ok_or("no fields")?
    {
        match x.get("fields") {
            None => plans.push(Plan::Field(compile_field(d, f, x, None)?)),
            Some(inner) => {
                let obj = x.as_object().ok_or("a field is not an object")?;
                if let Some(k) = obj.keys().find(|k| *k != "path" && *k != "fields") {
                    return Err(format!("field group key {k} is not supported"));
                }
                let gp = obj
                    .get("path")
                    .and_then(JsonValue::as_str)
                    .ok_or("field group without a path")?;
                let Path::Message(prefix) = parse_path(gp)? else {
                    return Err(format!("field group path {gp} is not supported"));
                };
                path_type(f, &prefix).map_err(|e| format!("{gp}: {e}"))?;
                let mut fields = Vec::new();
                for y in inner.as_array().ok_or("group fields is not an array")? {
                    if y.get("fields").is_some() {
                        return Err("nested field groups are not supported".into());
                    }
                    fields.push(compile_field(d, f, y, Some(&prefix))?);
                }
                plans.push(Plan::Group { prefix, fields });
            }
        }
    }
    let shown = plans.iter().any(|p| match p {
        Plan::Field(x) => x.format.is_some(),
        Plan::Group { fields, .. } => fields.iter().any(|x| x.format.is_some()),
    });
    if !shown {
        return Err("no field is shown".into());
    }
    Ok(plans)
}

/// Whether each format of a descriptor is supported, with the reason if not.
pub fn support_report(d: &Descriptor) -> Vec<(String, std::result::Result<(), String>)> {
    d.formats
        .iter()
        .map(|f| (f.primary.clone(), compile(d, f).map(|_| ())))
        .collect()
}

// ---- descriptor rendering -------------------------------------------------------------

struct Ctx<'a> {
    td: &'a TypedData,
    chain_id: u64,
    contract: [u8; 20],
    from: [u8; 20],
    tokens: &'a Tokens<'a>,
}

impl Ctx<'_> {
    fn value_at(&self, path: &Path, binding: &[usize]) -> Result<(Value, Option<String>)> {
        match path {
            Path::To => Ok((Value::Address(self.contract), None)),
            Path::From => Ok((Value::Address(self.from), None)),
            Path::Message(segs) => {
                let (v, at) = resolve(
                    &self.td.message,
                    segs,
                    &binding[..iterations(segs).min(binding.len())],
                )?;
                Ok((v.clone(), Some(at)))
            }
        }
    }
}

fn label_of(label: &str, binding: &[usize], counts: &[usize]) -> String {
    match binding {
        [] => label.to_string(),
        [i] => format!(
            "{label} ({} of {})",
            i + 1,
            counts.first().copied().unwrap_or(0)
        ),
        _ => format!(
            "{label} (item {})",
            binding
                .iter()
                .map(|i| (i + 1).to_string())
                .collect::<Vec<_>>()
                .join(".")
        ),
    }
}

fn render_plan(
    cx: &Ctx,
    plan: &FieldPlan,
    binding: &[usize],
    counts: &[usize],
    out: &mut Rendered,
) -> Result<()> {
    let (v, at) = cx.value_at(&plan.path, binding)?;
    let Some(format) = &plan.format else {
        return Ok(());
    };
    let label = label_of(&plan.label, binding, counts);
    let as_uint = |v: &Value| match v {
        Value::Uint(u) => Ok(*u),
        _ => Err(refuse("a field is not the integer the descriptor says")),
    };
    let as_address = |v: &Value| match v {
        Value::Address(a) => Ok(*a),
        _ => Err(refuse("a field is not the address the descriptor says")),
    };
    let warnings = &mut out.display.warnings;
    let field = match format {
        Fmt::Raw => {
            let (text, kind) = raw_text(&v, &cx.from);
            ReviewField::new(&label, text, kind)
        }
        Fmt::AddressName { sender, token } => {
            let a = as_address(&v)?;
            let a = if sender.contains(&a) { cx.from } else { a };
            match if *token {
                cx.tokens.info(cx.chain_id, &a)
            } else {
                None
            } {
                Some(t) => ReviewField::new(&label, t.label(&a), FieldKind::Raw),
                None => {
                    let (text, kind) = address_text(&a, &cx.from);
                    ReviewField::new(&label, text, kind)
                }
            }
        }
        Fmt::TokenAmount {
            token,
            native,
            threshold,
            message,
        } => {
            let amount = as_uint(&v)?;
            let (addr, token_at) = match token {
                TokenRef::Const(a) => (*a, None),
                TokenRef::Path(p) => {
                    let (tv, tat) = cx.value_at(p, binding)?;
                    (as_address(&tv)?, tat)
                }
            };
            out.covered.extend(token_at);
            let is_native = native.contains(&addr);
            let unlimited = threshold
                .as_ref()
                .is_some_and(|t| amount.to_be_bytes() >= t.to_be_bytes());
            let info = if is_native {
                None
            } else {
                cx.tokens.info(cx.chain_id, &addr)
            };
            let decimals = if is_native {
                Some(18)
            } else {
                info.as_ref().map(|t| t.decimals)
            };
            if unlimited {
                warnings.push(threshold_warning(&label, message));
            } else if near_unlimited(&amount, decimals) {
                warnings.push(format!(
                    "{label}: the amount is near-unlimited, far more than any real balance."
                ));
            }
            let text = if is_native {
                if unlimited {
                    format!("{message} BNB")
                } else {
                    format!("{} BNB", amount.format_units(18))
                }
            } else {
                match info {
                    Some(t) if unlimited => format!(
                        "{message} {} ({}){}",
                        t.symbol,
                        checksum_address(&addr),
                        t.source_note()
                    ),
                    Some(t) => t.amount(&amount),
                    None => {
                        warnings.push(format!(
                            "{label}: token {} is not in Bunker's token list; the amount is in the token's raw units.",
                            checksum_address(&addr)
                        ));
                        if unlimited {
                            format!("{message} (unknown token {})", checksum_address(&addr))
                        } else {
                            format!(
                                "{} raw units of unknown token {}",
                                amount.to_dec_string(),
                                checksum_address(&addr)
                            )
                        }
                    }
                }
            };
            ReviewField::new(&label, text, FieldKind::TokenAmount)
        }
        Fmt::Amount { threshold, message } => {
            let amount = as_uint(&v)?;
            let unlimited = threshold
                .as_ref()
                .is_some_and(|t| amount.to_be_bytes() >= t.to_be_bytes());
            if unlimited {
                warnings.push(threshold_warning(&label, message));
            }
            let text = if unlimited {
                message.clone()
            } else {
                format!("{} BNB", amount.format_units(18))
            };
            ReviewField::new(&label, text, FieldKind::Amount)
        }
        Fmt::Date { bits } => {
            ReviewField::new(&label, format_date_of(&as_uint(&v)?, *bits), FieldKind::Raw)
        }
    };
    out.display.fields.push(field);
    out.covered.extend(at);
    Ok(())
}

/// Element counts along a binding's `[]` segments, for "(i of n)" labels.
fn counts(msg: &Value, segs: &[Seg], binding: &[usize]) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    let mut k = 0;
    for (n, s) in segs.iter().enumerate() {
        if *s == Seg::All {
            let (v, _) = resolve(msg, &segs[..n], &binding[..k])?;
            out.push(match v {
                Value::Array(xs) => xs.len(),
                _ => 0,
            });
            k += 1;
        }
    }
    Ok(out)
}

fn render_descriptor(
    d: &Descriptor,
    f: &Format,
    td: &TypedData,
    chain_id: u64,
    contract: &[u8; 20],
    from: &[u8; 20],
    tokens: &Tokens,
) -> Result<Rendered> {
    let plans =
        compile(d, f).map_err(|e| refuse(format_args!("{} {}: {e}", d.owner, f.primary)))?;
    let cx = Ctx {
        td,
        chain_id,
        contract: *contract,
        from: *from,
        tokens,
    };
    let contract_text = match &d.contract_name {
        Some(n) => format!("{n} {}", checksum_address(contract)),
        None => checksum_address(contract),
    };
    let mut out = Rendered {
        display: TypedDisplay {
            title: String::new(),
            fields: vec![
                ReviewField::new("Protocol", d.owner.clone(), FieldKind::Raw),
                ReviewField::new("Contract", contract_text, FieldKind::Raw),
            ],
            details: Vec::new(),
            warnings: Vec::new(),
            notice: notice(td),
        },
        covered: Vec::new(),
    };
    for p in &plans {
        match p {
            Plan::Field(fp) => {
                let segs: &[Seg] = match &fp.path {
                    Path::Message(s) => s,
                    _ => &[],
                };
                for b in bindings(&td.message, segs)? {
                    let c = counts(&td.message, segs, &b)?;
                    render_plan(&cx, fp, &b, &c, &mut out)?;
                }
            }
            Plan::Group { prefix, fields } => {
                for b in bindings(&td.message, prefix)? {
                    let c = counts(&td.message, prefix, &b)?;
                    for fp in fields {
                        render_plan(&cx, fp, &b, &c, &mut out)?;
                    }
                }
            }
        }
    }
    // Every message leaf the fields do not show goes to the details.
    for leaf in crate::eip712::leaves(&td.message) {
        if leaf.value.is_some() && out.covered.contains(&leaf.path) {
            continue;
        }
        out.display.details.push(ReviewField::new(
            &leaf.path,
            detail_text(leaf.value, from),
            FieldKind::Raw,
        ));
    }
    out.display.title = d
        .root
        .pointer("/display/formats")
        .and_then(|x| x.get(&f.key))
        .and_then(|x| x.get("intent"))
        .and_then(JsonValue::as_str)
        .ok_or_else(|| refuse("descriptor has no intent"))?
        .to_string();
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::eip712;

    pub(crate) const FROM: [u8; 20] =
        crate::display::hex20("9858effd232b4033e47d90003d41ec34ecaeda94");

    /// Formats of each descriptor that compile; everything else is refused.
    const SUPPORTED: &[(&str, &[&str])] = &[
        (
            "uniswap--eip712-uniswap-permit2.json",
            &["PermitBatch", "PermitSingle", "PermitTransferFrom"],
        ),
        ("1inch--eip712-1inch-limit-order.json", &["Order"]),
        ("1inch--eip712-AggregationRouterV6.json", &["Order"]),
        (
            PANCAKE_PERMIT2,
            &["PermitBatch", "PermitSingle", "PermitTransferFrom"],
        ),
    ];

    #[test]
    fn descriptors_load_and_compile() {
        let ds = descriptors().unwrap();
        assert_eq!(ds.len(), SUPPORTED.len());
        for d in ds {
            // Registry descriptors are cut down to chain 56; only Bunker's
            // own (PancakeSwap's Permit2) also names chain 97.
            let chains: &[u64] = if d.file == PANCAKE_PERMIT2 {
                &[56, 97]
            } else {
                &[56]
            };
            assert!(
                d.deployments.iter().all(|(c, _)| chains.contains(c)),
                "{}",
                d.file
            );
            let mut ok: Vec<String> = support_report(d)
                .into_iter()
                .map(|(k, r)| {
                    r.map(|_| k.clone())
                        .unwrap_or_else(|e| panic!("{} {k}: {e}", d.file))
                })
                .collect();
            ok.sort();
            let want = SUPPORTED
                .iter()
                .find(|(f, _)| *f == d.file)
                .unwrap_or_else(|| panic!("{}", d.file))
                .1;
            assert_eq!(ok, want, "{}", d.file);
        }
    }

    #[test]
    fn eip712_files_are_all_listed() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/erc7730/descriptors");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.contains("eip712"))
            .collect();
        on_disk.sort();
        let mut listed: Vec<String> = EIP712_FILES
            .iter()
            .map(|(n, _)| n.to_string())
            .filter(|n| !LOCAL_EIP712_FILES.contains(&n.as_str()))
            .collect();
        listed.sort();
        assert_eq!(on_disk, listed);
        for l in LOCAL_EIP712_FILES {
            assert!(std::path::Path::new(&format!(
                "{}/erc7730/local/{l}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .exists());
        }
    }

    #[test]
    fn paths() {
        assert_eq!(
            parse_path("details.[].amount").unwrap(),
            Path::Message(vec![
                Seg::Name("details".into()),
                Seg::All,
                Seg::Name("amount".into())
            ])
        );
        assert_eq!(
            parse_path("#.a[0]").unwrap(),
            Path::Message(vec![Seg::Name("a".into()), Seg::Index(0)])
        );
        assert_eq!(parse_path("@.to").unwrap(), Path::To);
        for bad in [
            "a.[0:20]", "a.[-20:]", "$.x", "@.value", "", "a..b", "[0]", "a.b c", "a.[x]",
        ] {
            assert!(parse_path(bad).is_err(), "{bad}");
        }
    }

    // ---- sample documents --------------------------------------------------------------

    /// A sample JSON value for a member type: arrays of two, distinct values.
    fn sample(types: &Types, t: &FieldType, n: &mut u64) -> String {
        *n += 1;
        let k = *n;
        match t {
            FieldType::Atomic(Atomic::Address) => {
                let mut a = [0x10u8; 20];
                a[12..].copy_from_slice(&k.to_be_bytes());
                format!("\"{}\"", checksum_address(&a))
            }
            FieldType::Atomic(Atomic::Bool) => "true".into(),
            FieldType::Atomic(Atomic::Uint(_) | Atomic::Int(_)) => format!("\"{}\"", k + 1),
            FieldType::Atomic(Atomic::FixedBytes(w)) => format!(
                "\"0x{}\"",
                format!("{:02x}", k as u8 | 1).repeat(usize::from(*w))
            ),
            FieldType::Atomic(Atomic::Bytes) => {
                format!("\"0x{}\"", format!("{:02x}", k as u8 | 1).repeat(5))
            }
            FieldType::Atomic(Atomic::String) => format!("\"text {k}\""),
            FieldType::Struct(s) => {
                let d = types.get(s).unwrap();
                let ms: Vec<String> = d
                    .fields
                    .iter()
                    .map(|f| format!("\"{}\":{}", f.name, sample(types, &f.ty, n)))
                    .collect();
                format!("{{{}}}", ms.join(","))
            }
            FieldType::Array(t, len) => {
                let ms: Vec<String> = (0..len.unwrap_or(2)).map(|_| sample(types, t, n)).collect();
                format!("[{}]", ms.join(","))
            }
        }
    }

    fn types_json(types: &Types) -> String {
        types
            .0
            .iter()
            .map(|s| {
                let ms: Vec<String> = s
                    .fields
                    .iter()
                    .map(|f| format!(r#"{{"name":"{}","type":"{}"}}"#, f.name, f.ty.text()))
                    .collect();
                format!("\"{}\":[{}]", s.name, ms.join(","))
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// A typed-data document for a descriptor format: domain with the
    /// descriptor's name/version, chain 56 and its first deployment.
    pub(crate) fn document(d: &Descriptor, f: &Format, message: &str) -> String {
        let mut dom_types = Vec::new();
        let mut dom = Vec::new();
        if let Some(n) = &d.domain_name {
            dom_types.push(r#"{"name":"name","type":"string"}"#.to_string());
            dom.push(format!("\"name\":\"{n}\""));
        }
        if let Some(v) = &d.domain_version {
            dom_types.push(r#"{"name":"version","type":"string"}"#.to_string());
            dom.push(format!("\"version\":\"{v}\""));
        }
        dom_types.push(r#"{"name":"chainId","type":"uint256"}"#.into());
        dom_types.push(r#"{"name":"verifyingContract","type":"address"}"#.into());
        dom.push("\"chainId\":56".into());
        dom.push(format!(
            "\"verifyingContract\":\"{}\"",
            checksum_address(&d.deployments[0].1)
        ));
        format!(
            r#"{{"types":{{"EIP712Domain":[{}],{}}},"primaryType":"{}","domain":{{{}}},"message":{message}}}"#,
            dom_types.join(","),
            types_json(&f.types),
            f.primary,
            dom.join(",")
        )
    }

    /// Every format of every descriptor, and the built-in permit: a sample
    /// message renders, and every leaf of the message and the domain is shown
    /// by a field or listed in the details (never both, never neither).
    #[test]
    fn every_member_is_on_the_review() {
        let mut checked = 0;
        let mut docs = Vec::new();
        for d in descriptors().unwrap() {
            for f in &d.formats {
                let mut n = 0;
                let msg = sample(&f.types, &FieldType::Struct(f.primary.clone()), &mut n);
                docs.push((format!("{} {}", d.file, f.primary), document(d, f, &msg)));
            }
        }
        docs.push((
            "permit".into(),
            r#"{"types":{"EIP712Domain":[{"name":"name","type":"string"},{"name":"version","type":"string"},{"name":"chainId","type":"uint256"},{"name":"verifyingContract","type":"address"},{"name":"salt","type":"bytes32"}],
              "Permit":[{"name":"owner","type":"address"},{"name":"spender","type":"address"},{"name":"value","type":"uint256"},{"name":"nonce","type":"uint256"},{"name":"deadline","type":"uint256"}]},
              "primaryType":"Permit","domain":{"name":"T","version":"1","chainId":56,"verifyingContract":"0x55d398326f99059fF775485246999027B3197955","salt":"0x0101010101010101010101010101010101010101010101010101010101010101"},
              "message":{"owner":"0x9858EfFD232B4033E47d90003D41EC34EcaEda94","spender":"0x2222222222222222222222222222222222222222","value":"5","nonce":"0","deadline":"1800000000"}}"#
                .into(),
        ));
        for (what, doc) in docs {
            let td = eip712::parse(doc.as_bytes()).unwrap_or_else(|e| panic!("{what}: {e}"));
            let r = render(&td, 56, &FROM, &Tokens::builtin())
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            let labels: Vec<&String> = r.display.details.iter().map(|x| &x.label).collect();
            let mut want: Vec<String> = eip712::leaves(&td.message)
                .into_iter()
                .map(|l| l.path)
                .collect();
            want.extend(
                eip712::leaves(&td.domain_value)
                    .into_iter()
                    .map(|l| format!("domain.{}", l.path)),
            );
            for leaf in &want {
                let shown = r.covered.contains(leaf);
                let listed = labels.contains(&leaf);
                assert!(
                    shown ^ listed,
                    "{what}: {leaf} shown={shown} listed={listed}"
                );
            }
            // Details: the uncovered leaves plus primary type and the two hashes.
            assert_eq!(
                labels.len(),
                want.iter().filter(|l| !r.covered.contains(l)).count() + 3,
                "{what}"
            );
            assert!(
                r.display.notice.starts_with("Off-chain signature."),
                "{what}"
            );
            checked += 1;
        }
        let formats: usize = SUPPORTED.iter().map(|(_, fs)| fs.len()).sum();
        assert_eq!(checked, formats + 1);
    }

    /// A permit on a signed-list token: named by the list, and the review the
    /// signing path rebuilds is the one the review export returned.
    #[test]
    fn permit_on_a_listed_token_has_review_sign_parity() {
        use crate::tokenlist::tests::{entry, key, list, SECRET};
        let l = crate::tokenlist::tools::sign(&list(56, 7, vec![entry(0x11, "FOO", 6)]), &SECRET)
            .unwrap();
        let doc = r#"{"types":{"EIP712Domain":[{"name":"chainId","type":"uint256"},{"name":"verifyingContract","type":"address"}],
          "Permit":[{"name":"owner","type":"address"},{"name":"spender","type":"address"},{"name":"value","type":"uint256"},{"name":"nonce","type":"uint256"},{"name":"deadline","type":"uint256"}]},
          "primaryType":"Permit","domain":{"chainId":56,"verifyingContract":"0x1111111111111111111111111111111111111111"},
          "message":{"owner":"0x9858EfFD232B4033E47d90003D41EC34EcaEda94","spender":"0x2222222222222222222222222222222222222222","value":"2500000","nonce":"0","deadline":"1800000000"}}"#;
        let mut w = crate::cbor::Writer::new();
        w.map(4);
        w.uint(1).tag(37).bytes(&[7u8; 16]);
        w.uint(2).bytes(doc.as_bytes());
        w.uint(3).uint(2);
        w.uint(5).tag(304).map(1).uint(1).array(10);
        for (i, h) in [(44, true), (60, true), (0, true), (0, false), (0, false)] {
            w.uint(i).bool(h);
        }
        let req = w.0;
        const MN: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
        const XPUB: &str = "[73c5da0a/44'/60'/0']xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt";
        let r = crate::review_public_with_key(XPUB, &req, false, Some(&l), &key()).unwrap();
        assert_eq!(r.fields[3].value, "2.5 FOO (token list #7)");
        assert!(
            r.warnings.iter().all(|w| w != UNKNOWN_CONTRACT_WARNING),
            "{:?}",
            r.warnings
        );
        assert_eq!(
            crate::sign_with_key(MN, XPUB, &req, false, Some(&l), &key())
                .unwrap()
                .0,
            r
        );
        // Without the list: an unknown token, in review and signing alike.
        let bare = crate::review_public_with_key(XPUB, &req, false, None, &key()).unwrap();
        assert_eq!(bare.warnings[0], UNKNOWN_CONTRACT_WARNING);
        assert_eq!(
            crate::sign_with_key(MN, XPUB, &req, false, None, &key())
                .unwrap()
                .0,
            bare
        );
    }

    #[test]
    fn unsupported_descriptor_features_are_refused() {
        let base = |fields: serde_json::Value| -> std::result::Result<Vec<Plan>, String> {
            let root = serde_json::json!({
                "$schema": "x/erc7730-v2.schema.json",
                "context": {"eip712": {"deployments": [{"chainId": 56, "address": "0x1111111111111111111111111111111111111111"}]}},
                "metadata": {"owner": "Test"},
                "display": {"formats": {"A(uint256 a,address t,bytes c,B[] bs)B(uint8 x)": {"intent": "Do", "fields": fields}}}
            });
            let d = build("synthetic", root).unwrap();
            compile(&d, &d.formats[0])
        };
        for (fields, want) in [
            (
                serde_json::json!([{"path": "a", "label": "A", "format": "nftName"}]),
                "format nftName",
            ),
            (
                serde_json::json!([{"path": "a", "label": "A", "format": "calldata"}]),
                "format calldata",
            ),
            (
                serde_json::json!([{"path": "a", "label": "A", "format": "date", "params": {"encoding": "blockheight"}}]),
                "timestamp",
            ),
            (
                serde_json::json!([{"path": "a", "label": "A", "format": "raw", "visible": {"ifNotIn": ["0"]}}]),
                "visibility",
            ),
            (
                serde_json::json!([{"path": "t", "label": "T", "format": "tokenAmount"}]),
                "unsigned integer",
            ),
            (
                serde_json::json!([{"path": "a", "label": "A", "format": "addressName"}]),
                "needs an address",
            ),
            (
                serde_json::json!([{"path": "zz", "label": "A", "format": "raw"}]),
                "not in A",
            ),
            (
                serde_json::json!([{"path": "bs", "label": "A", "format": "raw"}]),
                "struct or array",
            ),
            (
                serde_json::json!([{"path": "c.[0:4]", "label": "A", "format": "raw"}]),
                "slice",
            ),
            (
                serde_json::json!([{"path": "a", "label": "A", "format": "raw", "value": 1}]),
                "field key value",
            ),
            (
                serde_json::json!([{"path": "bs.[]", "fields": [{"path": "x", "label": "X", "format": "raw"}], "label": "G"}]),
                "group key label",
            ),
            (
                serde_json::json!([{"path": "a", "label": "A", "format": "raw", "visible": "never"}]),
                "no field is shown",
            ),
            (
                serde_json::json!([{"path": "a", "label": "A", "format": "tokenAmount", "params": {"tokenPath": "bs.[].x"}}]),
                "not an address",
            ),
        ] {
            let e = base(fields.clone()).map(|_| ()).unwrap_err();
            assert!(e.contains(want), "{fields}: {e}");
        }
        // context.eip712 keys outside deployments/domain refuse the descriptor.
        let root = serde_json::json!({
            "context": {"eip712": {"domainSeparator": "0x00", "deployments": [{"chainId": 56, "address": "0x1111111111111111111111111111111111111111"}]}},
            "metadata": {"owner": "Test"}, "display": {"formats": {}}
        });
        assert!(build("x", root).err().unwrap().contains("domainSeparator"));
    }
}
