//! Bunker core: everything that touches keys, transactions or QR payloads.
//! The Android app is a thin UI over these functions. See README.md for the
//! FFI surface.

uniffi::setup_scaffolding!();

use std::sync::Arc;

use zeroize::Zeroizing;

pub mod abi;
pub mod backup;
pub mod banana;
pub mod cbor;
pub mod display;
pub mod eip712;
pub mod erc7730;
pub mod error;
pub mod json;
pub mod keys;
pub mod message;
pub mod request;
pub mod rlp;
pub mod slip39;
pub mod text;
pub mod tokenlist;
pub mod tx;
pub mod typed_review;
pub mod uint;
pub mod universal_router;
pub mod ur_io;
pub mod wallet;

pub use display::{FieldKind, ReviewField};
pub use error::BunkerError;
pub use request::{ReviewKind, TxReview};
pub use tokenlist::TokenListInfo;
pub use ur_io::{DecodeProgress, ScannedUr, UrDecoder, UrEncoder};

use error::Result;

/// Version of the core library, shown in the app's about screen.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// A fresh 24-word English BIP39 recovery phrase from OS randomness.
#[uniffi::export]
pub fn generate_mnemonic() -> Result<String> {
    Ok(keys::generate_mnemonic()?.to_string())
}

/// The 2048 words of the BIP39 English list, in order, for the app's built-in
/// word picker (so the system keyboard never sees a recovery phrase).
#[uniffi::export]
pub fn bip39_english_words() -> Vec<String> {
    keys::english_words()
        .iter()
        .map(|w| w.to_string())
        .collect()
}

/// Check a typed recovery phrase. Returns it normalised (lower case, single
/// spaces) so the app stores one canonical form.
#[uniffi::export]
pub fn validate_mnemonic(phrase: String) -> Result<String> {
    let phrase = Zeroizing::new(phrase);
    Ok(keys::parse_mnemonic(&phrase)?.to_string())
}

/// EIP-55 address of m/44'/60'/0'/0/index.
#[uniffi::export]
pub fn derive_address(mnemonic: String, index: u32) -> Result<String> {
    let mnemonic = Zeroizing::new(mnemonic);
    let seed = keys::seed_from_phrase(&mnemonic)?;
    Ok(keys::checksum_address(&keys::address_at(&seed, index)?))
}

/// BIP32 master key fingerprint as 8 lowercase hex digits (MetaMask calls it xfp).
#[uniffi::export]
pub fn master_fingerprint(mnemonic: String) -> Result<String> {
    let mnemonic = Zeroizing::new(mnemonic);
    let seed = keys::seed_from_phrase(&mnemonic)?;
    Ok(format!("{:08x}", keys::master_fingerprint(&seed)?))
}

/// The `ur:crypto-hdkey` that pairs Bunker with MetaMask/Rabby
/// ("Connect hardware wallet" -> QR-based). Show `next_part()` in a loop.
#[uniffi::export]
pub fn export_account(mnemonic: String, max_fragment_len: u32) -> Result<Arc<UrEncoder>> {
    let mnemonic = Zeroizing::new(mnemonic);
    let seed = keys::seed_from_phrase(&mnemonic)?;
    let cbor = request::account_hdkey_cbor(&seed)?;
    Ok(Arc::new(UrEncoder::new(
        &cbor,
        request::UR_HDKEY,
        max_fragment_len,
    )?))
}

/// Decode and check a scanned `eth-sign-request` (the `cbor` of a complete
/// [`ScannedUr`]) and describe it. Refuses anything it cannot show.
/// `testnet` = false accepts chain 56 only; true accepts chain 97 only. A
/// valid request for the other of the two is [`BunkerError::TestnetRequest`]
/// or [`BunkerError::MainnetRequest`], so the app can offer to flip the
/// setting and review the same bytes again; any other chain is `WrongChain`.
/// The `ur:crypto-hdkey` that pairs a website with one address only
/// (m/44'/60'/0'/0/`index`), built from the stored account key: no unlock.
/// It carries no chain code, so the website cannot derive the key set's other
/// addresses from it. One QR code, lowercase.
#[uniffi::export]
pub fn export_address(account_xpub: String, index: u32) -> Result<String> {
    let account = keys::AccountPub::parse(&account_xpub)?;
    let cbor = request::address_hdkey_cbor(&account, index)?;
    Ok(ur::ur::encode(
        &cbor,
        &ur::ur::Type::Custom(request::UR_HDKEY),
    ))
}

#[uniffi::export]
pub fn review_sign_request(
    mnemonic: String,
    request_cbor: Vec<u8>,
    testnet: bool,
) -> Result<TxReview> {
    let mnemonic = Zeroizing::new(mnemonic);
    let seed = keys::seed_from_phrase(&mnemonic)?;
    review_with_account(
        &keys::AccountPub::from_seed(&seed)?,
        &request_cbor,
        testnet,
        None,
        &tokenlist::TOKEN_LIST_PUBLIC_KEY,
    )
}

/// The account's public key with its origin, for [`review_sign_request_public`]:
/// `[<master fingerprint>/44'/60'/0']xpub...`. Holds no secret; the app can
/// keep it unlocked.
#[uniffi::export]
pub fn account_xpub(mnemonic: String) -> Result<String> {
    let mnemonic = Zeroizing::new(mnemonic);
    let seed = keys::seed_from_phrase(&mnemonic)?;
    Ok(keys::AccountPub::from_seed(&seed)?.encode())
}

/// [`review_sign_request`] without the seed: the same checks and the same
/// review, with addresses derived from `account_xpub` (as returned by
/// [`account_xpub`], parsed strictly).
#[uniffi::export]
pub fn review_sign_request_public(
    account_xpub: String,
    request_cbor: Vec<u8>,
    testnet: bool,
) -> Result<TxReview> {
    review_sign_request_public_with_tokens(account_xpub, request_cbor, testnet, None)
}

/// [`review_sign_request_public`] with a signed token list (the bytes of a
/// scanned `ur:bunker-token-list`). The list is verified again on every
/// call; one that fails is an error. A list for the other chain (56 vs 97)
/// is ignored. Pass the same bytes to [`sign_request_with_tokens`].
#[uniffi::export]
pub fn review_sign_request_public_with_tokens(
    account_xpub: String,
    request_cbor: Vec<u8>,
    testnet: bool,
    token_list: Option<Vec<u8>>,
) -> Result<TxReview> {
    review_public_with_key(
        &account_xpub,
        &request_cbor,
        testnet,
        token_list.as_deref(),
        &tokenlist::TOKEN_LIST_PUBLIC_KEY,
    )
}

/// The review path behind the public review exports, with the token list key
/// as a parameter so tests can use their own. Never exported over the FFI.
pub(crate) fn review_public_with_key(
    account_xpub: &str,
    request_cbor: &[u8],
    testnet: bool,
    token_list: Option<&[u8]>,
    key: &[u8; 32],
) -> Result<TxReview> {
    let account = keys::AccountPub::parse(account_xpub)?;
    review_with_account(&account, request_cbor, testnet, token_list, key)
}

/// The one review path behind every review export.
fn review_with_account(
    account: &keys::AccountPub,
    request_cbor: &[u8],
    testnet: bool,
    token_list: Option<&[u8]>,
    key: &[u8; 32],
) -> Result<TxReview> {
    let list = tokenlist::load_for_chain(token_list, request::expected_chain(testnet), key)?;
    let tokens = display::Tokens::with_list(list.as_ref(), request::expected_chain(testnet));
    request::build_review_public_with(
        &request::check_public(request_cbor, account, testnet)?,
        &tokens,
    )
}

/// The master key fingerprint a scanned `eth-sign-request` (the `cbor` of a
/// complete [`ScannedUr`]) names in its derivation path, as 8 lowercase hex
/// digits like `account_xpub`'s key origin, or `None` when it names none.
/// Only parses the request; the review checks everything else. The app uses
/// it to pick which of its stored wallets reviews the request.
#[uniffi::export]
pub fn sign_request_fingerprint(request_cbor: Vec<u8>) -> Result<Option<String>> {
    Ok(request::parse_sign_request(&request_cbor)?
        .source_fingerprint
        .map(|f| format!("{f:08x}")))
}

/// Whether this build has a token list key. Without one, every list is
/// refused, and the app can say so instead of offering an import.
#[uniffi::export]
pub fn token_list_key_set() -> bool {
    tokenlist::TOKEN_LIST_PUBLIC_KEY != [0; 32]
}

/// Verify a scanned `ur:bunker-token-list` against the token list key built
/// into this app and describe it for the import screen. Refused when this
/// build has no key (all zero).
#[uniffi::export]
pub fn verify_token_list(token_list: Vec<u8>) -> Result<TokenListInfo> {
    Ok(tokenlist::info_of(&tokenlist::verify_with_key(
        &token_list,
        &tokenlist::TOKEN_LIST_PUBLIC_KEY,
    )?))
}

/// Sign the same request bytes that were reviewed. Every check and the review
/// are redone from the bytes; nothing is cached. `account_xpub` is the account
/// key the review used ([`review_sign_request_public`]): signing is refused
/// unless it is exactly this seed's account key (public key, chain code,
/// depth, parent fingerprint, child number and master fingerprint), so a
/// tampered cached key can never change what the review showed (the "From"
/// line) without also stopping the signature. Returns the `ur:eth-signature`
/// to show to the hot wallet.
#[uniffi::export]
pub fn sign_request(
    mnemonic: String,
    account_xpub: String,
    request_cbor: Vec<u8>,
    testnet: bool,
    max_fragment_len: u32,
) -> Result<Arc<UrEncoder>> {
    sign_request_with_tokens(
        mnemonic,
        account_xpub,
        request_cbor,
        testnet,
        None,
        max_fragment_len,
    )
}

/// [`sign_request`] with the signed token list the review used
/// ([`review_sign_request_public_with_tokens`]): pass the very same bytes.
/// The list is verified again and the review rebuilt with it before signing.
#[uniffi::export]
pub fn sign_request_with_tokens(
    mnemonic: String,
    account_xpub: String,
    request_cbor: Vec<u8>,
    testnet: bool,
    token_list: Option<Vec<u8>>,
    max_fragment_len: u32,
) -> Result<Arc<UrEncoder>> {
    let mnemonic = Zeroizing::new(mnemonic);
    let (_, cbor) = sign_with_key(
        &mnemonic,
        &account_xpub,
        &request_cbor,
        testnet,
        token_list.as_deref(),
        &tokenlist::TOKEN_LIST_PUBLIC_KEY,
    )?;
    Ok(Arc::new(UrEncoder::new(
        &cbor,
        request::UR_SIGNATURE,
        max_fragment_len,
    )?))
}

/// Rust-side helper: the CBOR body of the `eth-signature` UR.
pub fn sign_request_cbor(
    mnemonic: &str,
    account_xpub: &str,
    request_cbor: &[u8],
    testnet: bool,
) -> Result<Vec<u8>> {
    Ok(sign_with_key(
        mnemonic,
        account_xpub,
        request_cbor,
        testnet,
        None,
        &tokenlist::TOKEN_LIST_PUBLIC_KEY,
    )?
    .1)
}

/// The signing path behind every sign export: the review it rebuilt (the
/// same value the review exports return for the same inputs) and the
/// `eth-signature` CBOR. Never exported over the FFI.
pub(crate) fn sign_with_key(
    mnemonic: &str,
    account_xpub: &str,
    request_cbor: &[u8],
    testnet: bool,
    token_list: Option<&[u8]>,
    key: &[u8; 32],
) -> Result<(TxReview, Vec<u8>)> {
    keys::AccountPub::parse(account_xpub)?;
    let seed = keys::seed_from_phrase(mnemonic)?;
    sign_with_seed(
        &seed[..],
        account_xpub,
        request_cbor,
        testnet,
        token_list,
        key,
    )
}

/// [`sign_with_key`] from a BIP32 master seed (a BIP39 seed or a SLIP-39
/// master secret): the one signing path behind every sign export.
pub(crate) fn sign_with_seed(
    seed: &[u8],
    account_xpub: &str,
    request_cbor: &[u8],
    testnet: bool,
    token_list: Option<&[u8]>,
    key: &[u8; 32],
) -> Result<(TxReview, Vec<u8>)> {
    let reviewed = keys::AccountPub::parse(account_xpub)?;
    if keys::AccountPub::from_seed(seed)? != reviewed {
        return Err(BunkerError::wrong_account(
            "The account key the review used does not belong to this recovery phrase, so the review may have \
             shown the wrong account. Nothing was signed. Unlock the account on the home screen to rebuild it, \
             then scan again.",
        ));
    }
    let list = tokenlist::load_for_chain(token_list, request::expected_chain(testnet), key)?;
    let tokens = display::Tokens::with_list(list.as_ref(), request::expected_chain(testnet));
    let checked = request::check(request_cbor, seed, testnet)?;
    let review = request::build_review_with(&checked, &tokens)?;
    let sig = request::sign(&checked)?;
    Ok((
        review,
        request::signature_cbor(checked.request.request_id.as_ref(), &sig),
    ))
}

/// Token list review/sign parity, with a test key (the built-in key is
/// all zero, so the exports refuse every list in this build).
#[cfg(test)]
mod token_list_tests {
    use super::*;
    use crate::cbor::Writer;
    use crate::tokenlist::tests::{entry, key, list, SECRET};
    use crate::tokenlist::tools::sign;

    const MN: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    const XPUB: &str = "[73c5da0a/44'/60'/0']xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt";

    fn rlp_bytes(b: &[u8]) -> Vec<u8> {
        if b.len() == 1 && b[0] < 0x80 {
            return b.to_vec();
        }
        assert!(b.len() <= 55);
        let mut v = vec![0x80 + b.len() as u8];
        v.extend_from_slice(b);
        v
    }

    /// A legacy EIP-155 transaction calling `transfer(0x66.., amount)` on `token`.
    fn transfer_request(token: [u8; 20], amount: u64, chain: u8) -> Vec<u8> {
        let mut data = vec![0xa9, 0x05, 0x9c, 0xbb];
        data.extend(abi::encode(&[
            abi::AbiValue::Address([0x66; 20]),
            abi::AbiValue::Uint(uint::U256::from_u64(amount)),
        ]));
        let mut body = Vec::new();
        for f in [
            &[1u8][..],
            &[0x3b, 0x9a, 0xca, 0x00],
            &[0x01, 0x86, 0xa0],
            &token,
            &[],
        ] {
            body.extend(rlp_bytes(f));
        }
        body.extend([0xb8, data.len() as u8]);
        body.extend(&data);
        body.extend(rlp_bytes(&[chain]));
        body.extend([0x80, 0x80]);
        let mut tx = vec![0xf8, body.len() as u8];
        tx.extend(body);
        let mut w = Writer::new();
        w.map(5);
        w.uint(1).tag(37).bytes(&[7u8; 16]);
        w.uint(2).bytes(&tx);
        w.uint(3).uint(1);
        w.uint(4).uint(u64::from(chain));
        w.uint(5).tag(304).map(1).uint(1).array(10);
        for (i, h) in [(44, true), (60, true), (0, true), (0, false), (0, false)] {
            w.uint(i).bool(h);
        }
        w.0
    }

    fn review(req: &[u8], testnet: bool, l: Option<&[u8]>) -> Result<TxReview> {
        review_public_with_key(XPUB, req, testnet, l, &key())
    }

    fn signed(req: &[u8], testnet: bool, l: Option<&[u8]>) -> Result<TxReview> {
        sign_with_key(MN, XPUB, req, testnet, l, &key()).map(|(r, _)| r)
    }

    /// [`transfer_request`] with a source fingerprint in its key path. The
    /// key path map is the request's last item, so key 2 goes at the end.
    fn with_fingerprint(req: &[u8], fp: u32) -> Vec<u8> {
        let mut w = Writer::new();
        w.uint(5).tag(304).map(1);
        let one = w.0;
        let at = req.windows(one.len()).position(|x| x == one).unwrap();
        let mut out = req.to_vec();
        // map(1) -> map(2): 0xa1 -> 0xa2.
        out[at + one.len() - 1] = 0xa2;
        let mut w = Writer::new();
        w.uint(2).uint(u64::from(fp));
        out.extend(w.0);
        out
    }

    #[test]
    fn request_fingerprint_is_read_without_a_wallet() {
        let req = transfer_request([0x11; 20], 1, 56);
        assert_eq!(sign_request_fingerprint(req.clone()).unwrap(), None);
        let ours = with_fingerprint(&req, 0x73c5da0a);
        assert_eq!(
            sign_request_fingerprint(ours.clone()).unwrap().as_deref(),
            Some("73c5da0a")
        );
        // The review accepts it, so the request is well formed.
        review(&ours, false, None).unwrap();
        // Leading zeros are kept: always 8 digits.
        let small = with_fingerprint(&req, 0x0000_0a0b);
        assert_eq!(
            sign_request_fingerprint(small.clone()).unwrap().as_deref(),
            Some("00000a0b")
        );
        let e = review(&small, false, None).unwrap_err();
        assert!(matches!(e, BunkerError::WrongAccount { .. }), "{e:?}");
        // Malformed bytes are an error, not None.
        assert!(sign_request_fingerprint(vec![0xa0]).is_err());
        assert!(sign_request_fingerprint(req[..req.len() - 1].to_vec()).is_err());
    }

    #[test]
    fn review_and_sign_agree_with_a_list() {
        let l = sign(&list(56, 7, vec![entry(0x11, "FOO", 6)]), &SECRET).unwrap();
        let req = transfer_request([0x11; 20], 2_500_000, 56);
        let r = review(&req, false, Some(&l)).unwrap();
        assert_eq!(signed(&req, false, Some(&l)).unwrap(), r);
        assert_eq!(r.fields[2].value, "2.5 FOO (token list #7)");
        assert!(
            r.fields[0]
                .value
                .ends_with("(FOO Token, issuer Example Issuer; token list #7)"),
            "{}",
            r.fields[0].value
        );
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        // The same request without the list: unknown token, also identical.
        let bare = review(&req, false, None).unwrap();
        assert_eq!(signed(&req, false, None).unwrap(), bare);
        assert_eq!(
            bare.fields[2].value,
            "2500000 (raw units of an unknown token)"
        );
        assert_eq!(bare.warnings[0], display::UNKNOWN_CONTRACT_WARNING);
        // The old exports are the new ones without a list.
        assert_eq!(
            review_sign_request_public(XPUB.into(), req.clone(), false).unwrap(),
            bare
        );
        assert_eq!(
            review_sign_request_public_with_tokens(XPUB.into(), req.clone(), false, None).unwrap(),
            bare
        );
        // The signature itself does not depend on the list.
        let (_, a) = sign_with_key(MN, XPUB, &req, false, Some(&l), &key()).unwrap();
        assert_eq!(a, sign_request_cbor(MN, XPUB, &req, false).unwrap());
    }

    #[test]
    fn a_bad_list_is_the_same_error_in_review_and_sign() {
        let mut l = sign(&list(56, 7, vec![entry(0x11, "FOO", 6)]), &SECRET).unwrap();
        *l.last_mut().unwrap() ^= 1;
        let req = transfer_request([0x11; 20], 1, 56);
        let e = review(&req, false, Some(&l)).unwrap_err();
        assert!(matches!(e, BunkerError::InvalidTokenList { .. }), "{e:?}");
        assert_eq!(signed(&req, false, Some(&l)).unwrap_err(), e);
        // Under the built-in (disabled) key, the exports refuse any list.
        let good = sign(&list(56, 7, vec![entry(0x11, "FOO", 6)]), &SECRET).unwrap();
        let e = review_sign_request_public_with_tokens(
            XPUB.into(),
            req.clone(),
            false,
            Some(good.clone()),
        )
        .unwrap_err();
        assert!(e.message().contains("signing key not set"), "{e}");
        let e2 = sign_request_with_tokens(MN.into(), XPUB.into(), req, false, Some(good), 200)
            .err()
            .unwrap();
        assert_eq!(e2, e);
    }

    #[test]
    fn a_list_for_the_other_chain_is_ignored_in_both() {
        let testnet_list = sign(&list(97, 3, vec![entry(0x11, "FOO", 6)]), &SECRET).unwrap();
        let mainnet_list = sign(&list(56, 3, vec![entry(0x11, "FOO", 6)]), &SECRET).unwrap();
        let req = transfer_request([0x11; 20], 2_500_000, 56);
        let r = review(&req, false, Some(&testnet_list)).unwrap();
        assert_eq!(r, signed(&req, false, Some(&testnet_list)).unwrap());
        assert_eq!(r, review(&req, false, None).unwrap());
        // On testnet, the testnet list is used and the mainnet one is not.
        let req97 = transfer_request([0x11; 20], 2_500_000, 97);
        let r = review(&req97, true, Some(&testnet_list)).unwrap();
        assert_eq!(r, signed(&req97, true, Some(&testnet_list)).unwrap());
        assert_eq!(r.fields[2].value, "2.5 FOO (token list #3)");
        assert!(r.is_testnet);
        let r = review(&req97, true, Some(&mainnet_list)).unwrap();
        assert_eq!(r, signed(&req97, true, Some(&mainnet_list)).unwrap());
        assert_eq!(r.fields[2].value, "2500000 (raw units of an unknown token)");
        assert_eq!(r.warnings[0], display::UNKNOWN_CONTRACT_WARNING);
        // The wrong setting is the same testnet/mainnet error in both.
        let e = review(&req97, false, Some(&testnet_list)).unwrap_err();
        assert!(matches!(e, BunkerError::TestnetRequest { .. }), "{e:?}");
        assert_eq!(signed(&req97, false, Some(&testnet_list)).unwrap_err(), e);
        let e = review(&req, true, Some(&mainnet_list)).unwrap_err();
        assert!(matches!(e, BunkerError::MainnetRequest { .. }), "{e:?}");
        assert_eq!(signed(&req, true, Some(&mainnet_list)).unwrap_err(), e);
    }

    #[test]
    fn conflicts_reach_the_review_and_the_import_info() {
        let usdt = display::hex20("55d398326f99059ff775485246999027b3197955");
        let mut e = entry(0, "USDX", 6);
        e.address = usdt;
        let l = list(56, 4, vec![entry(0x11, "FOO", 6), e]);
        let info = tokenlist::info_of(&l);
        assert_eq!(info.ignored.len(), 1);
        let bytes = sign(&l, &SECRET).unwrap();
        let req = transfer_request(usdt, 2_500_000_000_000_000_000, 56);
        let r = review(&req, false, Some(&bytes)).unwrap();
        assert_eq!(r, signed(&req, false, Some(&bytes)).unwrap());
        assert_eq!(r.fields[2].value, "2.5 USDT");
        assert_eq!(r.warnings, info.ignored);
    }
}
