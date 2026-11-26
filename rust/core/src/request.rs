//! ERC-4527 messages: the `crypto-hdkey` account export, `eth-sign-request`
//! parsing and checking, review building and `eth-signature` output.
//!
//! CBOR layouts follow ERC-4527 and the UR registry (BCR-2020-007 for
//! crypto-hdkey / crypto-keypath / crypto-coin-info). The crypto-hdkey field
//! choice and the signature `v` convention follow Keystone firmware (MIT), see
//! NOTICE.

use crate::cbor::{self, find, Value, Writer};
use crate::display::{describe_call, Call, FieldKind, ReviewField, Tokens};
use crate::error::{BunkerError, Result};
use crate::keys::{self, checksum_address, AccountPub, ACCOUNT_PATH};
use crate::tx::{self, Tx, TxKind};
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
    w.uint(1).array(6).uint(44).bool(true).uint(60).bool(true).uint(0).bool(true);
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

/// A request that passed every check, ready to review. Built from public
/// account data only.
pub struct PublicChecked {
    pub request: SignRequest,
    pub tx: Tx,
    pub index: u32,
    pub from: [u8; 20],
}

/// A request that passed every check, ready to review or sign.
pub struct Checked {
    pub request: SignRequest,
    pub tx: Tx,
    pub index: u32,
    pub key: k256::ecdsa::SigningKey,
    pub from: [u8; 20],
}

/// Every check that decides whether Bunker will touch a request. Review (with
/// or without the seed) and signing all run this on the raw request bytes.
pub fn check_public(cbor_bytes: &[u8], account: &AccountPub, testnet: bool) -> Result<PublicChecked> {
    let request = parse_sign_request(cbor_bytes)?;
    let expected = expected_chain(testnet);
    let tx = match request.data_type {
        1 => tx::parse_legacy(&request.sign_data)?,
        4 => tx::parse_typed(&request.sign_data)?,
        2 => {
            return Err(BunkerError::NotSupported {
                message: "Signing typed data (EIP-712) is not supported yet.".into(),
            })
        }
        3 => {
            return Err(BunkerError::NotSupported {
                message: "Signing personal messages is not supported yet.".into(),
            })
        }
        t => return Err(bad(&format!("unknown data type {t}"))),
    };
    match request.chain_id {
        Some(c) if c == expected => {}
        Some(c) => {
            return Err(BunkerError::wrong_chain(format!(
                "The request is for chain {c} but Bunker signs only for {} (chain {expected}).",
                chain_name(expected)
            )))
        }
        None => return Err(BunkerError::wrong_chain("The request does not name a chain.")),
    }
    tx::check_chain(&tx, expected)?;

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
    Ok(PublicChecked { request, tx, index, from })
}

/// [`check_public`] with the account derived from the seed, plus the signing
/// key, whose address must be the one the public check derived.
pub fn check<S: AsRef<[u8]> + ?Sized>(cbor_bytes: &[u8], seed: &S, testnet: bool) -> Result<Checked> {
    let PublicChecked { request, tx, index, from } = check_public(cbor_bytes, &AccountPub::from_seed(seed)?, testnet)?;
    let key = keys::signing_key(seed, index)?;
    if keys::address_of(key.verifying_key()) != from {
        return Err(BunkerError::internal("Public and private key derivation disagree."));
    }
    Ok(Checked { request, tx, index, key, from })
}

// ---- review -----------------------------------------------------------------------

/// Everything the review screen shows; all values come from the decoded
/// transaction and this device's keys, nothing from the hot wallet's text.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TxReview {
    /// What the transaction does, e.g. "Send BNB", "Send token".
    pub title: String,
    pub chain_name: String,
    pub chain_id: u64,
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
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// The review of a checked request, built-in tokens only. Same output for
/// seed and public checks.
pub fn build_review(c: &Checked) -> Result<TxReview> {
    build_review_with(c, &Tokens::builtin())
}

pub fn build_review_public(c: &PublicChecked) -> Result<TxReview> {
    build_review_public_with(c, &Tokens::builtin())
}

/// [`build_review`] with token symbols from `tokens`.
pub fn build_review_with(c: &Checked, tokens: &Tokens) -> Result<TxReview> {
    review_of(&c.request, &c.tx, c.index, &c.from, tokens)
}

pub fn build_review_public_with(c: &PublicChecked, tokens: &Tokens) -> Result<TxReview> {
    review_of(&c.request, &c.tx, c.index, &c.from, tokens)
}

fn review_of(request: &SignRequest, tx: &Tx, index: u32, from: &[u8; 20], tokens: &Tokens) -> Result<TxReview> {
    let Some(to) = tx.to else {
        return Err(BunkerError::cannot_display(
            "This is a contract creation, a contract call Bunker cannot show. It was not signed.",
        ));
    };
    let mut warnings = Vec::new();
    let mut details = Vec::new();
    let (title, mut fields) = if tx.data.is_empty() {
        (
            "Send BNB".to_string(),
            vec![
                ReviewField::new("To", checksum_address(&to), FieldKind::Address),
                ReviewField::new("Amount", bnb(&tx.value), FieldKind::Amount),
            ],
        )
    } else {
        let d = describe_call(&Call { chain_id: tx.chain_id, from: *from, to, value: tx.value, data: &tx.data, tokens })?;
        warnings.extend(d.warnings);
        details = d.details;
        let mut f = d.fields;
        f.push(ReviewField::new("BNB sent with call", bnb(&tx.value), FieldKind::Amount));
        if !tx.value.is_zero() {
            warnings.push("This contract call also sends BNB.".into());
        }
        (d.title, f)
    };
    let max_fee = tx.max_fee_wei()?;
    if max_fee.to_be_bytes() > U256::from_u64(HIGH_FEE_WEI).to_be_bytes() {
        warnings.push(format!("The maximum network fee is high: {}. Check the gas limit and gas price.", bnb(&max_fee)));
    }
    if !tx.value.is_zero() && max_fee.to_be_bytes() > tx.value.to_be_bytes() {
        warnings.push(format!(
            "The maximum network fee ({}) is more than the BNB being sent ({}).",
            bnb(&max_fee),
            bnb(&tx.value)
        ));
    }
    fields.push(ReviewField::new("Max network fee", bnb(&max_fee), FieldKind::Amount));
    fields.push(ReviewField::new("Gas limit", tx.gas_limit.to_string(), FieldKind::Raw));
    match tx.max_priority_fee {
        None => fields.push(ReviewField::new("Gas price", gwei(&tx.fee_per_gas), FieldKind::Raw)),
        Some(p) => {
            fields.push(ReviewField::new("Max fee per gas", gwei(&tx.fee_per_gas), FieldKind::Raw));
            fields.push(ReviewField::new("Max priority fee", gwei(&p), FieldKind::Raw));
        }
    }
    fields.push(ReviewField::new("Nonce", tx.nonce.to_string(), FieldKind::Raw));
    Ok(TxReview {
        title,
        chain_name: chain_name(tx.chain_id).into(),
        chain_id: tx.chain_id,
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
    })
}

// ---- signing ----------------------------------------------------------------------

/// r || s || v as MetaMask's QR keyring applies it: v = recid + 35 + 2*chainId
/// for legacy EIP-155, v = recid (yParity) for typed transactions.
pub fn sign_tx(c: &Checked) -> Result<[u8; 65]> {
    let (sig, recid) = c.key.sign_prehash_recoverable(&c.tx.signing_hash);
    // k256 already normalises to low-s and adjusts the recovery id.
    if sig.normalize_s() != sig {
        return Err(BunkerError::internal("Signing produced a high-s signature."));
    }
    let rec = recid.is_y_odd() as u64;
    let v = match c.tx.kind {
        TxKind::Legacy => rec + 35 + 2 * c.tx.chain_id,
        TxKind::Eip1559 => rec,
    };
    let v = u8::try_from(v).map_err(|_| BunkerError::internal("Signature v does not fit a byte."))?;
    let mut out = [0u8; 65];
    out[..64].copy_from_slice(&sig.to_bytes());
    out[64] = v;
    Ok(out)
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
