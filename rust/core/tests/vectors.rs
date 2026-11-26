//! Cross-implementation vectors.
//!
//! The sign requests below were produced outside this crate, the way MetaMask
//! produces them: unsigned payload from @ethereumjs/tx 3.5.2
//! `getMessageToSign(false)`, wrapped by Keystone's
//! @keystonehq/bc-ur-registry-eth 0.15.2 `EthSignRequest.constructETHRequest`
//! (xfp from `hdkey` 2.0.1), split into fountain parts by @ngraveio/bc-ur
//! 1.1.6 with max fragment 100. The expected r/s/v were computed by Python
//! eth_account (`Account.from_mnemonic(...).sign_transaction`) for the same
//! transactions and key, and the signing hashes by ethereumjs
//! `getMessageToSign(true)`. RFC 6979 makes the signatures deterministic, so
//! they must match byte for byte.

use bunker_core::cbor::Writer;
use bunker_core::request::{self, check, parse_sign_request};
use bunker_core::uint::U256;
use bunker_core::{keys, BunkerError, UrDecoder};

const MN: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

struct Case {
    cbor: &'static str,
    hash: &'static str,
    r: &'static str,
    s: &'static str,
    v: u8,
    testnet: bool,
}

const LEGACY_56_NATIVE: Case = Case {
    cbor: "a601d825509b1deb4d3b7d4bad9bdd2b0d7b3dcb6002582ceb0984b2d05e008252089435353535353535353535353535353535353535358814d1120d7b16000080388080030104183805d90130a2018a182cf5183cf500f500f400f4021a73c5da0a07686d6574616d61736b",
    hash: "b662cbd6e8fed9a8edabf0bd4b9e44df2aa9b4525556ca7263cd7bd829de7be9",
    r: "0914d978953c88385647b57bcdf4fa5272e331119a36f98857a8cd14c6758dbe",
    s: "233f756091ba85c86cc2a84cb8f8deafbd6f2d14e76d8c02eacbaccbf3a00f2e",
    v: 147,
    testnet: false,
};

const EIP1559_56_USDT: Case = Case {
    cbor: "a601d825509b1deb4d3b7d4bad9bdd2b0d7b3dcb6102586f02f86c3803843b9aca0084b2d05e0082ea609455d398326f99059ff775485246999027b319795580b844a9059cbb0000000000000000000000001111111111111111111111111111111111111111000000000000000000000000000000000000000000000000ad78ebc5ac620000c0030404183805d90130a2018a182cf5183cf500f500f400f4021a73c5da0a07686d6574616d61736b",
    hash: "3c2955aac86b9583a6f39cc390a4b814749c4f9a623623cdaed6fb1d961c0289",
    r: "40143e50e03312de792c2ade9564af4f0e6a30eb80be58773f8920eeefb5e56e",
    s: "022609ccf24b2145ca2fa4e44e24e335fb327d83e70e425508df74d4bceedc10",
    v: 0,
    testnet: false,
};

const LEGACY_97_APPROVE: Case = Case {
    cbor: "a601d825509b1deb4d3b7d4bad9bdd2b0d7b3dcb6202586bf869808502540be40082c35094333333333333333333333333333333333333333380b844095ea7b30000000000000000000000002222222222222222222222222222222222222222ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff618080030104186105d90130a2018a182cf5183cf500f500f400f4021a73c5da0a07686d6574616d61736b",
    hash: "6dabde57dad7e44e23e9064884aaf48e5be8b5e5dd3246e7b9185d51c2b97fce",
    r: "4766ad065930fdabff796a810bd8c0bdfcc657a750dd4cf8168e25b568c32a16",
    s: "66281aaf281010cbfa92b08c47d2c81b919aa4d1b6d75e5040fec0a3b67f97d6",
    v: 229,
    testnet: true,
};

/// Fountain parts for EIP1559_56_USDT from @ngraveio/bc-ur (2 fragments + 3 mixed).
const USDT_PARTS: &[&str] = &[
    "ur:eth-sign-request/1-2/lpadaocspecykplffswkhdhdoladtpdagdndcawmgtfrkigrpmndutdnbtkgfssbhsaohdjlaoyajzetaxlrfrnysgaelrprtihyaelfwdhnmwgotemkeyjlnlahneylkpfdgmfgnlmhdiqdcfkkgolarofyptahnsrkaeaeaeaeaeaeaeaeaeaeaeaebybybybybybyluwpptpt",
    "ur:eth-sign-request/2-2/lpaoaocspecykplffswkhdhdbybybybybybybybybybybybybybyaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaepmkswmskpsidaeaertaxaaaacsetahtaaddyoeadlecsdwykcsfnykaeykaewkaewkaocyjksktnbkatisjnihjyhsjnhsjkjeaepedniels",
    "ur:eth-sign-request/3-2/lpaxaocspecykplffswkhdhdbybybybybybybybybybybybybybyaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaeaepmkswmskpsidaeaertaxaaaacsetahtaaddyoeadlecsdwykcsfnykaeykaewkaewkaocyjksktnbkatisjnihjyhsjnhsjkjeaehtglihfp",
    "ur:eth-sign-request/4-2/lpaaaocspecykplffswkhdhdoladtpdagdndcawmgtfrkigrpmndutdnbtkgfssbhsaohdjlaoyajzetaxlrfrnysgaelrprtihyaelfwdhnmwgotemkeyjlnlahneylkpfdgmfgnlmhdiqdcfkkgolarofyptahnsrkaeaeaeaeaeaeaeaeaeaeaeaebybybybybybycazmotvy",
    "ur:eth-sign-request/5-2/lpahaocspecykplffswkhdhdrlbesoeefplebnzshhdrjzhtrfleutdnbtkgfssbhsaohdjlaoyajzetaxlrfrnysgaelrprtihypmzsadonetemtemkwzjzntadlttkjomegukofrmepmpyeclkgtrfgtfyhhahisrkwkaocyjksktnbkatisjnihjyjokejoidknbysgjsndpm",
];

fn seed() -> zeroize::Zeroizing<[u8; 64]> {
    keys::seed_from_phrase(MN).unwrap()
}

/// `account_xpub(MN)`; its key and chain code are the ones in hdkey_abandon.hex.
const XPUB: &str = "[73c5da0a/44'/60'/0']xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt";

/// Both FFI review functions on the same bytes; they must agree exactly,
/// errors included.
fn review_both(req: &[u8], testnet: bool) -> Result<bunker_core::TxReview, BunkerError> {
    let with_seed = bunker_core::review_sign_request(MN.into(), req.to_vec(), testnet, false);
    let public = bunker_core::review_sign_request_public(XPUB.into(), req.to_vec(), testnet, false);
    assert_eq!(with_seed, public);
    with_seed
}

/// The seed check + review and the public check + review, compared.
fn review_both_internal(
    seed: &[u8; 64],
    acct: &keys::AccountPub,
    req: &[u8],
    testnet: bool,
) -> Result<bunker_core::TxReview, BunkerError> {
    let a = check(req, seed, testnet).and_then(|c| request::build_review(&c));
    let b =
        request::check_public(req, acct, testnet).and_then(|c| request::build_review_public(&c));
    assert_eq!(a, b);
    a
}

fn signature_of(case: &Case) -> Vec<u8> {
    let out =
        bunker_core::sign_request_cbor(MN, XPUB, &unhex(case.cbor), case.testnet, false).unwrap();
    // eth-signature: {1: 37(uuid), 2: bytes(65), 3: "Bunker"}
    let v = bunker_core::cbor::decode(&out).unwrap();
    let m = v.map_with_keys(&[1, 2, 3]).unwrap();
    let id = bunker_core::cbor::find(&m, 1)
        .unwrap()
        .untag(37)
        .unwrap()
        .clone();
    let req = parse_sign_request(&unhex(case.cbor)).unwrap();
    assert_eq!(
        id,
        bunker_core::cbor::Value::Bytes(req.request_id.unwrap().to_vec())
    );
    match bunker_core::cbor::find(&m, 2).unwrap() {
        bunker_core::cbor::Value::Bytes(b) => b.clone(),
        _ => panic!("signature is not bytes"),
    }
}

fn assert_case(case: &Case) {
    let c = check(&unhex(case.cbor), &seed(), case.testnet).unwrap();
    assert_recovers_to(&c, &request::sign_tx(&c).unwrap());
    let review = review_both(&unhex(case.cbor), case.testnet).unwrap();
    assert_eq!(review.signing_hash, format!("0x{}", case.hash));
    assert_eq!(
        review.from_address,
        "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"
    );
    let sig = signature_of(case);
    assert_eq!(sig.len(), 65);
    assert_eq!(hex(&sig[..32]), case.r);
    assert_eq!(hex(&sig[32..64]), case.s);
    assert_eq!(sig[64], case.v);
}

#[test]
fn legacy_bsc_matches_eth_account() {
    assert_case(&LEGACY_56_NATIVE);
    let r = bunker_core::review_sign_request(MN.into(), unhex(LEGACY_56_NATIVE.cbor), false, false)
        .unwrap();
    assert_eq!(r.title, "Send BNB");
    assert_eq!(r.chain_name, "BNB Smart Chain");
    assert_eq!(r.tx_type, "Legacy (EIP-155)");
    let f = |l: &str| {
        r.fields
            .iter()
            .find(|x| x.label == l)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(f("To"), "0x3535353535353535353535353535353535353535");
    assert_eq!(f("Amount"), "1.5 BNB");
    assert_eq!(f("Max network fee"), "0.000063 BNB");
    assert_eq!(f("Nonce"), "9");
    assert_eq!(
        r.request_id.as_deref(),
        Some("9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb60")
    );
}

#[test]
fn eip1559_usdt_matches_eth_account() {
    assert_case(&EIP1559_56_USDT);
    let r = bunker_core::review_sign_request(MN.into(), unhex(EIP1559_56_USDT.cbor), false, false)
        .unwrap();
    assert_eq!(r.title, "Send token");
    let f = |l: &str| {
        r.fields
            .iter()
            .find(|x| x.label == l)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(f("To"), "0x1111111111111111111111111111111111111111");
    assert_eq!(f("Amount"), "12.5 USDT");
    assert_eq!(f("BNB sent with call"), "0 BNB");
    assert_eq!(f("Max network fee"), "0.00018 BNB");
    assert_eq!(f("Max priority fee"), "1 gwei");
}

#[test]
fn legacy_testnet_unlimited_approve_matches_eth_account() {
    assert_case(&LEGACY_97_APPROVE);
    let r = bunker_core::review_sign_request(MN.into(), unhex(LEGACY_97_APPROVE.cbor), true, false)
        .unwrap();
    assert_eq!(r.title, "Approve token spending");
    // The token list is mainnet-only, so on testnet the contract is unknown.
    assert_eq!(r.warnings.len(), 2);
    assert_eq!(
        r.warnings[0],
        bunker_core::display::UNKNOWN_CONTRACT_WARNING
    );
    assert!(r.warnings[1].starts_with("Unlimited approval"));
    assert!(r
        .fields
        .iter()
        .any(|f| f.label == "Token" && f.value.starts_with("Unknown token")));
}

#[test]
fn multipart_from_js_encoder() {
    let d = UrDecoder::new();
    let mut complete = false;
    for p in USDT_PARTS.iter().skip(1) {
        // skip part 1: the fountain must recover it from the mixed parts
        complete = d.receive(p.to_uppercase()).unwrap().complete;
        if complete {
            break;
        }
    }
    assert!(complete);
    let got = d.result().unwrap();
    assert_eq!(got.ur_type, "eth-sign-request");
    assert_eq!(hex(&got.cbor), EIP1559_56_USDT.cbor);
}

// ---- refusals ------------------------------------------------------------------

/// Build a request with our own CBOR writer (fields as in ERC-4527).
fn build_request(
    sign_data: &[u8],
    data_type: u64,
    chain: u64,
    path: &[(u64, bool)],
    fp: Option<u32>,
    address: Option<[u8; 20]>,
) -> Vec<u8> {
    let mut w = Writer::new();
    let n = 5 + address.is_some() as usize;
    w.map(n);
    w.uint(1).tag(37).bytes(&[7u8; 16]);
    w.uint(2).bytes(sign_data);
    w.uint(3).uint(data_type);
    w.uint(4).uint(chain);
    w.uint(5)
        .tag(304)
        .map(1 + fp.is_some() as usize)
        .uint(1)
        .array(path.len() * 2);
    for (i, h) in path {
        w.uint(*i).bool(*h);
    }
    if let Some(fp) = fp {
        w.uint(2).uint(fp as u64);
    }
    if let Some(a) = address {
        w.uint(6).bytes(&a);
    }
    w.0
}

const STD_PATH: &[(u64, bool)] = &[(44, true), (60, true), (0, true), (0, false), (0, false)];

fn legacy_payload() -> Vec<u8> {
    let req = parse_sign_request(&unhex(LEGACY_56_NATIVE.cbor)).unwrap();
    req.sign_data
}

fn err_of(req: &[u8], testnet: bool) -> BunkerError {
    let e = check(req, &seed(), testnet)
        .and_then(|c| request::build_review(&c))
        .unwrap_err();
    assert_eq!(review_both(req, testnet).unwrap_err(), e);
    e
}

#[test]
fn refuses_wrong_chain() {
    // A valid request for the other BSC chain than the Testnet setting: the
    // distinct testnet/mainnet errors, so the app can offer the switch.
    let e = err_of(&unhex(LEGACY_56_NATIVE.cbor), true);
    assert!(matches!(e, BunkerError::MainnetRequest { .. }), "{e:?}");
    assert_eq!(e.message(), request::MAINNET_REQUEST_MESSAGE);
    let e = err_of(&unhex(LEGACY_97_APPROVE.cbor), false);
    assert!(matches!(e, BunkerError::TestnetRequest { .. }), "{e:?}");
    assert_eq!(e.message(), request::TESTNET_REQUEST_MESSAGE);
    // Request and transaction disagree, either way, in either setting.
    let tx97 = parse_sign_request(&unhex(LEGACY_97_APPROVE.cbor))
        .unwrap()
        .sign_data;
    for testnet in [false, true] {
        let req = build_request(&tx97, 1, 56, STD_PATH, None, None);
        assert!(matches!(
            err_of(&req, testnet),
            BunkerError::WrongChain { .. }
        ));
        let req = build_request(&legacy_payload(), 1, 97, STD_PATH, None, None);
        let e = err_of(&req, testnet);
        assert!(matches!(e, BunkerError::WrongChain { .. }), "{e:?}");
        assert!(e.message().contains("transaction is for chain 56"), "{e}");
    }
    // Ethereum mainnet and Polygon, in the request or in the transaction:
    // the normal refusal whatever the setting.
    let mut tx1 = legacy_payload();
    let n = tx1.len();
    assert_eq!(&tx1[n - 3..], &[0x38, 0x80, 0x80]); // chain id 56, r = s = 0
    for testnet in [false, true] {
        for chain in [1u64, 137] {
            let req = build_request(&legacy_payload(), 1, chain, STD_PATH, None, None);
            assert!(
                matches!(err_of(&req, testnet), BunkerError::WrongChain { .. }),
                "{chain}"
            );
        }
        tx1[n - 3] = 0x01;
        let req = build_request(&tx1, 1, 1, STD_PATH, None, None);
        assert!(matches!(
            err_of(&req, testnet),
            BunkerError::WrongChain { .. }
        ));
        let req = build_request(&tx1, 1, 56, STD_PATH, None, None);
        assert!(matches!(
            err_of(&req, testnet),
            BunkerError::WrongChain { .. }
        ));
    }
}

/// A chain 97 native transfer, as `legacy_payload` but on chain 97.
fn legacy_payload_97() -> Vec<u8> {
    let mut tx = legacy_payload();
    let n = tx.len();
    tx[n - 3] = 0x61;
    tx
}

#[test]
fn testnet_transfer_is_accepted_with_testnet_on() {
    let req = build_request(&legacy_payload_97(), 1, 97, STD_PATH, None, None);
    let r = review_both(&req, true).unwrap();
    assert_eq!(
        (r.chain_id, r.is_testnet, r.chain_name.as_str()),
        (97, true, "BNB Smart Chain Testnet")
    );
    assert_eq!(r.title, "Send BNB");
    assert_eq!(
        review_both_internal(
            &seed(),
            &keys::AccountPub::from_seed(&seed()).unwrap(),
            &req,
            true
        )
        .unwrap(),
        r
    );
    let c = check(&req, &seed(), true).unwrap();
    let sig = request::sign_tx(&c).unwrap();
    assert_recovers_to(&c, &sig);
    assert!(
        sig[64] == 229 || sig[64] == 230,
        "EIP-155 v for chain 97: {}",
        sig[64]
    );
    // The mainnet review of the same transfer says mainnet.
    let m = review_both(&unhex(LEGACY_56_NATIVE.cbor), false).unwrap();
    assert_eq!(
        (m.chain_id, m.is_testnet, m.chain_name.as_str()),
        (56, false, "BNB Smart Chain")
    );
}

#[test]
fn testnet_eip1559_token_transfer_is_accepted_with_testnet_on() {
    // EIP1559_56_USDT with the chain id byte (0x02 || f86c || 38 ...) set to 97.
    let mut tx = parse_sign_request(&unhex(EIP1559_56_USDT.cbor))
        .unwrap()
        .sign_data;
    assert_eq!(&tx[..4], &[0x02, 0xf8, 0x6c, 0x38]);
    tx[3] = 0x61;
    let req = build_request(&tx, 4, 97, STD_PATH, None, None);
    let r = review_both(&req, true).unwrap();
    assert_eq!(
        (r.chain_id, r.is_testnet, r.tx_type.as_str()),
        (97, true, "EIP-1559")
    );
    // USDT is a mainnet built-in: on chain 97 the contract is unknown.
    assert_eq!(
        r.warnings[0],
        bunker_core::display::UNKNOWN_CONTRACT_WARNING
    );
    assert!(
        r.fields
            .iter()
            .any(|f| f.value.contains("raw units of an unknown token")),
        "{:?}",
        r.fields
    );
    let c = check(&req, &seed(), true).unwrap();
    let sig = request::sign_tx(&c).unwrap();
    assert_recovers_to(&c, &sig);
    assert!(sig[64] <= 1, "EIP-1559 v is the y parity: {}", sig[64]);
    assert!(matches!(
        err_of(&req, false),
        BunkerError::TestnetRequest { .. }
    ));
}

#[test]
fn the_testnet_error_comes_after_decoding_and_before_the_rest() {
    // A chain 97 request for another wallet: the setting is named first.
    let req = build_request(
        &legacy_payload_97(),
        1,
        97,
        STD_PATH,
        Some(0xdeadbeef),
        None,
    );
    assert!(matches!(
        err_of(&req, false),
        BunkerError::TestnetRequest { .. }
    ));
    assert!(matches!(
        err_of(&req, true),
        BunkerError::WrongAccount { .. }
    ));
    // A path Bunker does not sign for, on chain 56 with Testnet on.
    let req56 = build_request(
        &legacy_payload(),
        1,
        56,
        &[(44, true), (60, true), (0, true), (1, false), (0, false)],
        None,
        None,
    );
    assert!(matches!(
        err_of(&req56, true),
        BunkerError::MainnetRequest { .. }
    ));
    // Garbage naming chain 97 is malformed, not a testnet request.
    let req = build_request(&[0xde, 0xad], 1, 97, STD_PATH, None, None);
    assert!(matches!(err_of(&req, false), BunkerError::Malformed { .. }));
    let req = build_request(&[0xde, 0xad], 4, 97, STD_PATH, None, None);
    assert!(matches!(err_of(&req, false), BunkerError::Malformed { .. }));
}

#[test]
fn refuses_mismatched_account() {
    let req = build_request(&legacy_payload(), 1, 56, STD_PATH, None, Some([0x42; 20]));
    assert!(matches!(
        err_of(&req, false),
        BunkerError::WrongAccount { .. }
    ));
    let ok_addr = keys::address_at(&seed(), 0).unwrap();
    let req = build_request(
        &legacy_payload(),
        1,
        56,
        STD_PATH,
        Some(0x73c5da0a),
        Some(ok_addr),
    );
    assert!(check(&req, &seed(), false).is_ok());
    let req = build_request(&legacy_payload(), 1, 56, STD_PATH, Some(0xdeadbeef), None);
    assert!(matches!(
        err_of(&req, false),
        BunkerError::WrongAccount { .. }
    ));
    let ledger_live = &[(44, true), (60, true), (0, true), (0, false)];
    let req = build_request(&legacy_payload(), 1, 56, ledger_live, None, None);
    assert!(matches!(
        err_of(&req, false),
        BunkerError::WrongAccount { .. }
    ));
    let hardened_leaf = &[(44, true), (60, true), (0, true), (0, false), (0, true)];
    let req = build_request(&legacy_payload(), 1, 56, hardened_leaf, None, None);
    assert!(matches!(
        err_of(&req, false),
        BunkerError::WrongAccount { .. }
    ));
}

fn legacy_tx(to: &[u8], data: &[u8]) -> Vec<u8> {
    // rlp([nonce=1, gasPrice=1 gwei, gas=100000, to, value=0, data, 56, 0, 0])
    legacy_tx_with(
        &[0x3b, 0x9a, 0xca, 0x00],
        &[0x01, 0x86, 0xa0],
        to,
        &[],
        data,
    )
}

/// Minimal big-endian bytes of `v` (RLP integers have no leading zeros).
fn be(v: u128) -> Vec<u8> {
    v.to_be_bytes()
        .iter()
        .copied()
        .skip_while(|&b| b == 0)
        .collect()
}

fn legacy_tx_with(gas_price: &[u8], gas: &[u8], to: &[u8], value: &[u8], data: &[u8]) -> Vec<u8> {
    fn bytes(b: &[u8]) -> Vec<u8> {
        if b.len() == 1 && b[0] < 0x80 {
            return b.to_vec();
        }
        let mut v = if b.len() <= 55 {
            vec![0x80 + b.len() as u8]
        } else if b.len() < 256 {
            vec![0xb8, b.len() as u8]
        } else {
            vec![0xb9, (b.len() >> 8) as u8, b.len() as u8]
        };
        v.extend_from_slice(b);
        v
    }
    let mut body = Vec::new();
    body.extend(bytes(&[1]));
    body.extend(bytes(gas_price));
    body.extend(bytes(gas));
    body.extend(bytes(to));
    body.extend(bytes(value));
    body.extend(bytes(data));
    body.extend(bytes(&[56]));
    body.extend([0x80, 0x80]);
    let mut out = if body.len() <= 55 {
        vec![0xc0 + body.len() as u8]
    } else if body.len() < 256 {
        vec![0xf8, body.len() as u8]
    } else {
        vec![0xf9, (body.len() >> 8) as u8, body.len() as u8]
    };
    out.extend(body);
    out
}

#[test]
fn refuses_unknown_calldata_and_creation() {
    let tx = legacy_tx(&[0x44; 20], &[0x12, 0x34, 0x56, 0x78, 0, 0, 0, 1]);
    let req = build_request(&tx, 1, 56, STD_PATH, None, None);
    let e = err_of(&req, false);
    // No handler matched: refused, and eligible for blind signing only.
    assert!(matches!(e, BunkerError::NeedsBlindSigning { .. }), "{e:?}");
    assert!(e.message().contains("contract call Bunker cannot show"));
    // Signing refuses too.
    assert!(bunker_core::sign_request_cbor(MN, XPUB, &req, false, false).is_err());

    let tx = legacy_tx(&[], &[0x60, 0x80]);
    let req = build_request(&tx, 1, 56, STD_PATH, None, None);
    let e = err_of(&req, false);
    // Contract creation is never blind-signable.
    assert!(matches!(e, BunkerError::CannotDisplay { .. }), "{e:?}");
    assert!(e.message().contains("contract call Bunker cannot show"));
    // Sanity: the helper builds a valid native transfer.
    let tx = legacy_tx(&[0x44; 20], &[]);
    let req = build_request(&tx, 1, 56, STD_PATH, None, None);
    assert!(check(&req, &seed(), false).is_ok());
}

/// Reviewer PoC `gas`: a 30 000 BNB maximum fee used to pass without a word.
#[test]
fn high_network_fees_are_warned() {
    const GWEI: u128 = 1_000_000_000;
    const BNB: u128 = 1_000_000_000_000_000_000;
    let review = |gas_price: u128, gas: u128, value: u128| {
        let tx = legacy_tx_with(&be(gas_price), &be(gas), &[0x55; 20], &be(value), &[]);
        review_both(&build_request(&tx, 1, 56, STD_PATH, None, None), false).unwrap()
    };
    let high = |r: &bunker_core::TxReview| {
        r.warnings
            .iter()
            .any(|w| w.starts_with("The maximum network fee is high"))
    };
    let over_value = |r: &bunker_core::TxReview| {
        r.warnings
            .iter()
            .any(|w| w.contains("is more than the BNB being sent"))
    };

    // 10^6 gwei x 30M gas = 30 000 BNB.
    let r = review(1_000_000 * GWEI, 30_000_000, 0);
    assert!(high(&r) && !over_value(&r), "{:?}", r.warnings);
    assert_eq!(
        r.warnings[0],
        "The maximum network fee is high: 30000 BNB. Check the gas limit and gas price."
    );
    // 0.05 BNB exactly is not "high"; one wei more is.
    assert!(!high(&review(5 * GWEI, 10_000_000, 0)));
    assert!(high(&review(5 * GWEI + 1, 10_000_000, 0)));
    // Fee 0.0021 BNB against 0.001 BNB sent: more than the value.
    let r = review(100 * GWEI, 21_000, BNB / 1000);
    assert!(over_value(&r) && !high(&r), "{:?}", r.warnings);
    assert_eq!(
        r.warnings,
        ["The maximum network fee (0.0021 BNB) is more than the BNB being sent (0.001 BNB)."]
    );
    // Fee below the value, or nothing sent: no warning.
    assert!(review(100 * GWEI, 21_000, BNB).warnings.is_empty());
    assert!(review(GWEI, 21_000, 0).warnings.is_empty());
    // Both at once.
    let r = review(1_000_000 * GWEI, 30_000_000, BNB);
    assert!(high(&r) && over_value(&r));
}

/// The ERC-7730 "More details" reach the FFI review, and the native transfer
/// has none.
#[test]
fn contract_call_details_reach_the_review() {
    use bunker_core::abi::{self, AbiValue as V};
    let d = bunker_core::erc7730::descriptors()
        .unwrap()
        .iter()
        .find(|d| d.file.contains("AugustusSwapper-v6.2"))
        .unwrap();
    let f = d
        .functions
        .iter()
        .find(|f| f.key.starts_with("swapExactAmountIn("))
        .unwrap();
    let usdt = unhex("55d398326f99059ff775485246999027b3197955")
        .try_into()
        .unwrap();
    let swap = V::Tuple(vec![
        V::Address(usdt),
        V::Address([0xee; 20]),
        V::Uint(U256::from_u64(5)),
        V::Uint(U256::from_u64(4)),
        V::Uint(U256::from_u64(4)),
        V::FixedBytes(vec![7; 32]),
        V::Address([0; 20]),
    ]);
    let mut data = f.selector.to_vec();
    data.extend(abi::encode(&[
        V::Address([0x99; 20]),
        swap,
        V::Uint(U256::from_u64(1)),
        V::Bytes(vec![]),
        V::Bytes(vec![1, 2, 3]),
    ]));
    let req = build_request(
        &legacy_tx(&d.deployments[0].1, &data),
        1,
        56,
        STD_PATH,
        None,
        None,
    );
    let r = review_both(&req, false).unwrap();
    let labels: Vec<&str> = r.details.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "executor",
            "swapData.quotedAmount",
            "swapData.metadata",
            "partnerAndFee",
            "permit",
            "executorData"
        ]
    );
    assert_eq!(r.details[5].value, "0x010203 (3 bytes)");
    assert!(
        r.warnings.iter().any(|w| w.contains("partnerAndFee is 1")),
        "{:?}",
        r.warnings
    );
    assert!(review_both(&unhex(LEGACY_56_NATIVE.cbor), false)
        .unwrap()
        .details
        .is_empty());
}

/// Reviewer PoC `fuzz`, reduced for debug builds: random calldata for random
/// descriptor functions through both reviews and signing. Nothing may panic,
/// and what is shown signs (checked on a sample).
#[test]
fn fuzz_descriptor_calls() {
    let mut s: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut rnd = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let ds = bunker_core::erc7730::descriptors().unwrap();
    let seed = seed();
    let acct = keys::AccountPub::parse(XPUB).unwrap();
    let mut shown = 0;
    for _ in 0..1000 {
        let d = &ds[(rnd() % ds.len() as u64) as usize];
        let f = &d.functions[(rnd() % d.functions.len() as u64) as usize];
        let mut data = f.selector.to_vec();
        for _ in 0..rnd() % 40 {
            let mut w = [0u8; 32];
            match rnd() % 5 {
                0 => {}
                1 => w[30..].copy_from_slice(&((rnd() % 0x400) as u16).to_be_bytes()),
                2 => w[12..].fill(0x11),
                3 => w[31] = 0x20u8.wrapping_mul((rnd() % 16) as u8),
                _ => w.iter_mut().for_each(|b| *b = rnd() as u8),
            }
            data.extend(w);
        }
        let req = build_request(
            &legacy_tx(&d.deployments[0].1, &data),
            1,
            56,
            STD_PATH,
            None,
            None,
        );
        if let Ok(review) = review_both_internal(&seed, &acct, &req, false) {
            shown += 1;
            // The signing path re-derives the seed (PBKDF2, slow in debug):
            // sign a sample of what was shown.
            if shown % 10 == 1 {
                bunker_core::sign_request_cbor(MN, XPUB, &req, false, false).unwrap();
            }
            assert!(!review.fields.is_empty());
        }
    }
    assert!(shown > 0);
}

#[test]
fn refuses_trailing_bytes() {
    let mut tx = legacy_payload();
    tx.push(0x00);
    let req = build_request(&tx, 1, 56, STD_PATH, None, None);
    assert!(matches!(err_of(&req, false), BunkerError::Malformed { .. }));
    // Trailing bytes after the CBOR request itself.
    let mut req = unhex(LEGACY_56_NATIVE.cbor);
    req.push(0x00);
    assert!(matches!(err_of(&req, false), BunkerError::Malformed { .. }));
}

/// Typed data and messages are no longer "not supported": malformed typed
/// data is malformed, and a request chain id, when given, must still match.
/// The full typed-data and message coverage is in tests/typed_data.rs.
#[test]
fn typed_data_and_messages_are_checked() {
    let req = build_request(b"{\"types\":{}}", 2, 56, STD_PATH, None, None);
    assert!(matches!(err_of(&req, false), BunkerError::Malformed { .. }));
    let req = build_request(b"hello", 3, 56, STD_PATH, None, None);
    let r = review_both(&req, false).unwrap();
    assert_eq!(r.kind, bunker_core::ReviewKind::Message);
    let req = build_request(b"hello", 3, 1, STD_PATH, None, None);
    assert!(matches!(
        err_of(&req, false),
        BunkerError::WrongChain { .. }
    ));
}

#[test]
fn refuses_type_mismatch_and_other_tx_types() {
    // data-type 4 carrying a legacy payload, and the reverse.
    let req = build_request(&legacy_payload(), 4, 56, STD_PATH, None, None);
    assert!(err_of(&req, false).message().contains("not one"));
    let typed = parse_sign_request(&unhex(EIP1559_56_USDT.cbor))
        .unwrap()
        .sign_data;
    let req = build_request(&typed, 1, 56, STD_PATH, None, None);
    assert!(matches!(err_of(&req, false), BunkerError::Malformed { .. }));
    // EIP-2930 (type 0x01).
    let mut t1 = typed.clone();
    t1[0] = 0x01;
    let req = build_request(&t1, 4, 56, STD_PATH, None, None);
    assert!(matches!(
        err_of(&req, false),
        BunkerError::CannotDisplay { .. }
    ));
}

#[test]
fn account_xpub_is_stable_and_public_review_matches() {
    assert_eq!(bunker_core::account_xpub(MN.into()).unwrap(), XPUB);
    for case in [&LEGACY_56_NATIVE, &EIP1559_56_USDT, &LEGACY_97_APPROVE] {
        // Both directions of the testnet switch: one review, one testnet or
        // mainnet error.
        assert_eq!(
            review_both(&unhex(case.cbor), case.testnet)
                .unwrap()
                .is_testnet,
            case.testnet
        );
        let e = review_both(&unhex(case.cbor), !case.testnet).unwrap_err();
        assert!(
            matches!(
                e,
                BunkerError::TestnetRequest { .. } | BunkerError::MainnetRequest { .. }
            ),
            "{e:?}"
        );
    }
    // Another wallet's account key: the fingerprint check refuses.
    let other = bunker_core::account_xpub(
        "legal winner thank year wave sausage worth useful legal winner thank yellow".into(),
    )
    .unwrap();
    let e =
        bunker_core::review_sign_request_public(other, unhex(LEGACY_56_NATIVE.cbor), false, false)
            .unwrap_err();
    assert!(matches!(e, BunkerError::WrongAccount { .. }));
    // A malformed account key is refused before the request is looked at.
    let e = bunker_core::review_sign_request_public(
        XPUB.replace("xpub", "tpub"),
        unhex(LEGACY_56_NATIVE.cbor),
        false,
        false,
    )
    .unwrap_err();
    assert!(matches!(e, BunkerError::Malformed { .. }));
}

/// Reviewer PoCs `xpub` and `xpub2`: a cached account key from another wallet,
/// or another wallet's key behind this wallet's fingerprint, changed the
/// review's "From" line while signing still used this seed. Signing now takes
/// the key the review used and refuses unless it is this seed's.
#[test]
fn signing_refuses_an_account_key_the_seed_does_not_have() {
    const MN2: &str = "legal winner thank year wave sausage worth useful legal winner thank yellow";
    let other = bunker_core::account_xpub(MN2.into()).unwrap();
    let forged = format!(
        "[73c5da0a/44'/60'/0']{}",
        &other[other.find(']').unwrap() + 1..]
    );
    // Requests without an address (and one with this wallet's fingerprint),
    // as the reviewer built them: the public review alone cannot tell.
    let tx = legacy_tx(&[0x55; 20], &[]);
    for (fp, key) in [(None, &other), (Some(0x73c5da0a), &forged)] {
        let req = build_request(&tx, 1, 56, STD_PATH, fp, None);
        let shown = bunker_core::review_sign_request_public(key.clone(), req.clone(), false, false)
            .unwrap();
        assert_ne!(
            shown.from_address,
            "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"
        );
        let e = bunker_core::sign_request_cbor(MN, key, &req, false, false).unwrap_err();
        assert!(matches!(e, BunkerError::WrongAccount { .. }), "{e:?}");
        assert!(
            bunker_core::sign_request(MN.into(), key.clone(), req.clone(), false, false, 200)
                .is_err()
        );
        // The genuine key signs the same request.
        assert!(bunker_core::sign_request_cbor(MN, XPUB, &req, false, false).is_ok());
    }
    // A malformed key is refused before the seed is used.
    let e = bunker_core::sign_request_cbor(
        MN,
        &XPUB.replace("xpub", "tpub"),
        &unhex(LEGACY_56_NATIVE.cbor),
        false,
        false,
    )
    .unwrap_err();
    assert!(matches!(e, BunkerError::Malformed { .. }));
}

#[test]
fn hdkey_export_layout() {
    let cbor = request::account_hdkey_cbor(&seed()).unwrap();
    let v = bunker_core::cbor::decode(&cbor).unwrap();
    let m = v.map_with_keys(&[2, 3, 4, 5, 6, 7, 8, 9, 10]).unwrap();
    assert_eq!(m.len(), 9);
    // Same key, chain code, parent fingerprint and source fingerprint as the
    // independent `hdkey` 2.0.1 JS library derives for m/44'/60'/0':
    // xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt
    // Checked by decoding Bunker's ur:crypto-hdkey with
    // @keystonehq/bc-ur-registry 0.5.4 CryptoHDKey: getBip32Key() equals that
    // xpub, origin path m/44'/60'/0', source fingerprint 73c5da0a, children 0/*.
    assert_eq!(hex(&cbor), EXPECTED_HDKEY_CBOR,);
}

const EXPECTED_HDKEY_CBOR: &str = include_str!("hdkey_abandon.hex");

// ---- robustness ---------------------------------------------------------------------

#[test]
fn no_panics_on_mutated_requests() {
    let seed = seed();
    let acct = keys::AccountPub::parse(XPUB).unwrap();
    for case in [&LEGACY_56_NATIVE, &EIP1559_56_USDT, &LEGACY_97_APPROVE] {
        let base = unhex(case.cbor);
        for n in 0..base.len() {
            let _ = review_both_internal(&seed, &acct, &base[..n], case.testnet);
        }
        for i in 0..base.len() {
            for bit in 0..8 {
                let mut m = base.clone();
                m[i] ^= 1 << bit;
                let _ = review_both_internal(&seed, &acct, &m, case.testnet);
                if let Ok(c) = check(&m, &seed, case.testnet) {
                    if request::build_review(&c).is_ok() {
                        let sig = request::sign_tx(&c).unwrap();
                        assert_recovers_to(&c, &sig);
                    }
                }
            }
        }
    }
}

/// r || s || v must recover to the signing account: checks low-s and that
/// `v` carries the right recovery id (35 + 2 * chainId offset for legacy, 27
/// for typed data and messages).
fn assert_recovers_to(c: &request::Checked, sig: &[u8; 65]) {
    use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
    let s = Signature::from_slice(&sig[..64]).unwrap();
    assert_eq!(s.normalize_s(), s, "high s");
    let recid = match c.payload.tx() {
        Some(tx) => match tx.kind {
            bunker_core::tx::TxKind::Legacy => sig[64] as u64 - 35 - 2 * tx.chain_id,
            bunker_core::tx::TxKind::Eip1559 => sig[64] as u64,
        },
        None => sig[64] as u64 - 27,
    };
    let key = VerifyingKey::recover_from_prehash(
        &c.payload.signing_hash(),
        &s,
        RecoveryId::from_byte(recid as u8).unwrap(),
    )
    .unwrap();
    assert_eq!(keys::address_of(&key), c.from);
}

/// Prints Bunker's outputs as URs for checking with the JS libraries:
/// `cargo test --test vectors dump_for_js -- --ignored --nocapture`
#[test]
#[ignore]
fn dump_for_js() {
    let enc = bunker_core::export_account(MN.into(), 1000).unwrap();
    println!("HDKEY {}", enc.next_part().unwrap());
    println!(
        "HDKEY_CBOR {}",
        hex(&request::account_hdkey_cbor(&seed()).unwrap())
    );
    for (name, case) in [
        ("legacy56_native", &LEGACY_56_NATIVE),
        ("eip1559_56_usdt", &EIP1559_56_USDT),
        ("legacy97_approve", &LEGACY_97_APPROVE),
    ] {
        let enc = bunker_core::sign_request(
            MN.into(),
            XPUB.into(),
            unhex(case.cbor),
            case.testnet,
            false,
            1000,
        )
        .unwrap();
        println!("SIG {name} {}", enc.next_part().unwrap());
    }
}
