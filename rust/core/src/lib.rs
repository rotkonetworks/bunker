//! Bigner core: everything that touches keys, transactions or QR payloads.
//! The Android app is a thin UI over these functions. See README.md for the
//! FFI surface.

uniffi::setup_scaffolding!();

use std::sync::Arc;

use zeroize::Zeroizing;

pub mod abi;
pub mod cbor;
pub mod display;
pub mod erc7730;
pub mod error;
pub mod keys;
pub mod request;
pub mod rlp;
pub mod tx;
pub mod uint;
pub mod ur_io;

pub use display::{FieldKind, ReviewField};
pub use error::BignerError;
pub use request::TxReview;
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
    keys::english_words().iter().map(|w| w.to_string()).collect()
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

/// The `ur:crypto-hdkey` that pairs Bigner with MetaMask/Rabby
/// ("Connect hardware wallet" -> QR-based). Show `next_part()` in a loop.
#[uniffi::export]
pub fn export_account(mnemonic: String, max_fragment_len: u32) -> Result<Arc<UrEncoder>> {
    let mnemonic = Zeroizing::new(mnemonic);
    let seed = keys::seed_from_phrase(&mnemonic)?;
    let cbor = request::account_hdkey_cbor(&seed)?;
    Ok(Arc::new(UrEncoder::new(&cbor, request::UR_HDKEY, max_fragment_len)?))
}

/// Decode and check a scanned `eth-sign-request` (the `cbor` of a complete
/// [`ScannedUr`]) and describe it. Refuses anything it cannot show.
/// `testnet` = false accepts chain 56 only; true accepts chain 97 only.
#[uniffi::export]
pub fn review_sign_request(mnemonic: String, request_cbor: Vec<u8>, testnet: bool) -> Result<TxReview> {
    let mnemonic = Zeroizing::new(mnemonic);
    let seed = keys::seed_from_phrase(&mnemonic)?;
    review_with_account(&keys::AccountPub::from_seed(&seed)?, &request_cbor, testnet)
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
pub fn review_sign_request_public(account_xpub: String, request_cbor: Vec<u8>, testnet: bool) -> Result<TxReview> {
    review_with_account(&keys::AccountPub::parse(&account_xpub)?, &request_cbor, testnet)
}

/// The one review path behind both review exports.
fn review_with_account(account: &keys::AccountPub, request_cbor: &[u8], testnet: bool) -> Result<TxReview> {
    request::build_review_public(&request::check_public(request_cbor, account, testnet)?)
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
    let mnemonic = Zeroizing::new(mnemonic);
    let cbor = sign_request_cbor(&mnemonic, &account_xpub, &request_cbor, testnet)?;
    Ok(Arc::new(UrEncoder::new(&cbor, request::UR_SIGNATURE, max_fragment_len)?))
}

/// Rust-side helper: the CBOR body of the `eth-signature` UR.
pub fn sign_request_cbor(mnemonic: &str, account_xpub: &str, request_cbor: &[u8], testnet: bool) -> Result<Vec<u8>> {
    let reviewed = keys::AccountPub::parse(account_xpub)?;
    let seed = keys::seed_from_phrase(mnemonic)?;
    if keys::AccountPub::from_seed(&seed)? != reviewed {
        return Err(BignerError::wrong_account(
            "The account key the review used does not belong to this recovery phrase, so the review may have \
             shown the wrong account. Nothing was signed. Unlock the account on the home screen to rebuild it, \
             then scan again.",
        ));
    }
    let checked = request::check(request_cbor, &seed, testnet)?;
    request::build_review(&checked)?;
    let sig = request::sign_tx(&checked)?;
    Ok(request::signature_cbor(checked.request.request_id.as_ref(), &sig))
}
