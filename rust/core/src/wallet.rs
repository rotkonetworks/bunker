//! The wallet secret: what the app stores (encrypted) and hands back to the
//! core for every operation that needs keys.
//!
//! Two kinds:
//!
//! - `Bip39`: a normalised English BIP39 phrase. The BIP32 seed is
//!   PBKDF2(phrase, "mnemonic"), empty passphrase, exactly as before.
//! - `Slip39`: the decrypted SLIP-39 master secret (16, 32 or 64 bytes) plus
//!   the non-secret share parameters. The master secret is the BIP32 seed.
//!   No share, no passphrase and no splitting randomness is stored, so the
//!   shares cannot be shown again: they exist only on the user's paper.
//!
//! The app treats the encoding as opaque bytes. It is versioned and parsed
//! strictly here, and only here:
//!
//! ```text
//! 0x01 0x01 origin(1) phrase(UTF-8)                    BIP39; origin 0 = phrase, 1 = Banana Split
//! 0x01 0x02 id(2, BE) ext(1) e(1) GT(1) G(1) T(1) N(1) len(1) master secret(len)
//!           SLIP-39; T = member threshold (0 when G > 1), N = member count (0 = unknown)
//! ```

use std::sync::Arc;

use zeroize::Zeroizing;

use crate::error::{BunkerError, Result};
use crate::keys;
use crate::slip39;
use crate::ur_io::UrEncoder;
use crate::{request, tokenlist, TxReview};

const FORMAT: u8 = 1;
const KIND_BIP39: u8 = 1;
const KIND_SLIP39: u8 = 2;
const ORIGIN_PHRASE: u8 = 0;
const ORIGIN_BANANA: u8 = 1;

/// SLIP-39 share parameters kept with the master secret, for Settings and
/// "Check my backup". None of them is secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slip39Params {
    pub identifier: u16,
    pub extendable: bool,
    pub iteration_exponent: u8,
    pub group_threshold: u8,
    pub group_count: u8,
    /// Member threshold of the single group; 0 for multi-group backups.
    pub member_threshold: u8,
    /// Shares created; 0 when restored (shares do not record it).
    pub member_count: u8,
}

pub enum WalletSecret {
    Bip39 {
        phrase: Zeroizing<String>,
        banana_split: bool,
    },
    Slip39 {
        master_secret: Zeroizing<Vec<u8>>,
        params: Slip39Params,
    },
}

fn bad_format() -> BunkerError {
    BunkerError::malformed(
        "The stored wallet is in an unknown format. Wipe Bunker and restore it from your backup.",
    )
}

impl WalletSecret {
    /// A BIP39 wallet from a typed phrase (validated and normalised).
    pub fn bip39(phrase: &str, banana_split: bool) -> Result<Self> {
        let m = keys::parse_mnemonic(phrase)?;
        Ok(Self::Bip39 {
            phrase: Zeroizing::new(m.to_string()),
            banana_split,
        })
    }

    pub fn encode(&self) -> Zeroizing<Vec<u8>> {
        let mut out = Zeroizing::new(vec![FORMAT]);
        match self {
            Self::Bip39 {
                phrase,
                banana_split,
            } => {
                out.push(KIND_BIP39);
                out.push(if *banana_split {
                    ORIGIN_BANANA
                } else {
                    ORIGIN_PHRASE
                });
                out.extend_from_slice(phrase.as_bytes());
            }
            Self::Slip39 {
                master_secret,
                params: p,
            } => {
                out.push(KIND_SLIP39);
                out.extend_from_slice(&p.identifier.to_be_bytes());
                out.extend_from_slice(&[
                    u8::from(p.extendable),
                    p.iteration_exponent,
                    p.group_threshold,
                    p.group_count,
                    p.member_threshold,
                    p.member_count,
                    master_secret.len() as u8,
                ]);
                out.extend_from_slice(master_secret);
            }
        }
        out
    }

    pub fn decode(b: &[u8]) -> Result<Self> {
        match b {
            [FORMAT, KIND_BIP39, origin, phrase @ ..] => {
                let banana_split = match *origin {
                    ORIGIN_PHRASE => false,
                    ORIGIN_BANANA => true,
                    _ => return Err(bad_format()),
                };
                let text = std::str::from_utf8(phrase).map_err(|_| bad_format())?;
                let w = Self::bip39(text, banana_split)?;
                // Only the canonical form is ever stored.
                match &w {
                    Self::Bip39 { phrase: p, .. } if p.as_bytes() == phrase => Ok(w),
                    _ => Err(bad_format()),
                }
            }
            [FORMAT, KIND_SLIP39, i0, i1, ext, e, gt, g, t, n, len, ms @ ..] => {
                let p = Slip39Params {
                    identifier: u16::from_be_bytes([*i0, *i1]),
                    extendable: match ext {
                        0 => false,
                        1 => true,
                        _ => return Err(bad_format()),
                    },
                    iteration_exponent: *e,
                    group_threshold: *gt,
                    group_count: *g,
                    member_threshold: *t,
                    member_count: *n,
                };
                let ok = p.identifier < 1 << 15
                    && p.iteration_exponent <= 15
                    && (1..=16).contains(&p.group_count)
                    && (1..=p.group_count).contains(&p.group_threshold)
                    && if p.group_count == 1 {
                        (1..=16).contains(&p.member_threshold)
                            && (p.member_count == 0
                                || (p.member_threshold..=16).contains(&p.member_count))
                    } else {
                        p.member_threshold == 0 && p.member_count == 0
                    }
                    && keys::SEED_LENGTHS.contains(&(*len as usize))
                    && ms.len() == *len as usize;
                if !ok {
                    return Err(bad_format());
                }
                Ok(Self::Slip39 {
                    master_secret: Zeroizing::new(ms.to_vec()),
                    params: p,
                })
            }
            _ => Err(bad_format()),
        }
    }

    /// The BIP32 master seed.
    pub fn seed(&self) -> Result<Zeroizing<Vec<u8>>> {
        match self {
            Self::Bip39 { phrase, .. } => {
                Ok(Zeroizing::new(keys::seed_from_phrase(phrase)?.to_vec()))
            }
            Self::Slip39 { master_secret, .. } => Ok(master_secret.clone()),
        }
    }

    pub fn info(&self) -> WalletInfo {
        match self {
            Self::Bip39 {
                phrase,
                banana_split,
            } => {
                let words = phrase.split(' ').count() as u32;
                WalletInfo {
                    kind: WalletKind::Bip39,
                    backup: if *banana_split {
                        format!("{words}-word recovery phrase, restored from Banana Split")
                    } else {
                        format!("{words}-word recovery phrase")
                    },
                    words,
                    banana_split: *banana_split,
                    identifier: 0,
                    group_threshold: 0,
                    group_count: 0,
                    member_threshold: 0,
                    member_count: 0,
                }
            }
            Self::Slip39 {
                master_secret,
                params: p,
            } => WalletInfo {
                kind: WalletKind::Slip39,
                backup: slip39_description(p),
                words: slip39::Share::word_count(master_secret.len()) as u32,
                banana_split: false,
                identifier: p.identifier,
                group_threshold: p.group_threshold,
                group_count: p.group_count,
                member_threshold: p.member_threshold,
                member_count: p.member_count,
            },
        }
    }
}

fn slip39_description(p: &Slip39Params) -> String {
    if p.group_count > 1 {
        format!(
            "SLIP-39 shares: {} of {} groups",
            p.group_threshold, p.group_count
        )
    } else if p.member_count > 0 {
        format!(
            "SLIP-39 shares: any {} of {}",
            p.member_threshold, p.member_count
        )
    } else if p.member_threshold == 1 {
        "SLIP-39 share: 1 share".into()
    } else {
        format!("SLIP-39 shares: {} needed", p.member_threshold)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WalletKind {
    Bip39,
    Slip39,
}

/// What Settings shows about the stored wallet. Holds no secret.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WalletInfo {
    pub kind: WalletKind,
    /// "24-word recovery phrase", "SLIP-39 shares: any 2 of 3", ...
    pub backup: String,
    /// Words of the phrase (BIP39) or of each share (SLIP-39).
    pub words: u32,
    /// BIP39 phrase recovered from a Banana Split backup.
    pub banana_split: bool,
    /// SLIP-39 only (0 otherwise): the backup's 15-bit identifier.
    pub identifier: u16,
    pub group_threshold: u8,
    pub group_count: u8,
    /// Shares needed (single group); 0 for multi-group.
    pub member_threshold: u8,
    /// Shares created; 0 when unknown (restored).
    pub member_count: u8,
}

/// A wallet recovered from a backup, ready to store.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RecoveredWallet {
    /// The wallet secret to encrypt and store (opaque).
    pub secret: Vec<u8>,
    /// EIP-55 address of m/44'/60'/0'/0/0, for the user to recognise.
    pub first_address: String,
    /// Master key fingerprint, 8 lowercase hex digits.
    pub fingerprint: String,
    pub info: WalletInfo,
}

impl RecoveredWallet {
    pub(crate) fn of(w: &WalletSecret) -> Result<Self> {
        let seed = w.seed()?;
        Ok(Self {
            secret: w.encode().to_vec(),
            first_address: keys::checksum_address(&keys::address_at(&seed[..], 0)?),
            fingerprint: format!("{:08x}", keys::master_fingerprint(&seed[..])?),
            info: w.info(),
        })
    }
}

/// Decode an app-supplied secret, wiping the app's copy on the Rust side.
fn open(secret: Vec<u8>) -> Result<WalletSecret> {
    let secret = Zeroizing::new(secret);
    WalletSecret::decode(&secret)
}

fn seed_of(secret: Vec<u8>) -> Result<Zeroizing<Vec<u8>>> {
    open(secret)?.seed()
}

// ---- exports ----------------------------------------------------------------------

/// The wallet secret for a BIP39 phrase (validated and normalised).
#[uniffi::export]
pub fn bip39_wallet_secret(phrase: String) -> Result<Vec<u8>> {
    let phrase = Zeroizing::new(phrase);
    Ok(WalletSecret::bip39(&phrase, false)?.encode().to_vec())
}

/// Kind and backup method of a stored wallet secret.
#[uniffi::export]
pub fn wallet_info(secret: Vec<u8>) -> Result<WalletInfo> {
    Ok(open(secret)?.info())
}

/// The BIP39 words of a BIP39 wallet, for "Show recovery phrase". A SLIP-39
/// wallet has no phrase: its shares were shown once, at creation.
#[uniffi::export]
pub fn wallet_recovery_phrase(secret: Vec<u8>) -> Result<Vec<String>> {
    match open(secret)? {
        WalletSecret::Bip39 { phrase, .. } => Ok(phrase.split(' ').map(str::to_string).collect()),
        WalletSecret::Slip39 { .. } => Err(BunkerError::NotSupported {
            message: "This wallet is backed up as SLIP-39 shares. They were shown once, when the wallet was created, \
                      and are not stored, so they cannot be shown again."
                .into(),
        }),
    }
}

/// "Check my backup" for a BIP39 wallet: the 0-based `positions` whose typed
/// word in `answers` is wrong. Empty: the backup matches.
#[uniffi::export]
pub fn wallet_check_words(
    secret: Vec<u8>,
    positions: Vec<u32>,
    answers: Vec<String>,
) -> Result<Vec<u32>> {
    let WalletSecret::Bip39 { phrase, .. } = open(secret)? else {
        return Err(BunkerError::NotSupported {
            message: "This wallet has no recovery phrase.".into(),
        });
    };
    if positions.len() != answers.len() {
        return Err(BunkerError::internal("One answer per position."));
    }
    let words: Vec<&str> = phrase.split(' ').collect();
    Ok(positions
        .iter()
        .zip(&answers)
        .filter(|(&p, a)| {
            words.get(p as usize).is_none_or(|w| {
                !slip39::ct_eq(w.as_bytes(), a.trim().to_ascii_lowercase().as_bytes())
            })
        })
        .map(|(&p, _)| p)
        .collect())
}

/// [`crate::derive_address`] for a wallet secret.
#[uniffi::export]
pub fn wallet_derive_address(secret: Vec<u8>, index: u32) -> Result<String> {
    let seed = seed_of(secret)?;
    Ok(keys::checksum_address(&keys::address_at(&seed[..], index)?))
}

/// [`crate::master_fingerprint`] for a wallet secret.
#[uniffi::export]
pub fn wallet_master_fingerprint(secret: Vec<u8>) -> Result<String> {
    let seed = seed_of(secret)?;
    Ok(format!("{:08x}", keys::master_fingerprint(&seed[..])?))
}

/// [`crate::export_account`] for a wallet secret.
#[uniffi::export]
pub fn wallet_export_account(secret: Vec<u8>, max_fragment_len: u32) -> Result<Arc<UrEncoder>> {
    let seed = seed_of(secret)?;
    let cbor = request::account_hdkey_cbor(&seed[..])?;
    Ok(Arc::new(UrEncoder::new(
        &cbor,
        request::UR_HDKEY,
        max_fragment_len,
    )?))
}

/// [`crate::account_xpub`] for a wallet secret.
#[uniffi::export]
pub fn wallet_account_xpub(secret: Vec<u8>) -> Result<String> {
    let seed = seed_of(secret)?;
    Ok(keys::AccountPub::from_seed(&seed[..])?.encode())
}

/// [`crate::review_sign_request`] for a wallet secret.
#[uniffi::export]
pub fn wallet_review_sign_request(
    secret: Vec<u8>,
    request_cbor: Vec<u8>,
    testnet: bool,
    allow_blind: bool,
) -> Result<TxReview> {
    let seed = seed_of(secret)?;
    crate::review_with_account(
        &keys::AccountPub::from_seed(&seed[..])?,
        &request_cbor,
        testnet,
        allow_blind,
        None,
        &tokenlist::TOKEN_LIST_PUBLIC_KEY,
    )
}

/// [`crate::sign_request`] for a wallet secret.
#[uniffi::export]
pub fn wallet_sign_request(
    secret: Vec<u8>,
    account_xpub: String,
    request_cbor: Vec<u8>,
    testnet: bool,
    allow_blind: bool,
    max_fragment_len: u32,
) -> Result<Arc<UrEncoder>> {
    wallet_sign_request_with_tokens(
        secret,
        account_xpub,
        request_cbor,
        testnet,
        allow_blind,
        None,
        max_fragment_len,
    )
}

/// [`crate::sign_request_with_tokens`] for a wallet secret.
#[uniffi::export]
pub fn wallet_sign_request_with_tokens(
    secret: Vec<u8>,
    account_xpub: String,
    request_cbor: Vec<u8>,
    testnet: bool,
    allow_blind: bool,
    token_list: Option<Vec<u8>>,
    max_fragment_len: u32,
) -> Result<Arc<UrEncoder>> {
    // Same order as the phrase path: the xpub is parsed before the secret.
    keys::AccountPub::parse(&account_xpub)?;
    let seed = seed_of(secret)?;
    let (_, cbor) = crate::sign_with_seed(
        &seed[..],
        &account_xpub,
        &request_cbor,
        testnet,
        allow_blind,
        token_list.as_deref(),
        &tokenlist::TOKEN_LIST_PUBLIC_KEY,
    )?;
    Ok(Arc::new(UrEncoder::new(
        &cbor,
        request::UR_SIGNATURE,
        max_fragment_len,
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MN: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    fn slip(ms: Vec<u8>, p: Slip39Params) -> Vec<u8> {
        WalletSecret::Slip39 {
            master_secret: Zeroizing::new(ms),
            params: p,
        }
        .encode()
        .to_vec()
    }

    fn params() -> Slip39Params {
        Slip39Params {
            identifier: 0x1234,
            extendable: true,
            iteration_exponent: 1,
            group_threshold: 1,
            group_count: 1,
            member_threshold: 2,
            member_count: 3,
        }
    }

    #[test]
    fn bip39_secret_matches_the_phrase_api() {
        let s = bip39_wallet_secret(format!("  {}", MN.to_uppercase())).unwrap();
        assert_eq!(&s[..3], &[1, 1, 0]);
        assert_eq!(&s[3..], MN.as_bytes());
        for i in [0, 1, 4] {
            assert_eq!(
                wallet_derive_address(s.clone(), i).unwrap(),
                crate::derive_address(MN.into(), i).unwrap()
            );
        }
        assert_eq!(
            wallet_master_fingerprint(s.clone()).unwrap(),
            crate::master_fingerprint(MN.into()).unwrap()
        );
        assert_eq!(
            wallet_account_xpub(s.clone()).unwrap(),
            crate::account_xpub(MN.into()).unwrap()
        );
        let a = wallet_export_account(s.clone(), 200).unwrap();
        let b = crate::export_account(MN.into(), 200).unwrap();
        assert_eq!(a.next_part(), b.next_part());
        let info = wallet_info(s.clone()).unwrap();
        assert_eq!(
            (info.kind, info.words, info.backup.as_str()),
            (WalletKind::Bip39, 12, "12-word recovery phrase")
        );
        assert_eq!(wallet_recovery_phrase(s.clone()).unwrap().join(" "), MN);
        assert_eq!(
            wallet_check_words(
                s.clone(),
                vec![0, 11, 5],
                vec!["Abandon ".into(), "about".into(), "x".into()]
            )
            .unwrap(),
            vec![5]
        );
        assert_eq!(
            wallet_check_words(s, vec![12], vec!["abandon".into()]).unwrap(),
            vec![12]
        );
    }

    #[test]
    fn slip39_secret_uses_the_master_secret_as_bip32_seed() {
        // BIP32 test vector 1 seed (16 bytes): master fingerprint 3442193e.
        let ms: Vec<u8> = (0u8..16).collect();
        let s = slip(ms, params());
        assert_eq!(wallet_master_fingerprint(s.clone()).unwrap(), "3442193e");
        let info = wallet_info(s.clone()).unwrap();
        assert_eq!(
            (info.kind, info.words, info.backup.as_str()),
            (WalletKind::Slip39, 20, "SLIP-39 shares: any 2 of 3")
        );
        assert!(matches!(
            wallet_recovery_phrase(s.clone()),
            Err(BunkerError::NotSupported { .. })
        ));
        assert!(wallet_check_words(s, vec![0], vec!["a".into()]).is_err());
    }

    #[test]
    fn decode_is_strict() {
        let good = slip(vec![7; 32], params());
        assert!(WalletSecret::decode(&good).is_ok());
        let mut bad = vec![
            vec![],
            vec![2, 2],
            [&good[..good.len() - 1]].concat(),
            [&good[..], &[0]].concat(),
            MN.as_bytes().to_vec(),
            [&[1u8, 1, 2][..], MN.as_bytes()].concat(),
            [&[1u8, 1, 0][..], MN.to_uppercase().as_bytes()].concat(),
            [&[1u8, 1, 0][..], format!("{MN} ").as_bytes()].concat(),
        ];
        for (i, v) in [(4, 2u8), (5, 16), (6, 2), (8, 0), (9, 1), (10, 20)] {
            let mut b = good.clone();
            b[i] = v;
            bad.push(b);
        }
        let mut b = good.clone();
        b[2] = 0x80; // identifier above 15 bits
        bad.push(b);
        for b in &bad {
            assert!(WalletSecret::decode(b).is_err(), "{b:?}");
        }
        // A restored backup: member count unknown.
        let mut p = params();
        p.member_count = 0;
        assert_eq!(
            wallet_info(slip(vec![7; 32], p)).unwrap().backup,
            "SLIP-39 shares: 2 needed"
        );
    }
}
