//! Turning a decoded call into something a person can check.
//!
//! The review is generic: a title plus labelled fields. Calldata goes through
//! a list of handlers: the first one that recognises (chain, contract,
//! selector) renders the fields; if none does, the transaction is refused.
//! The built-in ERC-20 handler is the first; descriptor-driven handlers (such
//! as ERC-7730) can be appended to [`HANDLERS`] without changing callers.

use crate::abi::{self, AbiType, AbiValue};
use crate::error::{BignerError, Result};
use crate::keys::checksum_address;
use crate::uint::U256;

/// How the app should render a field's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FieldKind {
    /// An EIP-55 address; the app should show it in full, perhaps chunked.
    Address,
    /// An amount of the native coin, e.g. "1.5 BNB".
    Amount,
    /// An amount of a token, e.g. "100 USDT" or a raw integer with a note.
    TokenAmount,
    /// Anything else, shown verbatim.
    Raw,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReviewField {
    pub label: String,
    pub value: String,
    pub kind: FieldKind,
}

impl ReviewField {
    pub fn new(label: &str, value: impl Into<String>, kind: FieldKind) -> Self {
        Self { label: label.into(), value: value.into(), kind }
    }
}

/// What a handler produces for one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallDisplay {
    pub title: String,
    pub fields: Vec<ReviewField>,
    pub warnings: Vec<String>,
}

/// A contract call as seen by display handlers.
pub struct Call<'a> {
    pub chain_id: u64,
    pub to: [u8; 20],
    pub value: U256,
    /// Full calldata, selector included (at least 4 bytes).
    pub data: &'a [u8],
}

impl Call<'_> {
    pub fn selector(&self) -> [u8; 4] {
        [self.data[0], self.data[1], self.data[2], self.data[3]]
    }
    pub fn args(&self) -> &[u8] {
        &self.data[4..]
    }
}

pub trait CallHandler: Sync {
    /// Whether this handler knows how to show `selector` on `to` on `chain_id`.
    fn matches(&self, chain_id: u64, to: &[u8; 20], selector: [u8; 4]) -> bool;
    /// Decode and render. Called only when [`CallHandler::matches`] is true.
    /// An error here refuses the transaction; it does not fall through.
    fn render(&self, call: &Call) -> Result<CallDisplay>;
}

/// Handlers in priority order.
pub static HANDLERS: &[&dyn CallHandler] = &[&Erc20Handler];

pub fn describe_call(call: &Call) -> Result<CallDisplay> {
    if call.data.len() < 4 {
        return Err(BignerError::cannot_display(
            "This is a contract call Bigner cannot show (calldata shorter than a selector).",
        ));
    }
    let sel = call.selector();
    for h in HANDLERS {
        if h.matches(call.chain_id, &call.to, sel) {
            return h.render(call);
        }
    }
    Err(BignerError::cannot_display(format!(
        "This is a contract call Bigner cannot show (function 0x{}). It was not signed.",
        sel.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )))
}

// ---- token metadata ---------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenInfo {
    pub symbol: &'static str,
    pub decimals: u8,
}

/// BEP-20 tokens on BSC mainnet (chain 56). Addresses and decimals agree in
/// Keystone firmware's token table (src/ui/gui_chain/multi/web3/gui_eth.c)
/// and PancakeSwap's extended token list (tokens.pancakeswap.finance).
const BSC_TOKENS: &[([u8; 20], TokenInfo)] = &[
    (hex20("55d398326f99059ff775485246999027b3197955"), TokenInfo { symbol: "USDT", decimals: 18 }),
    (hex20("8ac76a51cc950d9822d68b83fe1ad97b32cd580d"), TokenInfo { symbol: "USDC", decimals: 18 }),
    (hex20("bb4cdb9cbd36b01bd1cbaebf2de08d9173bc095c"), TokenInfo { symbol: "WBNB", decimals: 18 }),
    (hex20("7130d2a12b9bcbfae4f2634d864a1ee1ce3ead9c"), TokenInfo { symbol: "BTCB", decimals: 18 }),
    (hex20("2170ed0880ac9a755fd29b2688956bd959f933f8"), TokenInfo { symbol: "ETH", decimals: 18 }),
];

const fn hex20(s: &str) -> [u8; 20] {
    const fn nib(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            _ => panic!("bad hex"),
        }
    }
    let b = s.as_bytes();
    let mut out = [0u8; 20];
    let mut i = 0;
    while i < 20 {
        out[i] = (nib(b[2 * i]) << 4) | nib(b[2 * i + 1]);
        i += 1;
    }
    out
}

/// The single place token symbol/decimals come from.
pub fn token_info(chain_id: u64, contract: &[u8; 20]) -> Option<TokenInfo> {
    if chain_id != 56 {
        return None;
    }
    BSC_TOKENS.iter().find(|(a, _)| a == contract).map(|(_, t)| *t)
}

fn token_amount(chain_id: u64, contract: &[u8; 20], amount: &U256) -> String {
    match token_info(chain_id, contract) {
        Some(t) => format!("{} {}", amount.format_units(t.decimals), t.symbol),
        None => format!("{} (raw units of an unknown token)", amount.to_dec_string()),
    }
}

fn token_label(chain_id: u64, contract: &[u8; 20]) -> String {
    match token_info(chain_id, contract) {
        Some(t) => format!("{} {}", t.symbol, checksum_address(contract)),
        None => format!("Unknown token {}", checksum_address(contract)),
    }
}

// ---- built-in ERC-20 handler ----------------------------------------------------

const TRANSFER: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];
const APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];

pub struct Erc20Handler;

impl CallHandler for Erc20Handler {
    fn matches(&self, _chain_id: u64, _to: &[u8; 20], selector: [u8; 4]) -> bool {
        selector == TRANSFER || selector == APPROVE
    }

    fn render(&self, call: &Call) -> Result<CallDisplay> {
        let args = abi::decode(&[AbiType::Address, AbiType::Uint(256)], call.args())?;
        let (AbiValue::Address(who), AbiValue::Uint(amount)) = (&args[0], &args[1]) else {
            return Err(BignerError::internal("ABI decode returned unexpected types."));
        };
        let mut warnings = Vec::new();
        let token_field = ReviewField::new("Token", token_label(call.chain_id, &call.to), FieldKind::Raw);
        if call.selector() == TRANSFER {
            if *who == call.to {
                warnings.push("The recipient is the token contract itself; tokens sent there are usually lost.".into());
            }
            Ok(CallDisplay {
                title: "Send token".into(),
                fields: vec![
                    token_field,
                    ReviewField::new("To", checksum_address(who), FieldKind::Address),
                    ReviewField::new("Amount", token_amount(call.chain_id, &call.to, amount), FieldKind::TokenAmount),
                ],
                warnings,
            })
        } else {
            let unlimited = amount.top_bit();
            let allowance = if unlimited {
                "Unlimited".to_string()
            } else {
                token_amount(call.chain_id, &call.to, amount)
            };
            if unlimited {
                warnings.push("Unlimited approval: the spender can move all of this token from this address, now and later.".into());
            } else if !amount.is_zero() {
                warnings.push("The spender will be able to move this amount of the token from this address.".into());
            }
            Ok(CallDisplay {
                title: if amount.is_zero() { "Revoke token approval" } else { "Approve token spending" }.into(),
                fields: vec![
                    token_field,
                    ReviewField::new("Spender", checksum_address(who), FieldKind::Address),
                    ReviewField::new("Allowance", allowance, FieldKind::TokenAmount),
                ],
                warnings,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call_data(sel: [u8; 4], who: [u8; 20], amount: U256) -> Vec<u8> {
        let mut d = sel.to_vec();
        d.extend(abi::encode(&[AbiValue::Address(who), AbiValue::Uint(amount)]));
        d
    }

    #[test]
    fn transfer_known_token() {
        let usdt = hex20("55d398326f99059ff775485246999027b3197955");
        let data = call_data(TRANSFER, [0x11; 20], U256::from_u64(2_500_000_000_000_000_000));
        let d = describe_call(&Call { chain_id: 56, to: usdt, value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.title, "Send token");
        assert_eq!(d.fields[2].value, "2.5 USDT");
        assert!(d.fields[0].value.starts_with("USDT 0x55d398326f99059fF775485246999027B3197955"));
        // Same contract on testnet is unknown.
        let d = describe_call(&Call { chain_id: 97, to: usdt, value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.fields[2].value, "2500000000000000000 (raw units of an unknown token)");
    }

    #[test]
    fn approve_unlimited() {
        let data = call_data(APPROVE, [0x22; 20], U256::MAX);
        let d = describe_call(&Call { chain_id: 56, to: [0x33; 20], value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.fields[2].value, "Unlimited");
        assert!(d.warnings[0].starts_with("Unlimited"));
        let mut half = [0u8; 32];
        half[0] = 0x80;
        let data = call_data(APPROVE, [0x22; 20], U256::from_be_slice(&half).unwrap());
        let d = describe_call(&Call { chain_id: 56, to: [0x33; 20], value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.fields[2].value, "Unlimited");
    }

    #[test]
    fn strict_erc20() {
        let mut data = call_data(TRANSFER, [0x11; 20], U256::from_u64(1));
        data.push(0);
        assert!(describe_call(&Call { chain_id: 56, to: [1; 20], value: U256::ZERO, data: &data }).is_err());
        let mut data = call_data(TRANSFER, [0x11; 20], U256::from_u64(1));
        data[4] = 1; // high address byte
        assert!(describe_call(&Call { chain_id: 56, to: [1; 20], value: U256::ZERO, data: &data }).is_err());
        let data = [0xde, 0xad, 0xbe, 0xef, 0];
        let e = describe_call(&Call { chain_id: 56, to: [1; 20], value: U256::ZERO, data: &data }).unwrap_err();
        assert!(matches!(e, BignerError::CannotDisplay { .. }));
    }
}
