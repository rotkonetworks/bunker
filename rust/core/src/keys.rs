//! Recovery phrases, BIP32 derivation on m/44'/60'/0'/0/i and EIP-55 addresses.

use bip32::{ChildNumber, XPrv};
use bip39::{Language, Mnemonic};
use k256::ecdsa::{SigningKey, VerifyingKey};
use sha3::{Digest, Keccak256};
use zeroize::Zeroizing;

use crate::error::{BignerError, Result};

const HARDENED: u32 = 0x8000_0000;
/// m/44'/60'/0' as raw indices.
pub const ACCOUNT_PATH: [u32; 3] = [44 | HARDENED, 60 | HARDENED, HARDENED];
/// Highest address index Bigner will derive (non-hardened range).
pub const MAX_INDEX: u32 = HARDENED - 1;

pub fn keccak256(data: &[u8]) -> [u8; 32] {
    Keccak256::digest(data).into()
}

/// 24 English words from 256 bits of OS randomness.
pub fn generate_mnemonic() -> Result<Zeroizing<String>> {
    let mut entropy = Zeroizing::new([0u8; 32]);
    getrandom::getrandom(entropy.as_mut())
        .map_err(|_| BignerError::internal("The phone did not provide randomness."))?;
    let m = Mnemonic::from_entropy_in(Language::English, entropy.as_ref())
        .map_err(|_| BignerError::internal("Could not create a recovery phrase."))?;
    Ok(Zeroizing::new(m.to_string()))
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
        return Err(BignerError::InvalidMnemonic {
            message: format!("A recovery phrase has 12, 15, 18, 21 or 24 words; this one has {words}."),
        });
    }
    if let Some(bad) = normalized
        .split(' ')
        .position(|w| Language::English.find_word(w).is_none())
    {
        return Err(BignerError::InvalidMnemonic {
            message: format!("Word {} is not in the BIP39 English word list.", bad + 1),
        });
    }
    Mnemonic::parse_in_normalized(Language::English, &normalized).map_err(|_| {
        BignerError::InvalidMnemonic {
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

fn derive(seed: &[u8; 64], path: &[u32]) -> Result<XPrv> {
    let mut key = XPrv::new(seed).map_err(|_| BignerError::internal("Key derivation failed."))?;
    for &i in path {
        key = key
            .derive_child(ChildNumber(i))
            .map_err(|_| BignerError::internal("Key derivation failed."))?;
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

pub fn account_xpub(seed: &[u8; 64]) -> Result<AccountXpub> {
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

pub fn master_fingerprint(seed: &[u8; 64]) -> Result<u32> {
    let master = derive(seed, &[])?;
    Ok(u32::from_be_bytes(master.public_key().fingerprint()))
}

/// Signing key for m/44'/60'/0'/0/index.
pub fn signing_key(seed: &[u8; 64], index: u32) -> Result<SigningKey> {
    if index > MAX_INDEX {
        return Err(BignerError::wrong_account("Address index is out of range."));
    }
    let path = [ACCOUNT_PATH[0], ACCOUNT_PATH[1], ACCOUNT_PATH[2], 0, index];
    Ok(derive(seed, &path)?.private_key().clone())
}

pub fn address_of(key: &VerifyingKey) -> [u8; 20] {
    let point = key.to_encoded_point(false);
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

pub fn address_at(seed: &[u8; 64], index: u32) -> Result<[u8; 20]> {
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
        assert_eq!(checksum_address(&a), "0x9858EfFD232B4033E47d90003D41EC34EcaEda94");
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
            Err(BignerError::InvalidMnemonic { .. })
        ));
        assert!(parse_mnemonic("abandon xyzzy").is_err());
    }
}
