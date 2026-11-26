//! Blind signing through the exports and the internal review/sign paths:
//! what becomes a [`ReviewKind::BlindTransaction`] with `allow_blind`, what
//! never does, and review/sign parity.

use super::*;
use crate::blind::{calldata_fingerprint, BLIND_NOTICE, BLIND_TITLE};
use crate::cbor::{self, Writer};
use crate::display::hex20;
use crate::request::ReviewKind;

const MN: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const XPUB: &str = "[73c5da0a/44'/60'/0']xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt";
const ME: &str = "0x9858EfFD232B4033E47d90003D41EC34EcaEda94";

// ---- builders ----------------------------------------------------------------------

fn rlp_str(b: &[u8]) -> Vec<u8> {
    if b.len() == 1 && b[0] < 0x80 {
        return b.to_vec();
    }
    let mut v = rlp_len(0x80, b.len());
    v.extend_from_slice(b);
    v
}

fn rlp_len(base: u8, n: usize) -> Vec<u8> {
    if n <= 55 {
        vec![base + n as u8]
    } else if n < 256 {
        vec![base + 56, n as u8]
    } else {
        vec![base + 57, (n >> 8) as u8, n as u8]
    }
}

fn rlp_list(items: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = items.concat();
    let mut v = rlp_len(0xc0, body.len());
    v.extend(body);
    v
}

fn be(v: u128) -> Vec<u8> {
    v.to_be_bytes()
        .iter()
        .copied()
        .skip_while(|&b| b == 0)
        .collect()
}

/// Legacy EIP-155: nonce 3, 1 gwei, gas 200 000.
fn legacy(to: &[u8], value: u128, data: &[u8], chain: u64) -> Vec<u8> {
    rlp_list(&[
        rlp_str(&be(3)),
        rlp_str(&be(1_000_000_000)),
        rlp_str(&be(200_000)),
        rlp_str(to),
        rlp_str(&be(value)),
        rlp_str(data),
        rlp_str(&be(chain.into())),
        rlp_str(&[]),
        rlp_str(&[]),
    ])
}

/// EIP-1559 on chain 56 with an access list.
fn eip1559_with(to: &[u8], data: &[u8], access_list: Vec<u8>) -> Vec<u8> {
    let mut v = vec![0x02];
    v.extend(rlp_list(&[
        rlp_str(&be(56)),
        rlp_str(&be(4)),
        rlp_str(&be(1_000_000_000)),
        rlp_str(&be(3_000_000_000)),
        rlp_str(&be(300_000)),
        rlp_str(to),
        rlp_str(&[]),
        rlp_str(data),
        access_list,
    ]));
    v
}

/// EIP-1559: nonce 4, priority 1 gwei, max 3 gwei, gas 300 000.
fn eip1559(to: &[u8], value: u128, data: &[u8], chain: u64) -> Vec<u8> {
    let mut v = vec![0x02];
    v.extend(rlp_list(&[
        rlp_str(&be(chain.into())),
        rlp_str(&be(4)),
        rlp_str(&be(1_000_000_000)),
        rlp_str(&be(3_000_000_000)),
        rlp_str(&be(300_000)),
        rlp_str(to),
        rlp_str(&be(value)),
        rlp_str(data),
        rlp_list(&[]),
    ]));
    v
}

fn request_with(sign_data: &[u8], data_type: u64, chain: Option<u64>, fp: u32) -> Vec<u8> {
    let mut w = Writer::new();
    w.map(4 + chain.is_some() as usize);
    w.uint(1).tag(37).bytes(&[7u8; 16]);
    w.uint(2).bytes(sign_data);
    w.uint(3).uint(data_type);
    if let Some(c) = chain {
        w.uint(4).uint(c);
    }
    w.uint(5).tag(304).map(2).uint(1).array(10);
    for (i, h) in [(44, true), (60, true), (0, true), (0, false), (0, false)] {
        w.uint(i).bool(h);
    }
    w.uint(2).uint(u64::from(fp));
    w.0
}

fn request(sign_data: &[u8], data_type: u64, chain: Option<u64>) -> Vec<u8> {
    request_with(sign_data, data_type, chain, 0x73c5da0a)
}

fn tx_request(tx: &[u8], chain: u64) -> Vec<u8> {
    let data_type = if tx[0] == 0x02 { 4 } else { 1 };
    request(tx, data_type, Some(chain))
}

/// An unknown function on an unknown contract.
fn unknown_call() -> Vec<u8> {
    let mut d = vec![0x12, 0x34, 0x56, 0x78];
    d.extend([0u8; 31]);
    d.push(7);
    d
}

const UNKNOWN_CONTRACT: [u8; 20] = [0x44; 20];
const USDT: [u8; 20] = hex20("55d398326f99059ff775485246999027b3197955");
const WBNB: [u8; 20] = hex20("bb4cdb9cbd36b01bd1cbaebf2de08d9173bc095c");
/// PancakeSwap Infinity Universal Router.
const ROUTER: [u8; 20] = hex20("d9c500dff816a1da21a48a732d3498bf09dc9aeb");

// ---- the paths under test ---------------------------------------------------------

/// Every review path (phrase, public, wallet secret) and the review the
/// signing path rebuilds: all must agree, errors included. Returns the
/// review and, when it was signed, the signature CBOR.
fn all_paths(req: &[u8], testnet: bool, allow_blind: bool) -> (Result<TxReview>, Option<Vec<u8>>) {
    let public = review_sign_request_public(XPUB.into(), req.to_vec(), testnet, allow_blind);
    let phrase = review_sign_request(MN.into(), req.to_vec(), testnet, allow_blind);
    assert_eq!(phrase, public);
    let secret = wallet::bip39_wallet_secret(MN.into()).unwrap();
    let wallet =
        wallet::wallet_review_sign_request(secret.clone(), req.to_vec(), testnet, allow_blind);
    assert_eq!(wallet, public);
    let signed = sign_with_key(
        MN,
        XPUB,
        req,
        testnet,
        allow_blind,
        None,
        &tokenlist::TOKEN_LIST_PUBLIC_KEY,
    );
    let sig = match signed {
        Ok((r, cbor)) => {
            assert_eq!(Ok(r), public);
            Some(cbor)
        }
        Err(e) => {
            assert_eq!(Err(e), public);
            None
        }
    };
    // The FFI sign exports succeed and fail together with the review.
    assert_eq!(
        sign_request(
            MN.into(),
            XPUB.into(),
            req.to_vec(),
            testnet,
            allow_blind,
            200
        )
        .is_ok(),
        public.is_ok()
    );
    assert_eq!(
        wallet::wallet_sign_request(secret, XPUB.into(), req.to_vec(), testnet, allow_blind, 200)
            .is_ok(),
        public.is_ok()
    );
    (public, sig)
}

fn field<'a>(r: &'a TxReview, label: &str) -> &'a str {
    &r.fields
        .iter()
        .find(|f| f.label == label)
        .unwrap_or_else(|| panic!("no field {label}: {:?}", r.fields))
        .value
}

/// The 65-byte signature in an eth-signature CBOR recovers to the request's
/// account.
fn assert_signature_recovers(req: &[u8], testnet: bool, sig_cbor: &[u8]) {
    use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
    let v = cbor::decode(sig_cbor).unwrap();
    let m = v.map_with_keys(&[1, 2, 3]).unwrap();
    let Some(cbor::Value::Bytes(sig)) = cbor::find(&m, 2) else {
        panic!("no signature")
    };
    let seed = keys::seed_from_phrase(MN).unwrap();
    let c = request::check(req, &seed, testnet).unwrap();
    let tx = c.payload.tx().unwrap();
    let recid = match tx.kind {
        crate::tx::TxKind::Legacy => u64::from(sig[64]) - 35 - 2 * tx.chain_id,
        crate::tx::TxKind::Eip1559 => u64::from(sig[64]),
    };
    let s = Signature::from_slice(&sig[..64]).unwrap();
    assert_eq!(s.normalize_s(), s);
    let key = VerifyingKey::recover_from_prehash(
        &c.payload.signing_hash(),
        &s,
        RecoveryId::from_byte(recid as u8).unwrap(),
    )
    .unwrap();
    // The request's account (account 0 unless a mutation changed the path).
    assert_eq!(keys::address_of(&key), c.from);
}

// ---- tests ---------------------------------------------------------------------------

#[test]
fn an_unknown_call_needs_the_flag_and_then_reviews_blind() {
    let data = unknown_call();
    for tx in [
        legacy(&UNKNOWN_CONTRACT, 0, &data, 56),
        eip1559(&UNKNOWN_CONTRACT, 0, &data, 56),
    ] {
        let req = tx_request(&tx, 56);
        let (off, sig) = all_paths(&req, false, false);
        let e = off.unwrap_err();
        assert!(matches!(e, BunkerError::NeedsBlindSigning { .. }), "{e:?}");
        assert!(e.message().contains("function 0x12345678"), "{e}");
        assert!(sig.is_none());

        let (on, sig) = all_paths(&req, false, true);
        let r = on.unwrap();
        assert_eq!(r.kind, ReviewKind::BlindTransaction);
        assert_eq!(r.title, BLIND_TITLE);
        assert_eq!(r.notice.as_deref(), Some(BLIND_NOTICE));
        assert_eq!(r.chain_id, 56);
        assert_eq!(r.from_address, ME);
        assert_eq!(
            field(&r, "Contract"),
            keys::checksum_address(&UNKNOWN_CONTRACT)
        );
        assert_eq!(field(&r, "Contract is"), "Unknown contract");
        assert_eq!(field(&r, "Function"), "0x12345678 (not in Bunker's table)");
        assert_eq!(field(&r, "Calldata length"), "36 bytes");
        assert_eq!(
            field(&r, "Calldata fingerprint"),
            calldata_fingerprint(&data)
        );
        assert_eq!(field(&r, "Calldata fingerprint").len(), 8);
        assert_eq!(field(&r, "BNB sent with call"), "0 BNB");
        assert!(r.fields.iter().any(|f| f.label == "Max network fee"));
        assert!(r.details.is_empty());
        let nonce = if tx[0] == 0x02 { "4" } else { "3" };
        assert_eq!(field(&r, "Nonce"), nonce);
        assert_signature_recovers(&req, false, &sig.unwrap());
    }
}

#[test]
fn blind_reviews_name_known_contracts_and_selectors_and_keep_warnings() {
    // setApprovalForAll(0x66.., true) on a built-in token address.
    let mut data = vec![0xa2, 0x2c, 0xb4, 0x65];
    data.extend(abi::encode(&[
        abi::AbiValue::Address([0x66; 20]),
        abi::AbiValue::Bool(true),
    ]));
    let req = tx_request(&legacy(&USDT, 0, &data, 56), 56);
    let r = all_paths(&req, false, true).0.unwrap();
    assert_eq!(field(&r, "Contract is"), "Known token: USDT");
    assert!(
        field(&r, "Function").starts_with("0xa22cb465 setApprovalForAll(address,bool) (guessed")
    );
    assert!(
        r.warnings.iter().any(|w| w.contains("every NFT")),
        "{:?}",
        r.warnings
    );

    // An unknown selector on a known router, with BNB
    // attached and a fee above the warning line.
    let tx = rlp_list(&[
        rlp_str(&be(3)),
        rlp_str(&be(500_000_000_000)), // 500 gwei
        rlp_str(&be(200_000)),         // 0.1 BNB max fee
        rlp_str(&ROUTER),
        rlp_str(&be(10_000_000_000_000_000)), // 0.01 BNB
        rlp_str(&unknown_call()),
        rlp_str(&be(56)),
        rlp_str(&[]),
        rlp_str(&[]),
    ]);
    let req = tx_request(&tx, 56);
    let r = all_paths(&req, false, true).0.unwrap();
    assert_eq!(r.kind, ReviewKind::BlindTransaction);
    assert!(
        field(&r, "Contract is") == "Known protocol: PancakeSwap Infinity Universal Router",
        "{}",
        field(&r, "Contract is")
    );
    assert_eq!(field(&r, "BNB sent with call"), "0.01 BNB");
    assert!(r
        .warnings
        .contains(&"This contract call also sends BNB.".to_string()));
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("maximum network fee is high")),
        "{:?}",
        r.warnings
    );
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("more than the BNB being sent")),
        "{:?}",
        r.warnings
    );
}

#[test]
fn a_descriptor_contract_is_a_known_protocol() {
    let d = crate::erc7730::descriptors()
        .unwrap()
        .iter()
        .find(|d| {
            d.deployments
                .iter()
                .any(|(c, a)| *c == 56 && display::builtin_token(56, a).is_none())
        })
        .unwrap();
    let to = d
        .deployments
        .iter()
        .find(|(c, a)| *c == 56 && display::builtin_token(56, a).is_none())
        .unwrap()
        .1;
    let req = tx_request(&legacy(&to, 0, &unknown_call(), 56), 56);
    let r = all_paths(&req, false, true).0.unwrap();
    let want = crate::erc7730::protocol_at(56, &to).unwrap().unwrap();
    assert!(want.starts_with(&d.owner));
    assert_eq!(field(&r, "Contract is"), format!("Known protocol: {want}"));
}

#[test]
fn the_flag_changes_nothing_a_handler_can_show() {
    let mut transfer = vec![0xa9, 0x05, 0x9c, 0xbb];
    transfer.extend(abi::encode(&[
        abi::AbiValue::Address([0x66; 20]),
        abi::AbiValue::Uint(uint::U256::from_u64(5)),
    ]));
    for tx in [
        legacy(&[0x35; 20], 1_500_000_000_000_000_000, &[], 56),
        legacy(&USDT, 0, &transfer, 56),
        eip1559(&USDT, 0, &transfer, 56),
    ] {
        let req = tx_request(&tx, 56);
        let off = all_paths(&req, false, false).0.unwrap();
        let on = all_paths(&req, false, true).0.unwrap();
        assert_eq!(off, on);
        assert_eq!(on.kind, ReviewKind::Transaction);
        assert_eq!(on.notice, None);
    }
}

#[test]
fn typed_data_and_messages_are_never_blind() {
    let unknown_typed = br#"{"types":{"EIP712Domain":[{"name":"name","type":"string"},{"name":"chainId","type":"uint256"},{"name":"verifyingContract","type":"address"}],"Mail":[{"name":"contents","type":"string"}]},"primaryType":"Mail","domain":{"name":"Ether Mail","chainId":56,"verifyingContract":"0xCcCCccccCCCCcCCCCCCcCcCccCcCCCcCcccccccC"},"message":{"contents":"Hello"}}"#;
    let refused_typed = request(unknown_typed, 2, None);
    let hex_message = request(&[0xde; 32], 3, None);
    let tx_as_message = request(&legacy(&UNKNOWN_CONTRACT, 0, &unknown_call(), 56), 3, None);
    for req in [&refused_typed, &hex_message, &tx_as_message] {
        let off = all_paths(req, false, false).0.unwrap_err();
        let on = all_paths(req, false, true).0.unwrap_err();
        assert_eq!(off, on);
        assert!(matches!(on, BunkerError::CannotDisplay { .. }), "{on:?}");
    }
    // A message Bunker can show is still a message review, flag or not.
    let hello = request(b"hello", 3, None);
    let r = all_paths(&hello, false, true).0.unwrap();
    assert_eq!(r.kind, ReviewKind::Message);
    assert_eq!(all_paths(&hello, false, false).0.unwrap(), r);
}

#[test]
fn refusals_other_than_no_handler_stay_refused() {
    let data = unknown_call();
    let mut cases: Vec<(&str, Vec<u8>, bool)> = Vec::new();
    // Known ERC-20 selector, malformed: an address with dirty high bytes,
    // and calldata cut short. The ERC-20 handler matches and refuses.
    let mut dirty = vec![0xa9, 0x05, 0x9c, 0xbb];
    dirty.extend(abi::encode(&[
        abi::AbiValue::Address([0x66; 20]),
        abi::AbiValue::Uint(uint::U256::from_u64(5)),
    ]));
    dirty[4] = 1;
    cases.push((
        "dirty transfer",
        tx_request(&legacy(&USDT, 0, &dirty, 56), 56),
        false,
    ));
    let short = dirty[..20].to_vec();
    cases.push((
        "short transfer",
        tx_request(&legacy(&USDT, 0, &short, 56), 56),
        false,
    ));
    // A descriptor function with trailing junk (WBNB deposit() plus a byte).
    cases.push((
        "deposit + junk",
        tx_request(&legacy(&WBNB, 0, &[0xd0, 0xe3, 0x0d, 0xb0, 0x00], 56), 56),
        false,
    ));
    // Calldata shorter than a selector.
    cases.push((
        "3-byte calldata",
        tx_request(&legacy(&UNKNOWN_CONTRACT, 0, &[1, 2, 3], 56), 56),
        false,
    ));
    // Contract creation.
    cases.push((
        "creation",
        tx_request(&legacy(&[], 0, &[0x60, 0x80, 0x60, 0x40, 0x52], 56), 56),
        false,
    ));
    // Another chain, the other network, a mismatched request chain.
    cases.push((
        "chain 1",
        tx_request(&legacy(&UNKNOWN_CONTRACT, 0, &data, 1), 1),
        false,
    ));
    cases.push((
        "chain 97, testnet off",
        tx_request(&legacy(&UNKNOWN_CONTRACT, 0, &data, 97), 97),
        false,
    ));
    cases.push((
        "chain 56, testnet on",
        tx_request(&legacy(&UNKNOWN_CONTRACT, 0, &data, 56), 56),
        true,
    ));
    cases.push((
        "request says 97",
        tx_request(&legacy(&UNKNOWN_CONTRACT, 0, &data, 56), 97),
        false,
    ));
    // Another wallet's fingerprint.
    cases.push((
        "fingerprint",
        request_with(
            &legacy(&UNKNOWN_CONTRACT, 0, &data, 56),
            1,
            Some(56),
            0x1234_5678,
        ),
        false,
    ));
    // Trailing bytes after the RLP.
    let mut trailing = legacy(&UNKNOWN_CONTRACT, 0, &data, 56);
    trailing.push(0);
    cases.push(("trailing RLP", tx_request(&trailing, 56), false));
    // An access list.
    let with_list = eip1559_with(
        &UNKNOWN_CONTRACT,
        &data,
        rlp_list(&[rlp_list(&[rlp_str(&[0x11; 20]), rlp_list(&[])])]),
    );
    cases.push(("access list", tx_request(&with_list, 56), false));

    for (name, req, testnet) in cases {
        let off = all_paths(&req, testnet, false).0.unwrap_err();
        let on = all_paths(&req, testnet, true).0.unwrap_err();
        assert_eq!(off, on, "{name}");
        assert!(
            !matches!(on, BunkerError::NeedsBlindSigning { .. }),
            "{name}: {on:?}"
        );
    }
}

/// Every truncation and single-bit mutation of blind requests: the public
/// and seed paths agree with the flag on; an Ok with the flag off is the
/// same with it on; an error with it off is the same error with it on, or
/// (only for NeedsBlindSigning) a blind review; every blind review signs to
/// the account.
#[test]
fn mutations_keep_parity_and_only_no_handler_turns_blind() {
    let seed = keys::seed_from_phrase(MN).unwrap();
    let acct = keys::AccountPub::parse(XPUB).unwrap();
    let tokens = display::Tokens::builtin();
    let review = |m: &[u8], blind: bool| {
        let a = request::check(m, &seed, false)
            .and_then(|c| request::build_review_with(&c, &tokens, blind));
        let b = request::check_public(m, &acct, false)
            .and_then(|c| request::build_review_public_with(&c, &tokens, blind));
        assert_eq!(a, b);
        a
    };
    let mut blind_seen = 0;
    for tx in [
        legacy(&UNKNOWN_CONTRACT, 0, &unknown_call(), 56),
        eip1559(&WBNB, 5, &unknown_call(), 56),
    ] {
        let base = tx_request(&tx, 56);
        let mut variants: Vec<Vec<u8>> = (0..base.len()).map(|n| base[..n].to_vec()).collect();
        for i in 0..base.len() {
            for bit in 0..8 {
                let mut m = base.clone();
                m[i] ^= 1 << bit;
                variants.push(m);
            }
        }
        for m in variants {
            let off = review(&m, false);
            let on = review(&m, true);
            match (&off, &on) {
                (Ok(a), Ok(b)) => assert_eq!(a, b),
                (Err(BunkerError::NeedsBlindSigning { .. }), Ok(b)) => {
                    assert_eq!(b.kind, ReviewKind::BlindTransaction);
                    blind_seen += 1;
                    let c = request::check(&m, &seed, false).unwrap();
                    let sig = request::sign(&c).unwrap();
                    let cbor = request::signature_cbor(c.request.request_id.as_ref(), &sig);
                    assert_signature_recovers(&m, false, &cbor);
                }
                (Err(a), Err(b)) => assert_eq!(a, b),
                _ => panic!("{off:?} became {on:?}"),
            }
        }
    }
    assert!(blind_seen > 100, "{blind_seen}");
}
