//! The hot side of Bunker's QR protocol (ERC-4527).
//!
//! A website or app that wants a Bunker phone to sign for it does three
//! things, all here and all without secrets:
//!
//! 1. **Pair**: read the phone's `crypto-hdkey` QR ([`Account::from_hdkey`]).
//!    It carries the public key of m/44'/60'/0', from which every address is
//!    derived locally.
//! 2. **Ask**: build an `eth-sign-request` for a transaction
//!    ([`SignRequest::new`]) and show it as QR codes ([`ur::Encoder`], [`qr`]).
//! 3. **Finish**: read the phone's `eth-signature` QR and turn it into a
//!    signed transaction ([`SignRequest::finish`]). The signature is checked
//!    here against the request and the paired account before anything is
//!    returned, so a wrong or foreign signature never reaches the network.
//!
//! Bunker shows and signs only what it can decode, so a request for a
//! contract call it has no descriptor for comes back refused on the phone.

mod cbor;
pub mod qr;
mod rlp;
pub mod ur;
#[cfg(target_arch = "wasm32")]
mod wasm;

use bip32::{ChildNumber, ExtendedKeyAttrs, XPub};
use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
use sha3::{Digest, Keccak256};

pub const UR_HDKEY: &str = "crypto-hdkey";
pub const UR_SIGN_REQUEST: &str = "eth-sign-request";
pub const UR_SIGNATURE: &str = "eth-signature";

const TAG_UUID: u64 = 37;
const TAG_KEYPATH: u64 = 304;
const HARDENED: u32 = 0x8000_0000;
/// Bunker signs for BNB Smart Chain and its testnet only.
pub const CHAINS: [u64; 2] = [56, 97];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The bytes are not the message they should be.
    Malformed(&'static str),
    /// A well-formed QR code that is not the one expected here.
    Unexpected(String),
    /// The signature is not this account's signature of this request.
    BadSignature(&'static str),
    /// The request cannot be made.
    Invalid(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Malformed(m) | Error::BadSignature(m) | Error::Invalid(m) => f.write_str(m),
            Error::Unexpected(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for Error {}

pub fn keccak256(data: &[u8]) -> [u8; 32] {
    Keccak256::digest(data).into()
}

fn address_of(key: &VerifyingKey) -> [u8; 20] {
    let point = key.to_sec1_point(false);
    let mut out = [0u8; 20];
    out.copy_from_slice(&keccak256(&point.as_bytes()[1..])[12..]);
    out
}

// ---- pairing --------------------------------------------------------------------

/// A paired wallet: the public half of m/44'/60'/0' and the wallet's master
/// fingerprint, which names the key set on the phone.
#[derive(Clone, Debug)]
pub struct Account {
    pub master_fingerprint: u32,
    /// What the device calls itself ("Bunker").
    pub name: String,
    key: Paired,
    /// The `crypto-hdkey` it came from, kept so the pairing can be stored.
    hdkey: Vec<u8>,
}

/// What a pairing code handed over.
#[derive(Clone, Debug)]
enum Paired {
    /// The account key m/44'/60'/0' with its chain code: every address follows.
    Account(XPub),
    /// One key, m/44'/60'/0'/0/index, and nothing to derive others from.
    Address { index: u32, address: [u8; 20] },
}

impl Account {
    /// Read the CBOR of a `ur:crypto-hdkey` that names its master
    /// fingerprint. Two forms are accepted, both on Bunker's one account:
    /// the account key at m/44'/60'/0' (every address can be derived), or a
    /// single key at m/44'/60'/0'/0/i (that address only).
    pub fn from_hdkey(cbor_bytes: &[u8]) -> Result<Self, Error> {
        let v = cbor::decode(cbor_bytes)?;
        if v.get(2) == Some(&cbor::Value::Bool(true)) {
            return Err(Error::Malformed(
                "the code carries a private key; refusing to read it",
            ));
        }
        let key: [u8; 33] = v
            .get(3)
            .and_then(|k| k.bytes())
            .and_then(|b| b.try_into().ok())
            .ok_or(Error::Malformed("the pairing code has no public key"))?;
        let public = VerifyingKey::from_sec1_bytes(&key)
            .map_err(|_| Error::Malformed("the pairing code's public key is not a valid key"))?;
        let origin = v
            .get(6)
            .and_then(|o| o.untag(TAG_KEYPATH))
            .ok_or(Error::Malformed(
                "the pairing code does not say which account it is",
            ))?;
        let other =
            || Error::Unexpected("the pairing code is not for the account m/44'/60'/0'".into());
        let path: Vec<(u64, bool)> = match origin.get(1) {
            Some(cbor::Value::Array(a)) if a.len() == 6 || a.len() == 10 => a
                .chunks(2)
                .map(|p| match (&p[0], &p[1]) {
                    (cbor::Value::Uint(i), cbor::Value::Bool(h)) => Ok((*i, *h)),
                    _ => Err(Error::Malformed(
                        "the pairing code's account path is malformed",
                    )),
                })
                .collect::<Result<_, _>>()?,
            _ => return Err(other()),
        };
        if path[..3] != [(44, true), (60, true), (0, true)] {
            return Err(other());
        }
        let master_fingerprint = origin
            .get(2)
            .and_then(|f| f.uint())
            .and_then(|f| u32::try_from(f).ok())
            .ok_or(Error::Malformed(
                "the pairing code does not name its wallet",
            ))?;
        let name = match v.get(9) {
            Some(cbor::Value::Text(t)) => t.chars().filter(|c| !c.is_control()).take(32).collect(),
            _ => String::new(),
        };
        let key = if path.len() == 3 {
            let chain_code: [u8; 32] = v
                .get(4)
                .and_then(|k| k.bytes())
                .and_then(|b| b.try_into().ok())
                .ok_or(Error::Malformed("the pairing code has no chain code"))?;
            let parent = v
                .get(8)
                .and_then(|f| f.uint())
                .and_then(|f| u32::try_from(f).ok())
                .unwrap_or(0);
            Paired::Account(XPub::new(
                public,
                ExtendedKeyAttrs {
                    depth: 3,
                    parent_fingerprint: parent.to_be_bytes(),
                    child_number: ChildNumber(HARDENED),
                    chain_code,
                },
            ))
        } else {
            match (path[3], path[4]) {
                ((0, false), (i, false)) if i < HARDENED as u64 => Paired::Address {
                    index: i as u32,
                    address: address_of(&public),
                },
                _ => return Err(other()),
            }
        };
        Ok(Self {
            master_fingerprint,
            name,
            key,
            hdkey: cbor_bytes.to_vec(),
        })
    }

    /// The `crypto-hdkey` CBOR this account was read from.
    pub fn hdkey(&self) -> &[u8] {
        &self.hdkey
    }

    /// The one address index this pairing covers, when it is for a single
    /// address; `None` when every address can be derived.
    pub fn only_index(&self) -> Option<u32> {
        match self.key {
            Paired::Account(_) => None,
            Paired::Address { index, .. } => Some(index),
        }
    }

    /// Address of m/44'/60'/0'/0/index.
    pub fn address(&self, index: u32) -> Result<[u8; 20], Error> {
        if index >= HARDENED {
            return Err(Error::Invalid("address index is out of range"));
        }
        match &self.key {
            Paired::Address { index: i, address } if *i == index => Ok(*address),
            Paired::Address { .. } => Err(Error::Invalid("this pairing is for one address only")),
            Paired::Account(xpub) => {
                let fail = |_| Error::Invalid("the address could not be derived");
                let child = xpub
                    .derive_child(ChildNumber(0))
                    .map_err(fail)?
                    .derive_child(ChildNumber(index))
                    .map_err(fail)?;
                Ok(address_of(child.public_key()))
            }
        }
    }
}

/// EIP-55 mixed-case address with the 0x prefix.
pub fn checksum_address(addr: &[u8; 20]) -> String {
    let lower: String = addr.iter().map(|b| format!("{b:02x}")).collect();
    let hash = keccak256(lower.as_bytes());
    let mut out = String::from("0x");
    for (i, c) in lower.chars().enumerate() {
        let nibble = (hash[i / 2] >> (if i % 2 == 0 { 4 } else { 0 })) & 0xf;
        out.push(if nibble >= 8 {
            c.to_ascii_uppercase()
        } else {
            c
        });
    }
    out
}

// ---- asking ---------------------------------------------------------------------

/// A legacy (EIP-155) transaction, the kind every BNB Smart Chain node takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tx {
    pub chain_id: u64,
    pub nonce: u64,
    pub gas_price: u128,
    pub gas_limit: u64,
    pub to: [u8; 20],
    pub value: u128,
    pub data: Vec<u8>,
}

impl Tx {
    fn fields(&self) -> Vec<Vec<u8>> {
        vec![
            rlp::uint(&self.nonce.to_be_bytes()),
            rlp::uint(&self.gas_price.to_be_bytes()),
            rlp::uint(&self.gas_limit.to_be_bytes()),
            rlp::bytes(&self.to),
            rlp::uint(&self.value.to_be_bytes()),
            rlp::bytes(&self.data),
        ]
    }
    /// What is signed: the six fields, then chain id, 0, 0.
    pub fn unsigned(&self) -> Vec<u8> {
        let mut f = self.fields();
        f.extend([
            rlp::uint(&self.chain_id.to_be_bytes()),
            rlp::uint(&[]),
            rlp::uint(&[]),
        ]);
        rlp::list(&f)
    }
}

/// One request to the phone, and what is needed to check its answer.
#[derive(Clone, Debug)]
pub struct SignRequest {
    pub id: [u8; 16],
    pub tx: Tx,
    pub from: [u8; 20],
    pub index: u32,
    /// CBOR of the `eth-sign-request`.
    pub cbor: Vec<u8>,
}

/// A transaction ready for `eth_sendRawTransaction`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    pub raw: Vec<u8>,
    pub hash: [u8; 32],
}

impl SignRequest {
    /// `id` must be 16 fresh random bytes: it ties the phone's answer to this
    /// request. `origin` is a short name for who asks; Bunker never shows it.
    pub fn new(
        account: &Account,
        index: u32,
        tx: Tx,
        id: [u8; 16],
        origin: &str,
    ) -> Result<Self, Error> {
        if !CHAINS.contains(&tx.chain_id) {
            return Err(Error::Invalid(
                "Bunker signs for BNB Smart Chain (56) and its testnet (97) only",
            ));
        }
        let from = account.address(index)?;
        let mut w = cbor::Writer::default();
        w.map(7);
        w.uint(1).tag(TAG_UUID).bytes(&id);
        w.uint(2).bytes(&tx.unsigned());
        w.uint(3).uint(1); // data type: legacy transaction
        w.uint(4).uint(tx.chain_id);
        w.uint(5).tag(TAG_KEYPATH).map(3);
        w.uint(1).array(10);
        for (i, hardened) in [
            (44, true),
            (60, true),
            (0, true),
            (0, false),
            (index as u64, false),
        ] {
            w.uint(i).bool(hardened);
        }
        w.uint(2).uint(account.master_fingerprint as u64);
        w.uint(3).uint(5);
        w.uint(6).bytes(&from);
        w.uint(7).text(origin);
        Ok(Self {
            id,
            tx,
            from,
            index,
            cbor: w.0,
        })
    }

    /// Check the CBOR of the phone's `eth-signature` and build the signed
    /// transaction. Refused unless it answers this request (same id) and is a
    /// low-s EIP-155 signature of this transaction by the paired address.
    pub fn finish(&self, signature_cbor: &[u8]) -> Result<Signed, Error> {
        let v = cbor::decode(signature_cbor)?;
        let id = v
            .get(1)
            .and_then(|t| t.untag(TAG_UUID))
            .and_then(|b| b.bytes());
        if id != Some(&self.id[..]) {
            return Err(Error::BadSignature(
                "this signature answers a different request",
            ));
        }
        let sig: &[u8; 65] = v
            .get(2)
            .and_then(|s| s.bytes())
            .and_then(|b| b.try_into().ok())
            .ok_or(Error::Malformed("the signature is not 65 bytes"))?;
        // Signers differ in how they write v: EIP-155 (35 + 2*chain + parity,
        // what Bunker and Keystone send), bare parity, or 27/28. All three
        // name the same parity bit; the recovery below is the real check, and
        // the transaction is always assembled with the EIP-155 form.
        let base = 35 + 2 * self.tx.chain_id;
        let parity = match sig[64] as u64 {
            v @ (0 | 1) => v,
            v @ (27 | 28) => v - 27,
            v if v == base || v == base + 1 => v - base,
            _ => {
                return Err(Error::BadSignature(
                    "the signature is for another chain or is not an EIP-155 signature",
                ))
            }
        };
        let signature = Signature::from_slice(&sig[..64])
            .map_err(|_| Error::BadSignature("the signature is not a valid signature"))?;
        if signature.normalize_s() != signature {
            return Err(Error::BadSignature(
                "the signature is not in its canonical (low-s) form",
            ));
        }
        let hash = keccak256(&self.tx.unsigned());
        let recid = RecoveryId::from_byte(parity as u8).ok_or(Error::BadSignature(
            "the signature's recovery id is invalid",
        ))?;
        let signer = VerifyingKey::recover_from_prehash(&hash, &signature, recid)
            .map_err(|_| Error::BadSignature("the signature does not verify"))?;
        if address_of(&signer) != self.from {
            return Err(Error::BadSignature(
                "the signature is not from the paired address",
            ));
        }
        let mut f = self.tx.fields();
        f.extend([
            rlp::uint(&(base + parity).to_be_bytes()),
            rlp::uint(&sig[..32]),
            rlp::uint(&sig[32..64]),
        ]);
        let raw = rlp::list(&f);
        Ok(Signed {
            hash: keccak256(&raw),
            raw,
        })
    }
}
