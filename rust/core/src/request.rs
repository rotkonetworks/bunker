//! ERC-4527 messages: the `crypto-hdkey` account export, `eth-sign-request`
//! parsing and checking, review building and `eth-signature` output.
//!
//! CBOR layouts follow ERC-4527 and the UR registry (BCR-2020-007 for
//! crypto-hdkey / crypto-keypath / crypto-coin-info). The crypto-hdkey field
//! choice and the signature `v` convention follow Keystone firmware (MIT), see
//! NOTICE.

use crate::blind;
use crate::cbor::{self, find, Value, Writer};
use crate::display::{
    dispatch_call, no_handler_error, Call, Dispatch, FieldKind, ReviewField, Tokens,
};
use crate::eip712::{self, TypedData};
use crate::error::{BunkerError, Result};
use crate::keys::{self, checksum_address, AccountPub, ACCOUNT_PATH};
use crate::message;
use crate::tx::{self, Tx, TxKind};
use crate::typed_review;
use crate::uint::U256;

const TAG_UUID: u64 = 37;
const TAG_KEYPATH: u64 = 304;
const TAG_COININFO: u64 = 305;
const HARDENED: u32 = 0x8000_0000;

pub const MAINNET: u64 = 56;
pub const TESTNET: u64 = 97;

pub const UR_HDKEY: &str = "crypto-hdkey";
pub const UR_SIGN_REQUEST: &str = "eth-sign-request";
pub const UR_SIGNATURE: &str = "eth-signature";

/// Name shown in MetaMask for the paired device.
pub const DEVICE_NAME: &str = "Bunker";

pub fn expected_chain(testnet: bool) -> u64 {
    if testnet {
        TESTNET
    } else {
        MAINNET
    }
}

/// Whether Bunker signs for `chain_id` at all: BNB Smart Chain (56) or its
/// testnet (97); which one depends on the Testnet setting.
pub fn is_supported_chain(chain_id: u64) -> bool {
    matches!(chain_id, MAINNET | TESTNET)
}

pub fn chain_name(chain_id: u64) -> &'static str {
    match chain_id {
        MAINNET => "BNB Smart Chain",
        TESTNET => "BNB Smart Chain Testnet",
        _ => "Unknown chain",
    }
}

// ---- account export -------------------------------------------------------------

/// CBOR of the `crypto-hdkey` for m/44'/60'/0' with children 0/*, the form
/// MetaMask's QR keyring pairs with (same fields Keystone emits for its
/// "standard" Ethereum account).
pub fn account_hdkey_cbor<S: AsRef<[u8]> + ?Sized>(seed: &S) -> Result<Vec<u8>> {
    let x = keys::account_xpub(seed)?;
    let mut w = Writer::new();
    w.map(9);
    w.uint(2).bool(false); // is-private
    w.uint(3).bytes(&x.public_key); // key-data
    w.uint(4).bytes(&x.chain_code); // chain-code
    w.uint(5).tag(TAG_COININFO).map(1).uint(1).uint(60); // use-info: ETH coin type, mainnet (default)
    w.uint(6).tag(TAG_KEYPATH).map(3); // origin
    w.uint(1)
        .array(6)
        .uint(44)
        .bool(true)
        .uint(60)
        .bool(true)
        .uint(0)
        .bool(true);
    w.uint(2).uint(x.master_fingerprint as u64);
    w.uint(3).uint(3);
    w.uint(7).tag(TAG_KEYPATH).map(1); // children: 0/*
    w.uint(1).array(4).uint(0).bool(false).array(0).bool(false);
    w.uint(8).uint(x.parent_fingerprint as u64); // parent-fingerprint
    w.uint(9).text(DEVICE_NAME); // name
    w.uint(10).text("account.standard"); // note: BIP44 standard account
    Ok(w.0)
}

// ---- sign request -----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignRequest {
    pub request_id: Option<[u8; 16]>,
    pub sign_data: Vec<u8>,
    pub data_type: u64,
    pub chain_id: Option<u64>,
    pub path: Vec<u32>,
    pub source_fingerprint: Option<u32>,
    pub address: Option<[u8; 20]>,
}

fn bad(m: &str) -> BunkerError {
    BunkerError::malformed(format!("The sign request is malformed: {m}."))
}

fn parse_keypath(v: &Value) -> Result<(Vec<u32>, Option<u32>)> {
    let inner = v.untag(TAG_KEYPATH)?;
    let m = inner.map_with_keys(&[1, 2, 3])?;
    let Some(Value::Array(comps)) = find(&m, 1) else {
        return Err(bad("derivation path has no components"));
    };
    if comps.len() % 2 != 0 || comps.len() > 20 {
        return Err(bad("derivation path is malformed"));
    }
    let mut path = Vec::new();
    for pair in comps.chunks(2) {
        match (&pair[0], &pair[1]) {
            (Value::Uint(i), Value::Bool(h)) if *i < HARDENED as u64 => {
                path.push(*i as u32 | if *h { HARDENED } else { 0 })
            }
            (Value::Array(a), Value::Bool(_)) if a.is_empty() => {
                return Err(bad("derivation path contains a wildcard"))
            }
            _ => return Err(bad("derivation path is malformed")),
        }
    }
    let fp = match find(&m, 2) {
        None => None,
        Some(Value::Uint(f)) if *f <= u32::MAX as u64 => Some(*f as u32),
        Some(_) => return Err(bad("source fingerprint is malformed")),
    };
    if let Some(d) = find(&m, 3) {
        if !matches!(d, Value::Uint(d) if *d as usize == path.len()) {
            return Err(bad("derivation path depth is inconsistent"));
        }
    }
    Ok((path, fp))
}

/// Parse the CBOR body of a `ur:eth-sign-request`.
pub fn parse_sign_request(cbor_bytes: &[u8]) -> Result<SignRequest> {
    let v = cbor::decode(cbor_bytes)?;
    let m = v.map_with_keys(&[1, 2, 3, 4, 5, 6, 7])?;
    let request_id = match find(&m, 1) {
        None => None,
        Some(t) => match t.untag(TAG_UUID)? {
            Value::Bytes(b) if b.len() == 16 => {
                let mut id = [0u8; 16];
                id.copy_from_slice(b);
                Some(id)
            }
            _ => return Err(bad("request id is not a UUID")),
        },
    };
    let Some(Value::Bytes(sign_data)) = find(&m, 2) else {
        return Err(bad("no data to sign"));
    };
    if sign_data.len() > crate::rlp::MAX_TX_BYTES {
        return Err(bad("data to sign is too large"));
    }
    let data_type = match find(&m, 3) {
        Some(Value::Uint(t)) => *t,
        None => 1, // ERC-4527 default: transaction
        _ => return Err(bad("data type is malformed")),
    };
    let chain_id = match find(&m, 4) {
        None => None,
        Some(Value::Uint(c)) => Some(*c),
        _ => return Err(bad("chain id is malformed")),
    };
    let (path, source_fingerprint) =
        parse_keypath(find(&m, 5).ok_or_else(|| bad("no derivation path"))?)?;
    let address = match find(&m, 6) {
        None => None,
        Some(Value::Bytes(b)) if b.len() == 20 => {
            let mut a = [0u8; 20];
            a.copy_from_slice(b);
            Some(a)
        }
        Some(_) => return Err(bad("address is not 20 bytes")),
    };
    match find(&m, 7) {
        None | Some(Value::Text(_)) => {} // origin: informational only, never shown
        Some(_) => return Err(bad("origin is malformed")),
    }
    Ok(SignRequest {
        request_id,
        sign_data: sign_data.clone(),
        data_type,
        chain_id,
        path,
        source_fingerprint,
        address,
    })
}

/// What a request asks Bunker to sign, decoded from its sign-data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    /// Data types 1 and 4: a transaction.
    Tx(Tx),
    /// Data type 2: EIP-712 typed data. `chain_id` is the domain's, checked.
    Typed { data: Box<TypedData>, chain_id: u64 },
    /// Data type 3: a personal message (EIP-191), as the text it was checked to be.
    Message { bytes: Vec<u8>, text: String },
}

impl Payload {
    pub fn tx(&self) -> Option<&Tx> {
        match self {
            Payload::Tx(t) => Some(t),
            _ => None,
        }
    }

    /// The 32 bytes that are signed.
    pub fn signing_hash(&self) -> [u8; 32] {
        match self {
            Payload::Tx(t) => t.signing_hash,
            Payload::Typed { data, .. } => data.digest,
            Payload::Message { bytes, .. } => message::signing_hash(bytes),
        }
    }
}

/// A request that passed every check, ready to review. Built from public
/// account data only.
pub struct PublicChecked {
    pub request: SignRequest,
    pub payload: Payload,
    pub index: u32,
    pub from: [u8; 20],
    /// The chain the request is for: the transaction's or the typed-data
    /// domain's (equal to the request's when it names one), or the request's
    /// for a personal message. None only for a message that names no chain.
    pub chain_id: Option<u64>,
}

/// A request that passed every check, ready to review or sign.
pub struct Checked {
    pub request: SignRequest,
    pub payload: Payload,
    pub index: u32,
    pub key: k256::ecdsa::SigningKey,
    pub from: [u8; 20],
    /// As [`PublicChecked::chain_id`].
    pub chain_id: Option<u64>,
}

/// Message of [`BunkerError::TestnetRequest`].
pub const TESTNET_REQUEST_MESSAGE: &str =
    "This is a BNB Smart Chain Testnet request (chain 97). Turn on Testnet in Settings to sign it.";
/// Message of [`BunkerError::MainnetRequest`].
pub const MAINNET_REQUEST_MESSAGE: &str =
    "This is a BNB Smart Chain mainnet request (chain 56), but Testnet is on. Turn off Testnet in Settings to sign it.";

fn unsupported_chain(c: &dyn std::fmt::Display) -> BunkerError {
    BunkerError::wrong_chain(format!(
        "The request is for chain {c} but Bunker signs only for {} (chain {MAINNET}) and {} (chain {TESTNET}, \
         with Testnet on).",
        chain_name(MAINNET),
        chain_name(TESTNET)
    ))
}

/// Every check that decides whether Bunker will touch a request. Review (with
/// or without the seed) and signing all run this on the raw request bytes.
///
/// Order: the request decodes and names no chain other than 56 or 97; the
/// payload decodes (including the typed-data and message text rules) and its
/// chain (transaction or typed-data domain) is 56 or 97 and agrees with the
/// request's. Only then is the chain compared with the Testnet setting, so a
/// 97 request with Testnet off is [`BunkerError::TestnetRequest`] (and 56 with
/// it on [`BunkerError::MainnetRequest`]) before the account and path checks
/// and the review.
pub fn check_public(
    cbor_bytes: &[u8],
    account: &AccountPub,
    testnet: bool,
) -> Result<PublicChecked> {
    let request = parse_sign_request(cbor_bytes)?;
    // MetaMask's QR keyring sends no request chain id with typed data and
    // personal messages; when one is present it must be 56 or 97.
    match request.chain_id {
        Some(c) if is_supported_chain(c) => {}
        Some(c) => return Err(unsupported_chain(&c)),
        None if matches!(request.data_type, 2 | 3) => {}
        None => {
            return Err(BunkerError::wrong_chain(
                "The request does not name a chain.",
            ))
        }
    }
    let disagree = |what: &str, inner: u64, outer: u64| {
        BunkerError::wrong_chain(format!(
            "The request is for chain {outer} but the {what} is for chain {inner}."
        ))
    };
    let (payload, chain_id) = match request.data_type {
        1 | 4 => {
            let tx = if request.data_type == 1 {
                tx::parse_legacy(&request.sign_data)?
            } else {
                tx::parse_typed(&request.sign_data)?
            };
            tx::check_chain(&tx)?;
            match request.chain_id {
                Some(r) if r != tx.chain_id => return Err(disagree("transaction", tx.chain_id, r)),
                _ => {}
            }
            let c = tx.chain_id;
            (Payload::Tx(tx), Some(c))
        }
        2 => {
            let data = eip712::parse(&request.sign_data)?;
            let c = match data.domain.chain_id {
                Some(c) if c == U256::from_u64(MAINNET) => MAINNET,
                Some(c) if c == U256::from_u64(TESTNET) => TESTNET,
                Some(c) => return Err(unsupported_chain(&c.to_dec_string())),
                None => {
                    return Err(BunkerError::wrong_chain(
                        "The typed data does not name a chain (no chainId in its domain), so it could be used on any chain.",
                    ))
                }
            };
            match request.chain_id {
                Some(r) if r != c => return Err(disagree("typed data", c, r)),
                _ => {}
            }
            (
                Payload::Typed {
                    data: Box::new(data),
                    chain_id: c,
                },
                Some(c),
            )
        }
        3 => {
            let text = message::check(&request.sign_data)?;
            (
                Payload::Message {
                    bytes: request.sign_data.clone(),
                    text,
                },
                request.chain_id,
            )
        }
        t => return Err(bad(&format!("unknown data type {t}"))),
    };
    match chain_id {
        Some(TESTNET) if !testnet => {
            return Err(BunkerError::TestnetRequest {
                message: TESTNET_REQUEST_MESSAGE.into(),
            })
        }
        Some(MAINNET) if testnet => {
            return Err(BunkerError::MainnetRequest {
                message: MAINNET_REQUEST_MESSAGE.into(),
            })
        }
        _ => {}
    }

    let p = &request.path;
    if p.len() != 5 || p[..3] != ACCOUNT_PATH || p[3] != 0 || p[4] & HARDENED != 0 {
        return Err(BunkerError::wrong_account(
            "The request uses a derivation path other than m/44'/60'/0'/0/i.",
        ));
    }
    let index = p[4];
    if let Some(fp) = request.source_fingerprint {
        if fp != account.master_fingerprint {
            return Err(BunkerError::wrong_account(
                "The request is for a different wallet (fingerprint mismatch).",
            ));
        }
    }
    let from = account.address(index)?;
    if let Some(a) = request.address {
        if a != from {
            return Err(BunkerError::wrong_account(format!(
                "The request is for {} but this seed's account {index} is {}.",
                checksum_address(&a),
                checksum_address(&from)
            )));
        }
    }
    Ok(PublicChecked {
        request,
        payload,
        index,
        from,
        chain_id,
    })
}

/// [`check_public`] with the account derived from the seed, plus the signing
/// key, whose address must be the one the public check derived.
pub fn check<S: AsRef<[u8]> + ?Sized>(
    cbor_bytes: &[u8],
    seed: &S,
    testnet: bool,
) -> Result<Checked> {
    let PublicChecked {
        request,
        payload,
        index,
        from,
        chain_id,
    } = check_public(cbor_bytes, &AccountPub::from_seed(seed)?, testnet)?;
    let key = keys::signing_key(seed, index)?;
    if keys::address_of(key.verifying_key()) != from {
        return Err(BunkerError::internal(
            "Public and private key derivation disagree.",
        ));
    }
    Ok(Checked {
        request,
        payload,
        index,
        key,
        from,
        chain_id,
    })
}

// ---- review -----------------------------------------------------------------------

/// What kind of signature a review is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ReviewKind {
    /// A transaction (data types 1 and 4).
    Transaction,
    /// EIP-712 typed data (data type 2): an off-chain signature.
    TypedData,
    /// A personal message (data type 3, EIP-191): not tied to a chain.
    Message,
    /// A transaction whose calldata Bunker cannot read, reviewed only
    /// because the caller passed `allow_blind = true`. `notice` carries
    /// [`blind::BLIND_NOTICE`].
    BlindTransaction,
}

/// Everything the review screen shows; all values come from the decoded
/// transaction and this device's keys, nothing from the hot wallet's text.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TxReview {
    /// What the transaction does, e.g. "Send BNB", "Send token".
    pub title: String,
    /// "BNB Smart Chain" (56) or "BNB Smart Chain Testnet" (97); for a
    /// personal message that names no chain, [`MESSAGE_CHAIN_NAME`].
    pub chain_name: String,
    /// 56 or 97; 0 for a personal message that names no chain.
    pub chain_id: u64,
    /// True when `chain_id` is 97 (BNB Smart Chain Testnet).
    pub is_testnet: bool,
    /// EIP-55 address of the signing account.
    pub from_address: String,
    /// i in m/44'/60'/0'/0/i.
    pub account_index: u32,
    /// "Legacy (EIP-155)" or "EIP-1559".
    pub tx_type: String,
    /// The action's fields first, then value, fee and nonce.
    pub fields: Vec<ReviewField>,
    /// "More details": contract call arguments that `fields` does not show,
    /// labelled with their ABI name and shown raw. Empty for plain transfers.
    pub details: Vec<ReviewField>,
    /// Things the user should read twice (unlimited approvals, value sent to a contract).
    pub warnings: Vec<String>,
    /// 0x-prefixed keccak256 of the payload that will be signed.
    pub signing_hash: String,
    /// Request id as a UUID string, if the request had one.
    pub request_id: Option<String>,
    /// Transaction, typed data or message.
    pub kind: ReviewKind,
    /// For typed data and messages: what an off-chain signature can do; for a
    /// blind transaction, [`blind::BLIND_NOTICE`]. Shown prominently above
    /// everything else. None for other transactions.
    pub notice: Option<String>,
}

/// A maximum network fee above this (0.05 BNB) gets a warning.
pub const HIGH_FEE_WEI: u64 = 50_000_000_000_000_000;

fn bnb(wei: &U256) -> String {
    format!("{} BNB", wei.format_units(18))
}

fn gwei(wei: &U256) -> String {
    format!("{} gwei", wei.format_units(9))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn uuid_string(id: &[u8; 16]) -> String {
    let h = hex(id);
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// The review of a checked request, built-in tokens only, blind signing
/// off. Same output for seed and public checks.
pub fn build_review(c: &Checked) -> Result<TxReview> {
    build_review_with(c, &Tokens::builtin(), false)
}

pub fn build_review_public(c: &PublicChecked) -> Result<TxReview> {
    build_review_public_with(c, &Tokens::builtin(), false)
}

/// [`build_review`] with token symbols from `tokens`. With `allow_blind`, a
/// transaction whose calldata no handler matches is reviewed as
/// [`ReviewKind::BlindTransaction`] instead of refused with
/// [`BunkerError::NeedsBlindSigning`]; nothing else changes.
pub fn build_review_with(c: &Checked, tokens: &Tokens, allow_blind: bool) -> Result<TxReview> {
    review_payload(
        &c.request,
        &c.payload,
        c.index,
        &c.from,
        c.chain_id,
        tokens,
        allow_blind,
    )
}

pub fn build_review_public_with(
    c: &PublicChecked,
    tokens: &Tokens,
    allow_blind: bool,
) -> Result<TxReview> {
    review_payload(
        &c.request,
        &c.payload,
        c.index,
        &c.from,
        c.chain_id,
        tokens,
        allow_blind,
    )
}

/// "Chain" of a message review that names no chain: personal messages are not tied to one.
pub const MESSAGE_CHAIN_NAME: &str = "Any chain (a message signature is not tied to one)";

fn review_payload(
    request: &SignRequest,
    payload: &Payload,
    index: u32,
    from: &[u8; 20],
    chain_id: Option<u64>,
    tokens: &Tokens,
    allow_blind: bool,
) -> Result<TxReview> {
    // `allow_blind` reaches transactions only: typed data and messages are
    // shown in full or refused, whatever the caller asks.
    let (title, chain_id, chain, tx_type, fields, details, warnings, kind, notice) = match payload {
        Payload::Tx(tx) => return review_of(request, tx, index, from, tokens, allow_blind),
        Payload::Typed { data, chain_id } => {
            let d = typed_review::describe(data, *chain_id, from, tokens)?;
            let chain = chain_name(*chain_id).to_string();
            (
                d.title,
                *chain_id,
                chain,
                "EIP-712 typed data",
                d.fields,
                d.details,
                d.warnings,
                ReviewKind::TypedData,
                d.notice,
            )
        }
        // The chain the request names, if any. The signature itself is valid
        // on any chain, which the notice says.
        Payload::Message { bytes, text } => (
            "Sign message".to_string(),
            chain_id.unwrap_or(0),
            chain_id.map_or(MESSAGE_CHAIN_NAME, chain_name).to_string(),
            "Personal message (EIP-191)",
            vec![ReviewField::new("Message", text.clone(), FieldKind::Raw)],
            vec![ReviewField::new(
                "Message length",
                format!("{} bytes", bytes.len()),
                FieldKind::Raw,
            )],
            Vec::new(),
            ReviewKind::Message,
            message::NOTICE.to_string(),
        ),
    };
    Ok(TxReview {
        title,
        chain_name: chain,
        chain_id,
        is_testnet: chain_id == TESTNET,
        from_address: checksum_address(from),
        account_index: index,
        tx_type: tx_type.into(),
        fields,
        details,
        warnings,
        signing_hash: format!("0x{}", hex(&payload.signing_hash())),
        request_id: request.request_id.as_ref().map(uuid_string),
        kind,
        notice: Some(notice),
    })
}

fn review_of(
    request: &SignRequest,
    tx: &Tx,
    index: u32,
    from: &[u8; 20],
    tokens: &Tokens,
    allow_blind: bool,
) -> Result<TxReview> {
    // Contract creation is never blind-signable: there is no contract and no
    // selector to show, only init code.
    let Some(to) = tx.to else {
        return Err(BunkerError::cannot_display(
            "This is a contract creation, a contract call Bunker cannot show. It was not signed.",
        ));
    };
    let mut warnings = Vec::new();
    let mut details = Vec::new();
    let mut kind = ReviewKind::Transaction;
    let mut notice = None;
    let (title, mut fields) = if tx.data.is_empty() {
        (
            "Send BNB".to_string(),
            vec![
                ReviewField::new("To", checksum_address(&to), FieldKind::Address),
                ReviewField::new("Amount", bnb(&tx.value), FieldKind::Amount),
            ],
        )
    } else {
        let call = Call {
            chain_id: tx.chain_id,
            from: *from,
            to,
            value: tx.value,
            data: &tx.data,
            tokens,
        };
        let (title, mut f) = match dispatch_call(&call)? {
            Dispatch::Shown(d) => {
                warnings.extend(d.warnings);
                details = d.details;
                (d.title, d.fields)
            }
            // The one refusal blind signing may override: no handler knows
            // this (chain, contract, selector).
            Dispatch::NoHandler if allow_blind => {
                let (f, w) = blind::describe(&call)?;
                warnings.extend(w);
                kind = ReviewKind::BlindTransaction;
                notice = Some(blind::BLIND_NOTICE.to_string());
                (blind::BLIND_TITLE.to_string(), f)
            }
            Dispatch::NoHandler => return Err(no_handler_error(call.selector())),
        };
        f.push(ReviewField::new(
            "BNB sent with call",
            bnb(&tx.value),
            FieldKind::Amount,
        ));
        if !tx.value.is_zero() {
            warnings.push("This contract call also sends BNB.".into());
        }
        (title, f)
    };
    let max_fee = tx.max_fee_wei()?;
    if max_fee.to_be_bytes() > U256::from_u64(HIGH_FEE_WEI).to_be_bytes() {
        warnings.push(format!(
            "The maximum network fee is high: {}. Check the gas limit and gas price.",
            bnb(&max_fee)
        ));
    }
    if !tx.value.is_zero() && max_fee.to_be_bytes() > tx.value.to_be_bytes() {
        warnings.push(format!(
            "The maximum network fee ({}) is more than the BNB being sent ({}).",
            bnb(&max_fee),
            bnb(&tx.value)
        ));
    }
    fields.push(ReviewField::new(
        "Max network fee",
        bnb(&max_fee),
        FieldKind::Amount,
    ));
    fields.push(ReviewField::new(
        "Gas limit",
        tx.gas_limit.to_string(),
        FieldKind::Raw,
    ));
    match tx.max_priority_fee {
        None => fields.push(ReviewField::new(
            "Gas price",
            gwei(&tx.fee_per_gas),
            FieldKind::Raw,
        )),
        Some(p) => {
            fields.push(ReviewField::new(
                "Max fee per gas",
                gwei(&tx.fee_per_gas),
                FieldKind::Raw,
            ));
            fields.push(ReviewField::new(
                "Max priority fee",
                gwei(&p),
                FieldKind::Raw,
            ));
        }
    }
    fields.push(ReviewField::new(
        "Nonce",
        tx.nonce.to_string(),
        FieldKind::Raw,
    ));
    Ok(TxReview {
        title,
        chain_name: chain_name(tx.chain_id).into(),
        chain_id: tx.chain_id,
        is_testnet: tx.chain_id == TESTNET,
        from_address: checksum_address(from),
        account_index: index,
        tx_type: match tx.kind {
            TxKind::Legacy => "Legacy (EIP-155)",
            TxKind::Eip1559 => "EIP-1559",
        }
        .into(),
        fields,
        details,
        warnings,
        signing_hash: format!("0x{}", hex(&tx.signing_hash)),
        request_id: request.request_id.as_ref().map(uuid_string),
        kind,
        notice,
    })
}

// ---- signing ----------------------------------------------------------------------

/// r || s || v as MetaMask's QR keyring applies it: v = recid + 35 + 2*chainId
/// for legacy EIP-155, v = recid (yParity) for typed transactions, and v =
/// recid + 27 for typed data and personal messages (the `eth_signTypedData_v4`
/// and `personal_sign` convention, which MetaMask returns to the dapp as is;
/// Keystone firmware uses the same, see NOTICE).
pub fn sign(c: &Checked) -> Result<[u8; 65]> {
    let (sig, recid) = c.key.sign_prehash_recoverable(&c.payload.signing_hash());
    // k256 already normalises to low-s and adjusts the recovery id.
    if sig.normalize_s() != sig {
        return Err(BunkerError::internal(
            "Signing produced a high-s signature.",
        ));
    }
    let rec = recid.is_y_odd() as u64;
    let v = match &c.payload {
        Payload::Tx(tx) => match tx.kind {
            TxKind::Legacy => rec + 35 + 2 * tx.chain_id,
            TxKind::Eip1559 => rec,
        },
        Payload::Typed { .. } | Payload::Message { .. } => rec + 27,
    };
    let v =
        u8::try_from(v).map_err(|_| BunkerError::internal("Signature v does not fit a byte."))?;
    let mut out = [0u8; 65];
    out[..64].copy_from_slice(&sig.to_bytes());
    out[64] = v;
    Ok(out)
}

/// [`sign`] for a transaction only; refuses typed data and messages.
pub fn sign_tx(c: &Checked) -> Result<[u8; 65]> {
    if c.payload.tx().is_none() {
        return Err(BunkerError::internal("Not a transaction."));
    }
    sign(c)
}

/// CBOR body of `ur:eth-signature`.
pub fn signature_cbor(request_id: Option<&[u8; 16]>, sig: &[u8; 65]) -> Vec<u8> {
    let mut w = Writer::new();
    w.map(if request_id.is_some() { 3 } else { 2 });
    if let Some(id) = request_id {
        w.uint(1).tag(TAG_UUID).bytes(id);
    }
    w.uint(2).bytes(sig);
    w.uint(3).text(DEVICE_NAME);
    w.0
}
