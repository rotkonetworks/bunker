//! Unsigned BSC transactions: legacy EIP-155 and EIP-1559 (type 0x02),
//! decoded from the exact bytes that will be hashed and signed.

use crate::error::{BunkerError, Result};
use crate::keys::keccak256;
use crate::rlp::{self, Item};
use crate::uint::U256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxKind {
    /// EIP-155 legacy transaction: rlp([nonce, gasPrice, gas, to, value, data, chainId, 0, 0]).
    Legacy,
    /// EIP-1559: 0x02 || rlp([chainId, nonce, maxPriorityFee, maxFee, gas, to, value, data, accessList]).
    Eip1559,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tx {
    pub kind: TxKind,
    pub chain_id: u64,
    pub nonce: u64,
    pub gas_limit: u64,
    /// gasPrice (legacy) or maxFeePerGas (EIP-1559).
    pub fee_per_gas: U256,
    pub max_priority_fee: Option<U256>,
    pub to: Option<[u8; 20]>,
    pub value: U256,
    pub data: Vec<u8>,
    /// keccak256 of the signed payload.
    pub signing_hash: [u8; 32],
}

fn to_field(item: &Item) -> Result<Option<[u8; 20]>> {
    let b = item.as_bytes()?;
    match b.len() {
        0 => Ok(None),
        20 => {
            let mut a = [0u8; 20];
            a.copy_from_slice(b);
            Ok(Some(a))
        }
        _ => Err(BunkerError::malformed(
            "Transaction recipient is not a 20-byte address.",
        )),
    }
}

/// Decode a legacy (EIP-155) unsigned transaction.
pub fn parse_legacy(bytes: &[u8]) -> Result<Tx> {
    if bytes.first().is_some_and(|&b| b < 0xc0) {
        return Err(BunkerError::malformed(
            "The request says legacy transaction but the payload is a typed transaction.",
        ));
    }
    let root = rlp::decode(bytes)?;
    let f = root.as_list()?;
    if f.len() != 9 {
        return Err(BunkerError::malformed(
            "Legacy transaction must have 9 fields (EIP-155 with chain id); pre-EIP-155 transactions are refused.",
        ));
    }
    if f[7].as_bytes()? != [] as [u8; 0] || f[8].as_bytes()? != [] as [u8; 0] {
        return Err(BunkerError::malformed(
            "Legacy transaction is not an unsigned EIP-155 transaction (r and s must be empty).",
        ));
    }
    Ok(Tx {
        kind: TxKind::Legacy,
        nonce: f[0].as_u64()?,
        fee_per_gas: f[1].as_u256()?,
        max_priority_fee: None,
        gas_limit: f[2].as_u64()?,
        to: to_field(&f[3])?,
        value: f[4].as_u256()?,
        data: f[5].as_bytes()?.to_vec(),
        chain_id: f[6].as_u64()?,
        signing_hash: keccak256(bytes),
    })
}

/// Decode an EIP-1559 unsigned transaction (with its 0x02 prefix).
pub fn parse_typed(bytes: &[u8]) -> Result<Tx> {
    match bytes.first() {
        Some(0x02) => {}
        Some(&t) if t < 0x80 => {
            return Err(BunkerError::cannot_display(format!(
                "Transaction type 0x{t:02x} is not supported; only EIP-1559 (0x02) typed transactions are."
            )))
        }
        _ => {
            return Err(BunkerError::malformed(
                "The request says typed transaction but the payload is not one.",
            ))
        }
    }
    let root = rlp::decode(&bytes[1..])?;
    let f = root.as_list()?;
    if f.len() != 9 {
        return Err(BunkerError::malformed(
            "EIP-1559 transaction must have 9 fields.",
        ));
    }
    if !f[8].as_list()?.is_empty() {
        return Err(BunkerError::cannot_display(
            "The transaction carries an access list, which Bunker cannot show.",
        ));
    }
    let max_priority_fee = f[2].as_u256()?;
    let max_fee = f[3].as_u256()?;
    if max_priority_fee.to_be_bytes() > max_fee.to_be_bytes() {
        return Err(BunkerError::malformed(
            "Priority fee is higher than the maximum fee.",
        ));
    }
    Ok(Tx {
        kind: TxKind::Eip1559,
        chain_id: f[0].as_u64()?,
        nonce: f[1].as_u64()?,
        max_priority_fee: Some(max_priority_fee),
        fee_per_gas: max_fee,
        gas_limit: f[4].as_u64()?,
        to: to_field(&f[5])?,
        value: f[6].as_u256()?,
        data: f[7].as_bytes()?.to_vec(),
        signing_hash: keccak256(bytes),
    })
}

impl Tx {
    /// The most this transaction can cost in fees, in wei.
    pub fn max_fee_wei(&self) -> Result<U256> {
        U256::from_u64(self.gas_limit)
            .checked_mul(&self.fee_per_gas)
            .ok_or_else(|| BunkerError::malformed("Network fee overflows."))
    }
}

/// Make sure the transaction is for a chain Bunker signs for: 56 or 97
/// (which of the two is the caller's check, against the Testnet setting).
pub fn check_chain(tx: &Tx) -> Result<()> {
    if !crate::request::is_supported_chain(tx.chain_id) {
        return Err(BunkerError::wrong_chain(format!(
            "The transaction is for chain {} but Bunker signs only for chain {} (BNB Smart Chain) and chain {} \
             (BNB Smart Chain Testnet, with Testnet on).",
            tx.chain_id,
            crate::request::MAINNET,
            crate::request::TESTNET
        )));
    }
    Ok(())
}
