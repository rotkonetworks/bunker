//! PancakeSwap and WBNB on BNB Smart Chain Testnet (chain 97), through the
//! whole request path: an ERC-4527 sign request built here around an
//! unsigned EIP-155 transaction, reviewed with Testnet on.
//!
//! Calldata comes from `pancakeswap_testnet_vectors.txt`: real chain-97
//! transactions and calls encoded with Foundry's `cast`. None was produced by
//! this crate's ABI encoder.

use bunker_core::cbor::Writer;
use bunker_core::{BunkerError, TxReview};

const VECTORS: &str = include_str!("pancakeswap_testnet_vectors.txt");

const MN: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
/// `account_xpub(MN)`.
const XPUB: &str = "[73c5da0a/44'/60'/0']xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt";

const TESTNET_WBNB: &str = "0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd";
const MAINNET_WBNB: &str = "0xbb4cdb9cbd36b01bd1cbaebf2de08d9173bc095c";
const TESTNET_V2: &str = "PancakeSwap v2 Router 0xD99D1c33F9fC3444f8101754aBC46c52416550D1";
const MAINNET_V2: &str = "0x10ed43c718714eb63d5aa57b78b54704e256024e";
const UNKNOWN_CONTRACT: &str = bunker_core::display::UNKNOWN_CONTRACT_WARNING;

struct Vector {
    to: Vec<u8>,
    value: u128,
    data: Vec<u8>,
}

fn unhex(s: &str) -> Vec<u8> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    assert!(s.len().is_multiple_of(2), "odd hex");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn vector(name: &str) -> Vector {
    let line = VECTORS
        .lines()
        .find(|l| l.split_whitespace().next() == Some(name))
        .unwrap_or_else(|| panic!("no vector {name}"));
    let p: Vec<&str> = line.split_whitespace().collect();
    Vector {
        to: unhex(p[1]),
        value: p[2].parse().unwrap(),
        data: unhex(p[3]),
    }
}

/// Every vector name, the ones Bunker must refuse (`*_trailing32_*`) included.
fn all_names() -> impl Iterator<Item = &'static str> {
    VECTORS
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split_whitespace().next().unwrap())
}

/// The vectors Bunker shows.
fn names() -> impl Iterator<Item = &'static str> {
    all_names().filter(|n| !n.contains("_trailing32_"))
}

/// Minimal big-endian bytes of `v` (RLP integers have no leading zeros).
fn be(v: u128) -> Vec<u8> {
    v.to_be_bytes()
        .iter()
        .copied()
        .skip_while(|&b| b == 0)
        .collect()
}

fn rlp_len(short: u8, n: usize) -> Vec<u8> {
    if n <= 55 {
        vec![short + n as u8]
    } else {
        let l = be(n as u128);
        let mut v = vec![short + 55 + l.len() as u8];
        v.extend(l);
        v
    }
}

fn rlp_bytes(b: &[u8]) -> Vec<u8> {
    if b.len() == 1 && b[0] < 0x80 {
        return b.to_vec();
    }
    let mut v = rlp_len(0x80, b.len());
    v.extend_from_slice(b);
    v
}

/// Unsigned EIP-155 legacy transaction for `chain`:
/// rlp([nonce=1, gasPrice=1 gwei, gas=300000, to, value, data, chain, 0, 0]).
fn legacy_tx(chain: u64, to: &[u8], value: u128, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend(rlp_bytes(&[1]));
    body.extend(rlp_bytes(&be(1_000_000_000)));
    body.extend(rlp_bytes(&be(300_000)));
    body.extend(rlp_bytes(to));
    body.extend(rlp_bytes(&be(value)));
    body.extend(rlp_bytes(data));
    body.extend(rlp_bytes(&be(u128::from(chain))));
    body.extend([0x80, 0x80]);
    let mut out = rlp_len(0xc0, body.len());
    out.extend(body);
    out
}

/// An ERC-4527 eth-sign-request (legacy transaction, data type 1) for
/// m/44'/60'/0'/0/0 of `MN`, naming `chain`.
fn request(sign_data: &[u8], chain: u64) -> Vec<u8> {
    let mut w = Writer::new();
    w.map(5);
    w.uint(1).tag(37).bytes(&[7u8; 16]);
    w.uint(2).bytes(sign_data);
    w.uint(3).uint(1);
    w.uint(4).uint(chain);
    w.uint(5).tag(304).map(2).uint(1).array(10);
    for (i, h) in [(44, true), (60, true), (0, true), (0, false), (0, false)] {
        w.uint(i).bool(h);
    }
    w.uint(2).uint(0x73c5da0a);
    w.0
}

/// A typed-data request (data type 2), with no chain id unless `chain` is set.
fn typed_request(doc: &str, chain: Option<u64>) -> Vec<u8> {
    let mut w = Writer::new();
    w.map(4 + chain.is_some() as usize);
    w.uint(1).tag(37).bytes(&[7u8; 16]);
    w.uint(2).bytes(doc.as_bytes());
    w.uint(3).uint(2);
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

/// Both review exports on the same bytes; they must agree, errors included.
fn review(req: &[u8], testnet: bool) -> Result<TxReview, BunkerError> {
    let with_seed = bunker_core::review_sign_request(MN.into(), req.to_vec(), testnet);
    let public = bunker_core::review_sign_request_public(XPUB.into(), req.to_vec(), testnet);
    assert_eq!(with_seed, public);
    with_seed
}

/// `vector` sent to `to` as a chain `chain` request, reviewed with the
/// Testnet setting that matches the chain (so the setting check passes and
/// only the contract decides).
fn review_on(chain: u64, to: &[u8], v: &Vector) -> Result<TxReview, BunkerError> {
    review(
        &request(&legacy_tx(chain, to, v.value, &v.data), chain),
        chain == 97,
    )
}

fn shown(name: &str) -> TxReview {
    let v = vector(name);
    let r = review_on(97, &v.to, &v).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(
        (r.chain_id, r.is_testnet, r.chain_name.as_str()),
        (97, true, "BNB Smart Chain Testnet"),
        "{name}"
    );
    r
}

fn field<'a>(r: &'a TxReview, label: &str) -> &'a str {
    &r.fields
        .iter()
        .find(|f| f.label == label)
        .unwrap_or_else(|| panic!("no field {label}: {:?}", r.fields))
        .value
}

fn cannot_display(r: Result<TxReview, BunkerError>, what: &str) {
    assert!(
        matches!(r, Err(BunkerError::CannotDisplay { .. })),
        "{what}: {r:?}"
    );
}

// ---- WBNB --------------------------------------------------------------------------

#[test]
fn wbnb_deposit_and_withdraw_on_testnet() {
    // pancakeswap.finance on BSC Testnet wraps tBNB with WBNB.deposit().
    let r = shown("cast97_wbnb_deposit");
    assert_eq!(r.title, "Wrap BNB");
    assert_eq!(field(&r, "Protocol"), "WBNB");
    assert_eq!(field(&r, "Contract"), format!("Wrapped BNB {TESTNET_WBNB}"));
    assert_eq!(field(&r, "Amount"), "0.01225 BNB");
    assert_eq!(r.warnings, ["This contract call also sends BNB."]);
    // Signing goes through as well.
    let v = vector("cast97_wbnb_deposit");
    let req = request(&legacy_tx(97, &v.to, v.value, &v.data), 97);
    assert!(bunker_core::sign_request_cbor(MN, XPUB, &req, true).is_ok());

    let r = shown("cast97_wbnb_withdraw");
    assert_eq!(r.title, "Unwrap WBNB");
    assert_eq!(field(&r, "Amount"), "0.01225 WBNB");
}

// ---- real chain-97 transactions ------------------------------------------------------

#[test]
fn every_testnet_vector_clear_signs() {
    for n in names() {
        let r = shown(n);
        assert!(!r.title.is_empty(), "{n}");
        assert!(!r.warnings.iter().any(|w| w == UNKNOWN_CONTRACT), "{n}");
        // ERC-20 approve is shown for any token contract; the rest by the
        // PancakeSwap and WBNB descriptors or the Universal Router handler.
        if n.ends_with("_approve") {
            assert_eq!(field(&r, "Token"), format!("WBNB {TESTNET_WBNB}"));
        } else {
            let p = field(&r, "Protocol");
            assert!(p == "PancakeSwap" || p == "WBNB", "{n}: {p}");
        }
    }
}

#[test]
fn v2_router_on_testnet() {
    let r = shown("cast97_v2router_swapExactETHForTokens");
    assert_eq!(r.title, "Swap");
    assert_eq!(field(&r, "Contract"), TESTNET_V2);
    assert_eq!(field(&r, "Amount to send"), "0.01225 BNB");
    assert_eq!(
        field(&r, "Minimum to receive"),
        "1000000 raw units of unknown token 0x78867BbEeF44f2326bF8DDd1941a4439382EF2A7"
    );
    assert_eq!(
        field(&r, "Recipient"),
        "0x9858EfFD232B4033E47d90003D41EC34EcaEda94 (this account)"
    );

    // A real swap on the testnet router: WBNB in the route is the testnet
    // WBNB, by symbol.
    let r = shown("real97_v2router_swapExactETHForTokensFot");
    assert_eq!(r.title, "Swap");
    assert_eq!(field(&r, "Contract"), TESTNET_V2);
    assert_eq!(field(&r, "Amount to send"), "0.001 BNB");
    // BNB out: the testnet WBNB at the end of the route is paid out as BNB.
    let r = shown("real97_v2router_swapExactTokensForETHFot");
    assert_eq!(field(&r, "Minimum to receive"), "5.004545973295895588 BNB");
    let r = shown("real97_v2router_swapExactTokensForTokens");
    assert_eq!(r.title, "Swap");
}

#[test]
fn trailing_bytes_are_refused_on_testnet() {
    // A real chain-97 swapExactTokensForTokens with 32 bytes after its
    // arguments: not canonical, so refused, as on mainnet. (The scan found
    // two such calls, both from one sender, each with a different
    // random-looking last word; what appends it is unknown.)
    let n = "real97_trailing32_v2router_swapExactTokensForTokens";
    let v = vector(n);
    match review_on(97, &v.to, &v) {
        Err(BunkerError::CannotDisplay { message }) => {
            assert!(message.contains("canonical"), "{message}")
        }
        other => panic!("{n}: {other:?}"),
    }
}

#[test]
fn universal_router_on_testnet() {
    // Real: WRAP_ETH then V2_SWAP_EXACT_IN on the Infinity Universal Router.
    let r = shown("real97_ur_infinity_execute");
    assert_eq!(
        field(&r, "Contract"),
        "PancakeSwap Infinity Universal Router 0x87FD5305E6a40F378da124864B2D479c2028BD86"
    );
    // cast: WRAP_ETH then V3_SWAP_EXACT_IN on the v3 Universal Router.
    let r = shown("cast97_ur_v3_wrap_v3swap");
    assert_eq!(
        field(&r, "Contract"),
        "PancakeSwap v3 Universal Router 0x9A082015c919AD0E47861e5Db9A1c7070E81A2C7"
    );
}

#[test]
fn testnet_tokens_never_take_mainnet_metadata() {
    // The testnet WBNB is "WBNB" on 97 only; the mainnet WBNB address on 97
    // is an unknown token, as is the testnet one on 56.
    let approve = |token: &str, chain: u64| {
        let data = unhex(
            "095ea7b3000000000000000000000000d99d1c33f9fc3444f8101754abc46c52416550d1\
             0000000000000000000000000000000000000000000000000de0b6b3a7640000",
        );
        let v = Vector {
            to: unhex(token),
            value: 0,
            data,
        };
        review_on(chain, &v.to, &v).unwrap()
    };
    let r = approve(TESTNET_WBNB, 97);
    assert!(
        r.fields.iter().any(|f| f.value == "1 WBNB"),
        "{:?}",
        r.fields
    );
    assert!(!r.warnings.iter().any(|w| w == UNKNOWN_CONTRACT));
    for (token, chain) in [(MAINNET_WBNB, 97), (TESTNET_WBNB, 56)] {
        let r = approve(token, chain);
        assert!(
            !r.fields.iter().any(|f| f.value.contains("WBNB")),
            "{token} on {chain}: {:?}",
            r.fields
        );
        assert!(r.warnings.iter().any(|w| w == UNKNOWN_CONTRACT));
    }
}

// ---- refusals --------------------------------------------------------------------------

#[test]
fn testnet_contracts_are_refused_on_mainnet() {
    // The same calldata to the same testnet address as a chain 56 request
    // (Testnet off): no chain-56 contract there, refused. The v3 SwapRouter
    // is left out: PancakeSwap deployed it at the same address on both
    // chains, so only the chain and the Testnet setting tell them apart.
    for n in all_names().filter(|n| !n.contains("swaprouter") && !n.ends_with("_approve")) {
        let v = vector(n);
        cannot_display(review_on(56, &v.to, &v), n);
    }
    // ERC-20 approve is shown on any contract, but the testnet WBNB on
    // chain 56 is an unknown token.
    let v = vector("real97_wbnb_approve");
    let r = review_on(56, &v.to, &v).unwrap();
    assert_eq!(field(&r, "Token"), format!("Unknown token {TESTNET_WBNB}"));
    assert!(r.warnings.iter().any(|w| w == UNKNOWN_CONTRACT));
}

#[test]
fn mainnet_contracts_are_refused_on_testnet() {
    for (n, mainnet) in [
        ("cast97_wbnb_deposit", MAINNET_WBNB),
        ("cast97_v2router_swapExactETHForTokens", MAINNET_V2),
        ("real97_v2router_swapExactTokensForTokens", MAINNET_V2),
        ("real97_v2router_addLiquidity", MAINNET_V2),
        (
            "real97_ur_infinity_execute",
            "0xd9c500dff816a1da21a48a732d3498bf09dc9aeb",
        ),
        (
            "cast97_ur_v3_wrap_v3swap",
            "0x1a0a18ac4becddbd6389559687d1a73d8927e416",
        ),
    ] {
        let v = vector(n);
        cannot_display(review_on(97, &unhex(mainnet), &v), n);
    }
    // The Smart Router's mainnet address on testnet, with Smart Router
    // calldata: refused. (Its testnet address is the mainnet TickLens.)
    let v = vector("cast97_smartrouter_exactInputSingle");
    cannot_display(
        review_on(97, &unhex("0x13f4ea83d0bd40e75c8222255bc855a974568dd4"), &v),
        "mainnet Smart Router on 97",
    );
    let r = shown("cast97_smartrouter_exactInputSingle");
    assert_eq!(
        field(&r, "Contract"),
        "PancakeSwap Smart Router 0x9a489505a00cE272eAa5e07Dba6491314CaE3796"
    );
}

#[test]
fn each_wbnb_is_bnb_on_its_own_chain_only() {
    // Testnet router, testnet WBNB at the end of the route: BNB out.
    let r = shown("cast97_v2router_swapExactTokensForETH");
    assert_eq!(field(&r, "Minimum to receive"), "0.01225 BNB");
    // Testnet router, mainnet WBNB at the end: an unknown token on 97.
    let r = shown("cast97_v2router_swapExactTokensForETH_mainnetWbnb");
    assert_eq!(
        field(&r, "Minimum to receive"),
        "12250000000000000 raw units of unknown token 0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c"
    );
    // Mainnet router on chain 56, testnet WBNB at the end: an unknown token.
    let v = vector("cast97_v2router_swapExactTokensForETH");
    let r = review_on(56, &unhex(MAINNET_V2), &v).unwrap();
    assert_eq!(
        field(&r, "Minimum to receive"),
        format!("12250000000000000 raw units of unknown token {TESTNET_WBNB}")
    );
}

// ---- PancakeSwap Permit2 (EIP-712) ------------------------------------------------------

fn permit_single(chain: u64) -> String {
    format!(
        r#"{{"types":{{"EIP712Domain":[{{"name":"name","type":"string"}},{{"name":"chainId","type":"uint256"}},{{"name":"verifyingContract","type":"address"}}],"PermitSingle":[{{"name":"details","type":"PermitDetails"}},{{"name":"spender","type":"address"}},{{"name":"sigDeadline","type":"uint256"}}],"PermitDetails":[{{"name":"token","type":"address"}},{{"name":"amount","type":"uint160"}},{{"name":"expiration","type":"uint48"}},{{"name":"nonce","type":"uint48"}}]}},"primaryType":"PermitSingle","domain":{{"name":"Permit2","chainId":"{chain}","verifyingContract":"0x31c2F6fcFf4F8759b3Bd5Bf0e1084A055615c768"}},"message":{{"details":{{"token":"{TESTNET_WBNB}","amount":"1000000000000000000","expiration":"1798761600","nonce":"0"}},"spender":"0x87FD5305E6a40F378da124864B2D479c2028BD86","sigDeadline":"1798761600"}}}}"#
    )
}

#[test]
fn pancakeswap_permit2_on_testnet() {
    for chain in [None, Some(97)] {
        let r = review(&typed_request(&permit_single(97), chain), true).unwrap();
        assert_eq!((r.chain_id, r.is_testnet), (97, true));
        assert_eq!(field(&r, "Protocol"), "PancakeSwap");
        assert_eq!(
            field(&r, "Contract"),
            "Permit2 0x31c2F6fcFf4F8759b3Bd5Bf0e1084A055615c768"
        );
        assert_eq!(field(&r, "Amount allowance"), "1 WBNB");
        // The domain hash is DOMAIN_SEPARATOR() of PancakeSwap's Permit2 as
        // read on chain 97.
        let dh = &r
            .details
            .iter()
            .find(|d| d.label == "Domain hash")
            .unwrap()
            .value;
        assert_eq!(
            dh,
            "0xdf608d709b3023d3f468d32efc9849e8da0b58ec6c57ccf543c5b1fa6f44be66"
        );
    }
}

#[test]
fn permit2_domain_must_match_the_request_chain() {
    // A chain 56 domain with Testnet on: the mainnet error; named in a chain
    // 97 request, the two disagree.
    let doc56 = permit_single(56);
    let e = review(&typed_request(&doc56, None), true).unwrap_err();
    assert!(matches!(e, BunkerError::MainnetRequest { .. }), "{e:?}");
    let e = review(&typed_request(&doc56, Some(97)), true).unwrap_err();
    assert!(matches!(e, BunkerError::WrongChain { .. }), "{e:?}");
    // A chain 97 domain with Testnet off, or named in a chain 56 request.
    let doc97 = permit_single(97);
    let e = review(&typed_request(&doc97, None), false).unwrap_err();
    assert!(matches!(e, BunkerError::TestnetRequest { .. }), "{e:?}");
    let e = review(&typed_request(&doc97, Some(56)), false).unwrap_err();
    assert!(matches!(e, BunkerError::WrongChain { .. }), "{e:?}");
}

#[test]
#[ignore]
fn dump() {
    for n in all_names() {
        let v = vector(n);
        match review_on(97, &v.to, &v) {
            Ok(r) => {
                println!("== {n}: {}", r.title);
                for f in &r.fields {
                    println!("   F {} = {}", f.label, f.value);
                }
                for f in &r.details {
                    println!("   D {} = {}", f.label, f.value);
                }
                for w in &r.warnings {
                    println!("   W {w}");
                }
            }
            Err(e) => println!("== {n}: REFUSED {e}"),
        }
    }
}
