//! Recovery phrases, BIP32 derivation on m/44'/60'/0'/0/i and EIP-55 addresses.

use bip32::{ChildNumber, Prefix, XPrv, XPub};
use bip39::{Language, Mnemonic};
use k256::ecdsa::{SigningKey, VerifyingKey};
use sha3::{Digest, Keccak256};
use zeroize::Zeroizing;

use crate::error::{BunkerError, Result};

const HARDENED: u32 = 0x8000_0000;
/// BIP32 master seed lengths Bunker derives from: 16 and 32 bytes (SLIP-39
/// master secrets) and 64 bytes (BIP39 seeds, also a valid SLIP-39 length).
pub const SEED_LENGTHS: [usize; 3] = [16, 32, 64];
/// m/44'/60'/0' as raw indices.
pub const ACCOUNT_PATH: [u32; 3] = [44 | HARDENED, 60 | HARDENED, HARDENED];
/// Highest address index Bunker will derive (non-hardened range).
pub const MAX_INDEX: u32 = HARDENED - 1;

pub fn keccak256(data: &[u8]) -> [u8; 32] {
    Keccak256::digest(data).into()
}

/// 24 English words from 256 bits of OS randomness.
pub fn generate_mnemonic() -> Result<Zeroizing<String>> {
    let mut entropy = Zeroizing::new([0u8; 32]);
    getrandom::getrandom(entropy.as_mut())
        .map_err(|_| BunkerError::internal("The phone did not provide randomness."))?;
    let m = Mnemonic::from_entropy_in(Language::English, entropy.as_ref())
        .map_err(|_| BunkerError::internal("Could not create a recovery phrase."))?;
    Ok(Zeroizing::new(m.to_string()))
}

/// The BIP39 English word list.
pub fn english_words() -> &'static [&'static str; 2048] {
    Language::English.word_list()
}

/// Parse a typed phrase: case and extra whitespace are forgiven, wrong words
/// and a bad checksum are not.
pub fn parse_mnemonic(phrase: &str) -> Result<Mnemonic> {
    let mut normalized = Zeroizing::new(String::with_capacity(phrase.len()));
    for w in phrase.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        normalized.extend(w.chars().flat_map(char::to_lowercase));
    }
    let words = normalized.split(' ').count();
    if ![12, 15, 18, 21, 24].contains(&words) {
        return Err(BunkerError::InvalidMnemonic {
            message: format!(
                "A recovery phrase has 12, 15, 18, 21 or 24 words; this one has {words}."
            ),
        });
    }
    if let Some(bad) = normalized
        .split(' ')
        .position(|w| Language::English.find_word(w).is_none())
    {
        return Err(BunkerError::InvalidMnemonic {
            message: format!("Word {} is not in the BIP39 English word list.", bad + 1),
        });
    }
    Mnemonic::parse_in_normalized(Language::English, &normalized).map_err(|_| {
        BunkerError::InvalidMnemonic {
            message: "The words are valid but the checksum is wrong; check the order and spelling."
                .into(),
        }
    })
}

/// The 64-byte BIP39 seed (empty passphrase).
pub fn seed_from_phrase(phrase: &str) -> Result<Zeroizing<[u8; 64]>> {
    let m = parse_mnemonic(phrase)?;
    Ok(Zeroizing::new(m.to_seed_normalized("")))
}

/// BIP32 key at `path` from a master seed of 16, 32 or 64 bytes (a BIP39
/// seed, or a SLIP-39 master secret used as the BIP32 seed).
fn derive<S: AsRef<[u8]> + ?Sized>(seed: &S, path: &[u32]) -> Result<XPrv> {
    let seed = seed.as_ref();
    if !SEED_LENGTHS.contains(&seed.len()) {
        return Err(BunkerError::internal(
            "Key derivation failed: unsupported seed length.",
        ));
    }
    let mut key = XPrv::new(seed).map_err(|_| BunkerError::internal("Key derivation failed."))?;
    for &i in path {
        key = key
            .derive_child(ChildNumber(i))
            .map_err(|_| BunkerError::internal("Key derivation failed."))?;
    }
    Ok(key)
}

/// Data needed to export the account (m/44'/60'/0') to a watch-only wallet.
pub struct AccountXpub {
    pub master_fingerprint: u32,
    pub parent_fingerprint: u32,
    pub public_key: [u8; 33],
    pub chain_code: [u8; 32],
}

pub fn account_xpub<S: AsRef<[u8]> + ?Sized>(seed: &S) -> Result<AccountXpub> {
    let master = derive(seed, &[])?;
    let master_fingerprint = u32::from_be_bytes(master.public_key().fingerprint());
    let parent = derive(seed, &ACCOUNT_PATH[..2])?;
    let parent_fingerprint = u32::from_be_bytes(parent.public_key().fingerprint());
    let account = derive(seed, &ACCOUNT_PATH)?;
    let xpub = account.public_key();
    Ok(AccountXpub {
        master_fingerprint,
        parent_fingerprint,
        public_key: xpub.to_bytes(),
        chain_code: account.attrs().chain_code,
    })
}

/// The public half of the account m/44'/60'/0' plus the wallet's master
/// fingerprint: everything a review needs, nothing that can sign.
///
/// Text form (BIP 380 key origin + BIP 32 xpub):
/// `[<fingerprint, 8 lowercase hex>/44'/60'/0']xpub...`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountPub {
    pub master_fingerprint: u32,
    xpub: XPub,
}

const ORIGIN_SUFFIX: &str = "/44'/60'/0']";

fn bad_account_key() -> BunkerError {
    BunkerError::malformed("The stored account key is malformed.")
}

impl AccountPub {
    pub fn from_seed<S: AsRef<[u8]> + ?Sized>(seed: &S) -> Result<Self> {
        Ok(Self {
            master_fingerprint: master_fingerprint(seed)?,
            xpub: XPub::from(&derive(seed, &ACCOUNT_PATH)?),
        })
    }

    pub fn encode(&self) -> String {
        format!(
            "[{:08x}{ORIGIN_SUFFIX}{}",
            self.master_fingerprint,
            self.xpub.to_string(Prefix::XPUB)
        )
    }

    /// Strict inverse of [`AccountPub::encode`]: the origin must be exactly
    /// this account's path, the key a mainnet `xpub` at depth 3 with child
    /// 0', and the text must re-encode to itself.
    pub fn parse(s: &str) -> Result<Self> {
        let rest = s.strip_prefix('[').ok_or_else(bad_account_key)?;
        let fp_hex = rest.get(..8).ok_or_else(bad_account_key)?;
        if !fp_hex
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(bad_account_key());
        }
        let master_fingerprint = u32::from_str_radix(fp_hex, 16).map_err(|_| bad_account_key())?;
        let key = rest[8..]
            .strip_prefix(ORIGIN_SUFFIX)
            .ok_or_else(bad_account_key)?;
        if !key.starts_with("xpub") {
            return Err(bad_account_key());
        }
        let xpub: XPub = key.parse().map_err(|_| bad_account_key())?;
        let a = xpub.attrs();
        if a.depth != 3 || a.child_number != ChildNumber(ACCOUNT_PATH[2]) {
            return Err(bad_account_key());
        }
        let parsed = Self {
            master_fingerprint,
            xpub,
        };
        if parsed.encode() != s {
            return Err(bad_account_key());
        }
        Ok(parsed)
    }

    /// Compressed public key of m/44'/60'/0'/0/index, from public data only.
    pub fn public_key(&self, index: u32) -> Result<[u8; 33]> {
        if index > MAX_INDEX {
            return Err(BunkerError::wrong_account("Address index is out of range."));
        }
        let fail = |_| BunkerError::internal("Key derivation failed.");
        let child = self.xpub.derive_child(ChildNumber(0)).map_err(fail)?;
        let child = child.derive_child(ChildNumber(index)).map_err(fail)?;
        Ok(child.to_bytes())
    }

    /// Address of m/44'/60'/0'/0/index, derived from public data only.
    pub fn address(&self, index: u32) -> Result<[u8; 20]> {
        if index > MAX_INDEX {
            return Err(BunkerError::wrong_account("Address index is out of range."));
        }
        let fail = |_| BunkerError::internal("Key derivation failed.");
        let child = self.xpub.derive_child(ChildNumber(0)).map_err(fail)?;
        let child = child.derive_child(ChildNumber(index)).map_err(fail)?;
        Ok(address_of(child.public_key()))
    }
}

pub fn master_fingerprint<S: AsRef<[u8]> + ?Sized>(seed: &S) -> Result<u32> {
    let master = derive(seed, &[])?;
    Ok(u32::from_be_bytes(master.public_key().fingerprint()))
}

/// Signing key for m/44'/60'/0'/0/index.
pub fn signing_key<S: AsRef<[u8]> + ?Sized>(seed: &S, index: u32) -> Result<SigningKey> {
    if index > MAX_INDEX {
        return Err(BunkerError::wrong_account("Address index is out of range."));
    }
    let path = [ACCOUNT_PATH[0], ACCOUNT_PATH[1], ACCOUNT_PATH[2], 0, index];
    Ok(derive(seed, &path)?.private_key().clone())
}

pub fn address_of(key: &VerifyingKey) -> [u8; 20] {
    let point = key.to_sec1_point(false);
    let hash = keccak256(&point.as_bytes()[1..]);
    let mut out = [0u8; 20];
    out.copy_from_slice(&hash[12..]);
    out
}

/// EIP-55 mixed-case checksum encoding, with 0x prefix.
pub fn checksum_address(addr: &[u8; 20]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let lower: Vec<u8> = addr
        .iter()
        .flat_map(|b| [HEX[(b >> 4) as usize], HEX[(b & 0xf) as usize]])
        .collect();
    let hash = keccak256(&lower);
    let mut out = String::with_capacity(42);
    out.push_str("0x");
    for (i, &c) in lower.iter().enumerate() {
        let nibble = (hash[i / 2] >> (if i % 2 == 0 { 4 } else { 0 })) & 0xf;
        if c.is_ascii_alphabetic() && nibble >= 8 {
            out.push(c.to_ascii_uppercase() as char);
        } else {
            out.push(c as char);
        }
    }
    out
}

pub fn address_at<S: AsRef<[u8]> + ?Sized>(seed: &S, index: u32) -> Result<[u8; 20]> {
    let key = signing_key(seed, index)?;
    Ok(address_of(key.verifying_key()))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const ABANDON: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

    #[test]
    fn known_address() {
        let seed = seed_from_phrase(ABANDON).unwrap();
        let a = address_at(&seed, 0).unwrap();
        assert_eq!(
            checksum_address(&a),
            "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"
        );
    }

    #[test]
    fn eip55_spec_vectors() {
        // From the EIP-55 specification.
        for s in [
            "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
            "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
            "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
            "0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
        ] {
            let mut b = [0u8; 20];
            for (i, byte) in b.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&s[2 + 2 * i..4 + 2 * i], 16).unwrap();
            }
            assert_eq!(checksum_address(&b), s);
        }
    }

    #[test]
    fn mnemonic_rules() {
        let g = generate_mnemonic().unwrap();
        assert_eq!(g.split(' ').count(), 24);
        parse_mnemonic(&g).unwrap();
        assert!(parse_mnemonic("  ABANDON abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon\tabout ").is_ok());
        assert!(matches!(
            parse_mnemonic("abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon"),
            Err(BunkerError::InvalidMnemonic { .. })
        ));
        assert!(parse_mnemonic("abandon xyzzy").is_err());
    }

    #[test]
    fn english_word_list() {
        let w = crate::bip39_english_words();
        assert_eq!(w.len(), 2048);
        assert_eq!((w[0].as_str(), w[2047].as_str()), ("abandon", "zoo"));
        assert!(w.windows(2).all(|p| p[0] < p[1]));
        // Every word is lower-case ASCII and the first four letters identify it.
        assert!(w
            .iter()
            .all(|x| (3..=8).contains(&x.len()) && x.bytes().all(|b| b.is_ascii_lowercase())));
        let mut prefixes: Vec<&str> = w.iter().map(|x| &x[..x.len().min(4)]).collect();
        prefixes.dedup();
        assert_eq!(prefixes.len(), 2048);
    }

    #[test]
    fn account_pub_roundtrip_and_strict() {
        let seed = seed_from_phrase(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
        )
        .unwrap();
        let acct = AccountPub::from_seed(&seed).unwrap();
        let text = acct.encode();
        assert!(text.starts_with("[73c5da0a/44'/60'/0']xpub"), "{text}");
        assert_eq!(AccountPub::parse(&text).unwrap(), acct);
        // Public derivation agrees with private derivation.
        for i in [0, 1, 7, 1000, MAX_INDEX] {
            let k = signing_key(&seed, i).unwrap();
            assert_eq!(
                acct.address(i).unwrap(),
                address_of(k.verifying_key()),
                "index {i}"
            );
        }
        assert_eq!(
            checksum_address(&acct.address(0).unwrap()),
            "0x9858EfFD232B4033E47d90003D41EC34EcaEda94"
        );
        assert!(acct.address(MAX_INDEX + 1).is_err());

        let key = &text["[73c5da0a/44'/60'/0']".len()..];
        let master_xpub = XPub::from(&derive(&seed, &[]).unwrap()).to_string(Prefix::XPUB);
        let child1 =
            XPub::from(&derive(&seed, &[ACCOUNT_PATH[0], ACCOUNT_PATH[1], HARDENED | 1]).unwrap())
                .to_string(Prefix::XPUB);
        let bad = [
            format!("[73C5DA0A/44'/60'/0']{key}"),
            format!("[73c5da0a/44'/60'/1']{key}"),
            format!("[73c5da0a/44h/60h/0h]{key}"),
            format!("73c5da0a/44'/60'/0']{key}"),
            format!("[73c5da0a/44'/60'/0']{key} "),
            format!(" [73c5da0a/44'/60'/0']{key}"),
            format!("[73c5da0/44'/60'/0']{key}"),
            format!("[73c5da0a/44'/60'/0']{}", &key[..key.len() - 1]),
            format!("[73c5da0a/44'/60'/0']{master_xpub}"),
            format!("[73c5da0a/44'/60'/0']{child1}"),
            format!("[73c5da0a/44'/60'/0']{}", key.replacen("xpub", "tpub", 1)),
            String::new(),
        ];
        for b in &bad {
            assert!(AccountPub::parse(b).is_err(), "{b}");
        }
    }

    /// Equality, which `sign_request` relies on, covers the key, the chain
    /// code and the master fingerprint separately.
    #[test]
    fn account_pub_equality_is_exact() {
        let seed = seed_from_phrase(ABANDON).unwrap();
        let acct = AccountPub::from_seed(&seed).unwrap();
        let other_fp = AccountPub {
            master_fingerprint: acct.master_fingerprint ^ 1,
            ..acct.clone()
        };
        assert_ne!(acct, other_fp);
        let mut attrs = acct.xpub.attrs().clone();
        attrs.chain_code[0] ^= 1;
        let other_cc = AccountPub {
            xpub: XPub::new(*acct.xpub.public_key(), attrs),
            ..acct.clone()
        };
        assert_ne!(acct, other_cc);
        let other_seed = seed_from_phrase(
            "legal winner thank year wave sausage worth useful legal winner thank yellow",
        )
        .unwrap();
        let other_key = AccountPub {
            xpub: XPub::new(
                *AccountPub::from_seed(&other_seed)
                    .unwrap()
                    .xpub
                    .public_key(),
                acct.xpub.attrs().clone(),
            ),
            ..acct.clone()
        };
        assert_ne!(acct, other_key);
        // All three still parse: only the comparison catches them.
        for a in [&other_fp, &other_cc, &other_key] {
            assert_eq!(&AccountPub::parse(&a.encode()).unwrap(), a);
        }
    }
}
