//! EIP-712 typed data and personal messages, end to end.
//!
//! `typed_vectors.txt` was produced outside this crate by
//! `tests/xcheck/typed.js`: sign requests built exactly as MetaMask's QR
//! keyring builds them (@metamask/eth-qr-keyring 3.0.2: UTF-8
//! `JSON.stringify(typedData)` as data type 2, or the message bytes as data
//! type 3, no chain id, the account address; Keystone's
//! @keystonehq/bc-ur-registry-eth 0.15.2 `EthSignRequest`), with digests from
//! MetaMask's @metamask/eth-sig-util 8.2.0 (`TypedDataUtils.eip712Hash` V4,
//! `hashPersonalMessage`) and ethers 6.17.0 (`TypedDataEncoder.hash`,
//! `hashMessage`), which agree, and signatures from eth-sig-util
//! `signTypedData` / `personalSign`. `tests/xcheck/typed_check.py` confirms
//! every digest and signature with Python eth_account 0.13.7 (on Python
//! 3.12; eth_account's ABI grammar fails to load on 3.14), and recovers the
//! signer from Bunker's own signatures (`dump_signatures` below).
//! RFC 6979 makes signatures deterministic, so Bunker's must match byte for
//! byte.

use bunker_core::cbor::Writer;
use bunker_core::{eip712, BunkerError, ReviewKind, TxReview};

const MN: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
const XPUB: &str = "[73c5da0a/44'/60'/0']xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt";
const ME: &str = "0x9858EfFD232B4033E47d90003D41EC34EcaEda94";
const VECTORS: &str = include_str!("typed_vectors.txt");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

struct SignVector {
    name: &'static str,
    request: Vec<u8>,
    digest: &'static str,
    signature: &'static str,
}

fn sign_vectors() -> Vec<SignVector> {
    VECTORS
        .lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split(' ').collect();
            (p[0] == "sign").then(|| SignVector {
                name: p[1],
                request: unhex(p[2]),
                digest: p[3],
                signature: p[4],
            })
        })
        .collect()
}

fn vector(name: &str) -> SignVector {
    sign_vectors().into_iter().find(|v| v.name == name).unwrap()
}

/// Both review exports on the same bytes; they must agree, errors included.
fn review(req: &[u8], testnet: bool) -> Result<TxReview, BunkerError> {
    let public = bunker_core::review_sign_request_public(XPUB.into(), req.to_vec(), testnet, false);
    let with_seed = bunker_core::review_sign_request(MN.into(), req.to_vec(), testnet, false);
    assert_eq!(public, with_seed);
    public
}

/// The 65-byte signature from Bunker's `eth-signature` CBOR.
fn sign(req: &[u8], testnet: bool) -> Result<Vec<u8>, BunkerError> {
    let out = bunker_core::sign_request_cbor(MN, XPUB, req, testnet, false)?;
    let v = bunker_core::cbor::decode(&out).unwrap();
    let m = v.map_with_keys(&[1, 2, 3]).unwrap();
    match bunker_core::cbor::find(&m, 2).unwrap() {
        bunker_core::cbor::Value::Bytes(b) => Ok(b.clone()),
        _ => panic!("signature is not bytes"),
    }
}

/// A refusal is the same error in review and signing.
fn refused(req: &[u8], testnet: bool) -> BunkerError {
    let e = review(req, testnet).unwrap_err();
    assert_eq!(sign(req, testnet).unwrap_err(), e);
    e
}

fn fields(r: &TxReview) -> Vec<(String, String)> {
    r.fields
        .iter()
        .map(|f| (f.label.clone(), f.value.clone()))
        .collect()
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// An eth-sign-request like MetaMask's: no chain id unless `chain` is set.
fn request(sign_data: &[u8], data_type: u64, chain: Option<u64>) -> Vec<u8> {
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
    w.uint(2).uint(0x73c5da0a);
    w.0
}

/// The typed-data JSON inside a vector's request.
fn document(v: &SignVector) -> String {
    String::from_utf8(
        bunker_core::request::parse_sign_request(&v.request)
            .unwrap()
            .sign_data,
    )
    .unwrap()
}

// ---- cross-implementation vectors ---------------------------------------------------

#[test]
fn digests_and_signatures_match_metamask_ethers_and_eth_account() {
    let vs = sign_vectors();
    assert_eq!(vs.len(), 7);
    for v in &vs {
        let req = bunker_core::request::parse_sign_request(&v.request).unwrap();
        assert_eq!(req.chain_id, None, "{}: MetaMask sends no chain id", v.name);
        let r = review(&v.request, false).unwrap_or_else(|e| panic!("{}: {e}", v.name));
        assert_eq!(r.signing_hash, format!("0x{}", v.digest), "{}", v.name);
        assert_eq!(r.from_address, ME);
        assert!(r.notice.is_some(), "{}", v.name);
        let sig = sign(&v.request, false).unwrap();
        assert_eq!(hex(&sig), v.signature, "{}", v.name);
        assert!(
            sig[64] == 27 || sig[64] == 28,
            "{}: v = {}",
            v.name,
            sig[64]
        );
        assert_recovers(&sig, v.digest);
    }
}

#[test]
fn hashing_matches_for_documents_bunker_cannot_show() {
    let mut n = 0;
    for l in VECTORS.lines() {
        let p: Vec<&str> = l.split(' ').collect();
        if p[0] != "hash" {
            continue;
        }
        let doc = unhex(p[2]);
        assert_eq!(hex(&eip712::parse(&doc).unwrap().digest), p[3], "{}", p[1]);
        // No handler shows them: refused for review and signing alike.
        let e = refused(&request(&doc, 2, None), false);
        assert!(
            matches!(e, BunkerError::CannotDisplay { .. }),
            "{}: {e:?}",
            p[1]
        );
        assert!(
            e.message()
                .starts_with("Bunker can't show this typed data, so it won't sign it."),
            "{e}"
        );
        n += 1;
    }
    assert_eq!(n, 3);
}

/// Recover with k256 from the digest; v must be 27 + recovery id.
fn assert_recovers(sig: &[u8], digest: &str) {
    use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
    let s = Signature::from_slice(&sig[..64]).unwrap();
    assert_eq!(s.normalize_s(), s, "high s");
    let key = VerifyingKey::recover_from_prehash(
        &unhex(digest),
        &s,
        RecoveryId::from_byte(sig[64] - 27).unwrap(),
    )
    .unwrap();
    assert_eq!(
        bunker_core::keys::checksum_address(&bunker_core::keys::address_of(&key)),
        ME
    );
}

// ---- renders --------------------------------------------------------------------------

#[test]
fn permit2_renders() {
    let r = review(&vector("pancake_permit2_single").request, false).unwrap();
    assert_eq!(r.kind, ReviewKind::TypedData);
    assert_eq!(r.title, "Authorize spending of token");
    assert_eq!(r.tx_type, "EIP-712 typed data");
    assert_eq!((r.chain_id, r.chain_name.as_str()), (56, "BNB Smart Chain"));
    assert_eq!(
        fields(&r),
        pairs(&[
            ("Protocol", "PancakeSwap"),
            (
                "Contract",
                "Permit2 0x31c2F6fcFf4F8759b3Bd5Bf0e1084A055615c768"
            ),
            ("Spender", "0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB"),
            (
                "Amount allowance",
                "Unlimited USDT (0x55d398326f99059fF775485246999027B3197955)"
            ),
            (
                "Approval expires",
                "never expires (281474976710655, the uint48 maximum)"
            ),
        ])
    );
    let details: Vec<&str> = r.details.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(
        details,
        [
            "details.nonce",
            "sigDeadline",
            "domain.name",
            "Primary type",
            "Domain hash",
            "Message hash"
        ]
    );
    assert!(r.warnings[0].contains("\"Unlimited\""), "{:?}", r.warnings);
    assert_eq!(
        r.notice.as_deref(),
        Some(
            "Off-chain signature. Signing this can let 0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB take tokens from this \
             account later, without another approval or transaction."
        )
    );

    let r = review(&vector("uniswap_permit2_batch").request, false).unwrap();
    assert_eq!(r.title, "Authorize spending of tokens");
    assert_eq!(
        fields(&r)[2..],
        pairs(&[
            ("Spender", "0x2222222222222222222222222222222222222222"),
            ("Amount allowance (1 of 2)", "25 USDT"),
            ("Amount allowance (2 of 2)", "1.5 WBNB"),
            ("Approval expires (1 of 2)", "2026-01-01 00:00:00 UTC"),
            ("Approval expires (2 of 2)", "2026-01-01 00:00:00 UTC"),
        ])[..]
    );
    let details: Vec<&str> = r.details.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(
        &details[..3],
        ["details[0].nonce", "details[1].nonce", "sigDeadline"]
    );

    let r = review(&vector("uniswap_permit2_transfer_from").request, false).unwrap();
    assert_eq!(r.title, "Authorize token transfer");
    assert_eq!(
        fields(&r)[2..],
        pairs(&[
            ("Spender", "0x3333333333333333333333333333333333333333"),
            ("Amount", "1 WBNB"),
            ("Deadline", "2026-01-01 00:00:00 UTC"),
        ])[..]
    );
}

#[test]
fn eip2612_permit_renders_for_any_token() {
    let r = review(&vector("eip2612_usdt").request, false).unwrap();
    assert_eq!(r.title, "Permit token spending");
    assert_eq!(
        fields(&r),
        pairs(&[
            ("Token", "USDT 0x55d398326f99059fF775485246999027B3197955"),
            (
                "Owner",
                "0x9858EfFD232B4033E47d90003D41EC34EcaEda94 (this account)"
            ),
            ("Spender", "0x4444444444444444444444444444444444444444"),
            ("Allowance", "100 USDT"),
            ("Valid until", "2026-01-01 00:00:00 UTC"),
            ("Permit nonce", "0"),
        ])
    );
    assert_eq!(
        r.warnings,
        ["The spender will be able to move this amount of the token from this account."]
    );
    assert!(r.notice.unwrap().contains(
        "can let 0x4444444444444444444444444444444444444444 take USDT from this account later"
    ));

    let r = review(&vector("eip2612_unknown_unlimited").request, false).unwrap();
    assert_eq!(
        fields(&r)[0].1,
        "Unknown token 0x5555555555555555555555555555555555555555"
    );
    assert_eq!(fields(&r)[3].1, "Unlimited");
    assert!(fields(&r)[4].1.starts_with("never expires ("));
    assert_eq!(
        r.warnings[0],
        bunker_core::display::UNKNOWN_CONTRACT_WARNING
    );
    assert!(r.warnings[1].starts_with("Unlimited permit"));
}

/// A permit document with the given owner, value and deadline, on `token`.
fn permit(token: &str, owner: &str, value: &str, deadline: &str, chain: &str) -> String {
    format!(
        r#"{{"types":{{"EIP712Domain":[{{"name":"name","type":"string"}},{{"name":"chainId","type":"uint256"}},{{"name":"verifyingContract","type":"address"}}],"Permit":[{{"name":"owner","type":"address"}},{{"name":"spender","type":"address"}},{{"name":"value","type":"uint256"}},{{"name":"nonce","type":"uint256"}},{{"name":"deadline","type":"uint256"}}]}},"primaryType":"Permit","domain":{{"name":"T","chainId":{chain},"verifyingContract":"{token}"}},"message":{{"owner":"{owner}","spender":"0x4444444444444444444444444444444444444444","value":"{value}","nonce":"1","deadline":"{deadline}"}}}}"#
    )
}

#[test]
fn eip2612_warnings() {
    const USDT: &str = "0x55d398326f99059fF775485246999027B3197955";
    let r = |doc: String| review(&request(doc.as_bytes(), 2, None), false).unwrap();
    // Near-unlimited: 10^15 USDT.
    let x = r(permit(
        USDT,
        ME,
        &format!("1{}", "0".repeat(33)),
        "1767225600",
        "56",
    ));
    assert!(
        x.warnings[0].starts_with("Near-unlimited permit"),
        "{:?}",
        x.warnings
    );
    // Owner other than this account.
    let x = r(permit(
        USDT,
        "0x1111111111111111111111111111111111111111",
        "5",
        "1767225600",
        "56",
    ));
    assert!(x.warnings.iter().any(|w| w.starts_with(
        "The permit's owner is 0x1111111111111111111111111111111111111111, not this account"
    )));
    assert_eq!(
        fields(&x)[1].1,
        "0x1111111111111111111111111111111111111111"
    );
    // Zero value: a revocation; a deadline past the year 9999 never expires.
    let x = r(permit(USDT, ME, "0", "300000000000", "56"));
    assert_eq!(x.title, "Permit: revoke token allowance");
    assert_eq!(fields(&x)[4].1, "never expires (300000000000)");
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    // A token from a signed list is named by it (same path as transactions):
    // covered by the unit tests of display::Tokens; here the built-in list.
    assert_eq!(
        fields(&r(permit(USDT, ME, "1", "1", "56")))[3].1,
        "0.000000000000000001 USDT"
    );
}

#[test]
fn personal_message_renders() {
    let r = review(&vector("personal_sign_in").request, false).unwrap();
    assert_eq!(r.kind, ReviewKind::Message);
    assert_eq!(r.title, "Sign message");
    assert_eq!(r.chain_id, 0);
    assert_eq!(r.tx_type, "Personal message (EIP-191)");
    assert_eq!(r.fields[0].label, "Message");
    assert!(r.fields[0]
        .value
        .starts_with("Sign in to example.com\n\nURI: https://example.com\n"));
    assert!(r
        .notice
        .unwrap()
        .contains("can authorize a login or an off-chain action"));
    assert!(!r.is_testnet);
    // A message that names no chain is fine in either Testnet setting.
    let text = r.fields[0].value.clone();
    let t = review(&request(text.as_bytes(), 3, None), true).unwrap();
    assert_eq!(
        (t.chain_id, t.is_testnet, t.chain_name.as_str()),
        (0, false, bunker_core::request::MESSAGE_CHAIN_NAME)
    );
    // A request chain id of 56 or 97 names the chain.
    let m = review(&request(text.as_bytes(), 3, Some(56)), false).unwrap();
    assert_eq!(
        (m.chain_id, m.is_testnet, m.chain_name.as_str()),
        (56, false, "BNB Smart Chain")
    );
}

#[test]
fn testnet_permit_and_message_are_accepted_with_testnet_on() {
    // An EIP-2612 permit on chain 97: the built-in tokens are mainnet-only,
    // so the token is unknown and its amount raw.
    let doc = permit(
        "0x55d398326f99059fF775485246999027B3197955",
        ME,
        "1000000",
        "1",
        "97",
    );
    for chain in [None, Some(97)] {
        let req = request(doc.as_bytes(), 2, chain);
        let r = review(&req, true).unwrap();
        assert_eq!(
            (r.chain_id, r.is_testnet, r.chain_name.as_str()),
            (97, true, "BNB Smart Chain Testnet")
        );
        assert_eq!(r.kind, ReviewKind::TypedData);
        assert!(r.title.starts_with("Permit"), "{}", r.title);
        assert!(
            fields(&r).iter().any(|(_, v)| v.contains("raw units")),
            "{:?}",
            fields(&r)
        );
        assert!(sign(&req, true).is_ok());
        // With Testnet off: the testnet error, in review and signing alike.
        let e = refused(&req, false);
        assert!(matches!(e, BunkerError::TestnetRequest { .. }), "{e:?}");
        assert_eq!(e.message(), bunker_core::request::TESTNET_REQUEST_MESSAGE);
    }
    // A personal message whose request names chain 97.
    let req = request(b"hello testnet", 3, Some(97));
    let r = review(&req, true).unwrap();
    assert_eq!(
        (r.chain_id, r.is_testnet, r.chain_name.as_str()),
        (97, true, "BNB Smart Chain Testnet")
    );
    assert_eq!(r.kind, ReviewKind::Message);
    let sig = sign(&req, true).unwrap();
    assert_eq!(
        sig,
        sign(&request(b"hello testnet", 3, None), false).unwrap(),
        "the chain does not change a message signature"
    );
    assert!(matches!(
        refused(&req, false),
        BunkerError::TestnetRequest { .. }
    ));
    // The message's own rules come first: an unreadable one is refused as
    // such, not named a testnet request.
    let e = refused(&request(&[0xff; 40], 3, Some(97)), false);
    assert!(matches!(e, BunkerError::CannotDisplay { .. }), "{e:?}");
    // A chain 56 message with Testnet on is the mainnet error.
    let e = refused(&request(b"hello", 3, Some(56)), true);
    assert!(matches!(e, BunkerError::MainnetRequest { .. }), "{e:?}");
    assert_eq!(e.message(), bunker_core::request::MAINNET_REQUEST_MESSAGE);
}

// ---- refusals ---------------------------------------------------------------------------

#[test]
fn refuses_wrong_or_missing_chain() {
    let doc = document(&vector("eip2612_usdt"));
    // Domain chain 1 or 137, or a request chain id of 1: refused in both settings.
    for testnet in [false, true] {
        for c in ["1", "137"] {
            let other = doc.replace("\"chainId\":56", &format!("\"chainId\":{c}"));
            assert!(matches!(
                refused(&request(other.as_bytes(), 2, None), testnet),
                BunkerError::WrongChain { .. }
            ));
        }
        assert!(matches!(
            refused(&request(doc.as_bytes(), 2, Some(1)), testnet),
            BunkerError::WrongChain { .. }
        ));
    }
    // Mainnet typed data with Testnet on: the mainnet error.
    assert!(matches!(
        refused(&request(doc.as_bytes(), 2, None), true),
        BunkerError::MainnetRequest { .. }
    ));
    assert!(review(&request(doc.as_bytes(), 2, Some(56)), false).is_ok());
    // Testnet typed data on testnet is fine.
    let t = doc.replace("\"chainId\":56", "\"chainId\":97");
    assert_eq!(
        review(&request(t.as_bytes(), 2, None), true)
            .unwrap()
            .chain_id,
        97
    );
    // The request and the domain disagree, either way, in either setting:
    // not a testnet/mainnet prompt, a refusal.
    for testnet in [false, true] {
        let e = refused(&request(doc.as_bytes(), 2, Some(97)), testnet);
        assert!(matches!(e, BunkerError::WrongChain { .. }), "{e:?}");
        assert!(e.message().contains("typed data is for chain 56"), "{e}");
        assert!(matches!(
            refused(&request(t.as_bytes(), 2, Some(56)), testnet),
            BunkerError::WrongChain { .. }
        ));
    }
    // No chainId in the domain at all.
    let none = permit(
        "0x55d398326f99059fF775485246999027B3197955",
        ME,
        "1",
        "1",
        "56",
    )
    .replace(r#"{"name":"chainId","type":"uint256"},"#, "")
    .replace(r#""chainId":56,"#, "");
    let e = refused(&request(none.as_bytes(), 2, None), false);
    assert!(matches!(e, BunkerError::WrongChain { .. }), "{e:?}");
    assert!(e.message().contains("does not name a chain"));
    // A message with another request chain id.
    for testnet in [false, true] {
        for c in [1, 137] {
            assert!(matches!(
                refused(&request(b"hello", 3, Some(c)), testnet),
                BunkerError::WrongChain { .. }
            ));
        }
    }
}

#[test]
fn refuses_what_it_cannot_show() {
    let doc = document(&vector("pancake_permit2_single"));
    // Unknown primary type (a well-formed message no handler knows).
    let unknown = doc.replace("PermitSingle", "PermitSingleX");
    let e = refused(&request(unknown.as_bytes(), 2, None), false);
    assert!(matches!(e, BunkerError::CannotDisplay { .. }), "{e:?}");
    assert!(
        e.message()
            .starts_with("Bunker can't show this typed data, so it won't sign it."),
        "{e}"
    );
    // The right type on another contract, or with another domain name.
    let elsewhere = doc.replace(
        "0x31c2F6fcFf4F8759b3Bd5Bf0e1084A055615c768",
        "0x1111111111111111111111111111111111111111",
    );
    assert!(matches!(
        refused(&request(elsewhere.as_bytes(), 2, None), false),
        BunkerError::CannotDisplay { .. }
    ));
    let renamed = doc.replace("\"name\":\"Permit2\"", "\"name\":\"Permit3\"");
    let e = refused(&request(renamed.as_bytes(), 2, None), false);
    assert!(e.message().contains("requires \"Permit2\""), "{e}");
    // A member added to a known type changes the type hash: not matched.
    let extra_member = doc.replace(
        r#"{"name":"sigDeadline","type":"uint256"}]"#,
        r#"{"name":"sigDeadline","type":"uint256"},{"name":"memo","type":"string"}]"#,
    );
    let extra_member = extra_member.replace(
        r#""sigDeadline":"1767225600"}"#,
        r#""sigDeadline":"1767225600","memo":"hi"}"#,
    );
    assert!(matches!(
        refused(&request(extra_member.as_bytes(), 2, None), false),
        BunkerError::CannotDisplay { .. }
    ));
    // A permit without a verifying contract.
    let nvc = permit(
        "0x55d398326f99059fF775485246999027B3197955",
        ME,
        "1",
        "1",
        "56",
    )
    .replace(r#",{"name":"verifyingContract","type":"address"}"#, "")
    .replace(
        r#","verifyingContract":"0x55d398326f99059fF775485246999027B3197955""#,
        "",
    );
    assert!(refused(&request(nvc.as_bytes(), 2, None), false)
        .message()
        .contains("no verifyingContract"));
}

#[test]
fn refuses_malformed_typed_data() {
    let doc = document(&vector("eip2612_usdt"));
    let cases = [
        // An extra field in the message.
        (
            doc.replace(
                r#""deadline":"1767225600""#,
                r#""deadline":"1767225600","extra":"1""#,
            ),
            "does not define",
        ),
        // An extra top-level member.
        (doc.replacen('{', r#"{"extra":1,"#, 1), "top-level member"),
        // A cyclic type.
        (
            doc.replace(
                r#"{"name":"deadline","type":"uint256"}"#,
                r#"{"name":"deadline","type":"Permit"}"#,
            ),
            "cyclic",
        ),
        // An unreferenced type.
        (
            doc.replace(r#""primaryType""#, r#""types2":1,"primaryType""#),
            "top-level member",
        ),
        (
            doc.replace(
                r#""Permit":["#,
                r#""Unused":[{"name":"x","type":"bool"}],"Permit":["#,
            ),
            "not used",
        ),
        // An EIP712Domain member outside the EIP's five.
        (
            doc.replace(
                r#"{"name":"version","type":"string"}"#,
                r#"{"name":"version","type":"string"},{"name":"extra","type":"string"}"#,
            )
            .replace(r#""version":"1""#, r#""version":"1","extra":"x""#),
            "does not define",
        ),
        // A duplicate key.
        (
            doc.replace(r#""nonce":"0""#, r#""nonce":"0","nonce":"1""#),
            "twice",
        ),
        // A value out of range, a missing member.
        (
            doc.replace(r#""nonce":"0""#, r#""nonce":"-1""#),
            "cannot be negative",
        ),
        (doc.replace(r#","nonce":"0""#, ""), "missing"),
    ];
    for (d, want) in cases {
        let e = refused(&request(d.as_bytes(), 2, None), false);
        assert!(matches!(e, BunkerError::Malformed { .. }), "{want}: {e:?}");
        assert!(e.message().contains(want), "{want}: {e}");
    }
    // Oversize: more than 32 KiB of JSON (whitespace padding).
    let big = doc.replacen(
        '{',
        &format!("{{{}", " ".repeat(eip712::MAX_TYPED_DATA_BYTES)),
        1,
    );
    let e = refused(&request(big.as_bytes(), 2, None), false);
    assert!(e.message().contains("more than the 32768"), "{e}");
    // Not JSON, not UTF-8.
    assert!(matches!(
        refused(&request(b"\xff\xfe", 2, None), false),
        BunkerError::Malformed { .. }
    ));
}

#[test]
fn refuses_messages_it_cannot_show() {
    for (m, want) in [
        (b"hello\x00world".to_vec(), "control"),
        (b"\x07bell".to_vec(), "control"),
        ("left\u{202e}right".as_bytes().to_vec(), "direction"),
        (vec![0xde; 32], "32-byte"),
        (format!("0x{}", "5f".repeat(32)).into_bytes(), "32-byte"),
        (vec![0x19, 0x45, 0x74], "0x19"),
        (vec![0xc3, 0x01, 0x02, 0x03], "RLP"),
        (vec![0x80, 0x81, 0xfe], "not text"),
    ] {
        let e = refused(&request(&m, 3, None), false);
        assert!(
            matches!(e, BunkerError::CannotDisplay { .. }),
            "{m:?}: {e:?}"
        );
        assert!(e.message().contains(want), "{m:?}: {e}");
    }
    // A real transaction's unsigned payload sent as a "message".
    let tx = unhex(
        "eb0984b2d05e008252089435353535353535353535353535353535353535358814d1120d7b16000080388080",
    );
    assert!(refused(&request(&tx, 3, None), false)
        .message()
        .contains("RLP"));
}

// ---- parity and robustness ----------------------------------------------------------------

/// Signing re-parses and re-renders: a review/sign pair over the same bytes
/// agrees, and an account key that is not this seed's stops the signature.
#[test]
fn signing_needs_the_reviewed_account() {
    const MN2: &str = "legal winner thank year wave sausage worth useful legal winner thank yellow";
    let other = bunker_core::account_xpub(MN2.into()).unwrap();
    for v in [vector("eip2612_usdt"), vector("personal_sign_in")] {
        let e = bunker_core::sign_request_cbor(MN, &other, &v.request, false, false).unwrap_err();
        assert!(matches!(e, BunkerError::WrongAccount { .. }), "{e:?}");
        assert!(bunker_core::sign_request(
            MN.into(),
            XPUB.into(),
            v.request.clone(),
            false,
            false,
            200
        )
        .is_ok());
    }
}

/// The wallet-secret exports (what the app calls) sign typed data and
/// messages exactly like the phrase exports.
#[test]
fn wallet_secret_exports_sign_typed_data_and_messages() {
    let secret = bunker_core::wallet::bip39_wallet_secret(MN.into()).unwrap();
    for v in [vector("eip2612_usdt"), vector("personal_sign_in")] {
        let r = bunker_core::wallet::wallet_review_sign_request(
            secret.clone(),
            v.request.clone(),
            false,
            false,
        )
        .unwrap();
        assert_eq!(r, review(&v.request, false).unwrap());
        let enc = bunker_core::wallet::wallet_sign_request(
            secret.clone(),
            XPUB.into(),
            v.request.clone(),
            false,
            false,
            1000,
        )
        .unwrap();
        let phrase = bunker_core::sign_request(
            MN.into(),
            XPUB.into(),
            v.request.clone(),
            false,
            false,
            1000,
        )
        .unwrap();
        assert_eq!(
            enc.next_part().unwrap(),
            phrase.next_part().unwrap(),
            "{}",
            v.name
        );
    }
}

/// Every truncation, and four single-bit flips of every byte (bits 0, 1, 5
/// and 7: digits, letter case, quotes and UTF-8), of a typed-data and a
/// message request: the two review paths agree, nothing panics, and every
/// signature Bunker would make recovers to the account.
#[test]
fn no_panics_on_mutated_requests() {
    let seed = bunker_core::keys::seed_from_phrase(MN).unwrap();
    let acct = bunker_core::keys::AccountPub::parse(XPUB).unwrap();
    for name in ["uniswap_permit2_transfer_from", "personal_sign_in"] {
        let base = vector(name).request;
        let mut variants: Vec<Vec<u8>> = (0..base.len()).map(|n| base[..n].to_vec()).collect();
        for i in 0..base.len() {
            for bit in [0, 1, 5, 7] {
                let mut m = base.clone();
                m[i] ^= 1 << bit;
                variants.push(m);
            }
        }
        let mut shown = 0;
        for m in variants {
            use bunker_core::request;
            let a = request::check(&m, &seed, false).and_then(|c| request::build_review(&c));
            let b = request::check_public(&m, &acct, false)
                .and_then(|c| request::build_review_public(&c));
            assert_eq!(a, b);
            if let (Ok(r), Ok(c)) = (a, request::check(&m, &seed, false)) {
                shown += 1;
                let sig = request::sign(&c).unwrap();
                assert_eq!(
                    format!("0x{}", hex(&c.payload.signing_hash())),
                    r.signing_hash
                );
                assert_recovers(&sig, &r.signing_hash[2..]);
            }
        }
        assert!(shown > 1, "{name}");
    }
}

/// Bunker's signatures for the xcheck scripts:
/// `cargo test --test typed_data dump_signatures -- --ignored --nocapture`
#[test]
#[ignore]
fn dump_signatures() {
    for v in sign_vectors() {
        println!(
            "BUNKER {} {}",
            v.name,
            hex(&sign(&v.request, false).unwrap())
        );
        let enc = bunker_core::sign_request(
            MN.into(),
            XPUB.into(),
            v.request.clone(),
            false,
            false,
            1000,
        )
        .unwrap();
        println!("BUNKER_UR {} {}", v.name, enc.next_part().unwrap());
    }
}
