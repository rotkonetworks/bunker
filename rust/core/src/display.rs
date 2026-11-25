//! Turning a decoded call into something a person can check.
//!
//! The review is generic: a title plus labelled fields. Calldata goes through
//! a list of handlers: the first one that recognises (chain, contract,
//! selector) renders the fields; if none does, the transaction is refused.
//! The built-in ERC-20 handler is the first; the ERC-7730 descriptor handler
//! ([`crate::erc7730`]) comes next.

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
    /// Arguments the fields do not show, by ABI name with a raw value. Every
    /// argument of the call is in `fields` or here.
    pub details: Vec<ReviewField>,
    pub warnings: Vec<String>,
}

/// A contract call as seen by display handlers.
pub struct Call<'a> {
    pub chain_id: u64,
    /// The signing account (ERC-7730 `@.from`).
    pub from: [u8; 20],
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
pub static HANDLERS: &[&dyn CallHandler] = &[&Erc20Handler, &crate::erc7730::Erc7730Handler];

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

/// BEP-20 tokens on BSC mainnet (chain 56). The first five: addresses and
/// decimals agree in Keystone firmware's token table
/// (src/ui/gui_chain/multi/web3/gui_eth.c) and PancakeSwap's extended token
/// list (tokens.pancakeswap.finance). The rest carry their source inline.
const BSC_TOKENS: &[([u8; 20], TokenInfo)] = &[
    (hex20("55d398326f99059ff775485246999027b3197955"), TokenInfo { symbol: "USDT", decimals: 18 }),
    (hex20("8ac76a51cc950d9822d68b83fe1ad97b32cd580d"), TokenInfo { symbol: "USDC", decimals: 18 }),
    (hex20("bb4cdb9cbd36b01bd1cbaebf2de08d9173bc095c"), TokenInfo { symbol: "WBNB", decimals: 18 }),
    (hex20("7130d2a12b9bcbfae4f2634d864a1ee1ce3ead9c"), TokenInfo { symbol: "BTCB", decimals: 18 }),
    (hex20("2170ed0880ac9a755fd29b2688956bd959f933f8"), TokenInfo { symbol: "ETH", decimals: 18 }),
    // Ondo Global Markets (Ondo Stocks) and USDon on BSC. Addresses: the BSC
    // section of https://docs.ondo.finance/addresses (USDon directly; the
    // stock tokens via its linked "Ondo GM Tokens" CSV, column "BSC Deployed
    // Address"), fetched 2026-11-25. Symbol and decimals: symbol() and
    // decimals() read from each contract on chain 56 the same day.
    (hex20("1f8955e640cbd9abc3c3bb408c9e2e1f5f20dfe6"), TokenInfo { symbol: "USDon", decimals: 18 }),
    (hex20("390a684ef9cade28a7ad0dfa61ab1eb3842618c4"), TokenInfo { symbol: "AAPLon", decimals: 18 }),
    (hex20("0b790abd6594918de1022233b7cc79badb84d92a"), TokenInfo { symbol: "ALBon", decimals: 18 }),
    (hex20("9f16e46c73b43bdb70861247d537bee4ea18f639"), TokenInfo { symbol: "AMDon", decimals: 18 }),
    (hex20("f8589b526fdd65f7f301c605a6e04f0f1b4b3620"), TokenInfo { symbol: "COINon", decimals: 18 }),
    (hex20("5a9d924fc336a5ec8cf3b1909aa660533b50b015"), TokenInfo { symbol: "ENLVon", decimals: 18 }),
    (hex20("091fc7778e6932d4009b087b191d1ee3bac5729a"), TokenInfo { symbol: "GOOGLon", decimals: 18 }),
    (hex20("6bfe75d1ad432050ea973c3a3dcd88f02e2444c3"), TokenInfo { symbol: "MSFTon", decimals: 18 }),
    (hex20("a9ee28c80f960b889dfbd1902055218cba016f75"), TokenInfo { symbol: "NVDAon", decimals: 18 }),
    (hex20("0cde6936d305d5b34667fc46425e852efd73559a"), TokenInfo { symbol: "QQQon", decimals: 18 }),
    (hex20("8b872732b07be325a8803cdb480d9d20b6f8d11b"), TokenInfo { symbol: "SLVon", decimals: 18 }),
    (hex20("6a708ead771238919d85930b5a0f10454e1c331a"), TokenInfo { symbol: "SPYon", decimals: 18 }),
    (hex20("2494b603319d4d9f9715c9f4496d9e0364b59d93"), TokenInfo { symbol: "TSLAon", decimals: 18 }),
    // xStocks (Backed) on BSC. Addresses: the issuer's public API,
    // https://api.xstocks.fi/api/v2/public/assets/<symbol>, deployment entry
    // with "network":"BinanceSmartChain","chainId":56, fetched 2026-11-25.
    // Symbol and decimals: symbol() and decimals() on chain 56 the same day.
    (hex20("9d275685dc284c8eb1c79f6aba7a63dc75ec890a"), TokenInfo { symbol: "AAPLx", decimals: 18 }),
    (hex20("c845b2894dbddd03858fd2d643b4ef725fe0849d"), TokenInfo { symbol: "NVDAx", decimals: 18 }),
    (hex20("8ad3c73f833d3f9a523ab01476625f269aeb7cf0"), TokenInfo { symbol: "TSLAx", decimals: 18 }),
];

pub(crate) const fn hex20(s: &str) -> [u8; 20] {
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

/// Shown first when the ERC-20 handler meets a contract that is not in the
/// token list: `approve(address,uint256)` and `transfer(address,uint256)` have
/// the same selectors on ERC-721 and other contracts.
pub const UNKNOWN_CONTRACT_WARNING: &str = "Unknown contract: this may not be a token (it could be an NFT approval or another contract). Only approve if you trust it.";

/// An amount that is unlimited in practice: at least 2^128 base units, or, for
/// a token with known decimals, at least 10^15 whole tokens
/// (10^(decimals + 15) base units).
pub fn near_unlimited(amount: &U256, decimals: Option<u8>) -> bool {
    let two_128 = U256([0, 0, 1, 0]);
    if amount.to_be_bytes() >= two_128.to_be_bytes() {
        return true;
    }
    let Some(d) = decimals else { return false };
    let mut limit = U256::from_u64(1);
    for _ in 0..u32::from(d) + 15 {
        match limit.checked_mul(&U256::from_u64(10)) {
            Some(l) => limit = l,
            None => return false,
        }
    }
    amount.to_be_bytes() >= limit.to_be_bytes()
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
        let info = token_info(call.chain_id, &call.to);
        if info.is_none() {
            warnings.push(UNKNOWN_CONTRACT_WARNING.to_string());
        }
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
                details: Vec::new(),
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
            } else if near_unlimited(amount, info.map(|t| t.decimals)) {
                warnings.push("Near-unlimited approval: the amount is far more than any real balance, so the spender can move all of this token from this address, now and later.".into());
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
                details: Vec::new(),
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
        let d = describe_call(&Call { chain_id: 56, from: [0; 20], to: usdt, value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.title, "Send token");
        assert_eq!(d.fields[2].value, "2.5 USDT");
        assert!(d.fields[0].value.starts_with("USDT 0x55d398326f99059fF775485246999027B3197955"));
        // Same contract on testnet is unknown.
        let d = describe_call(&Call { chain_id: 97, from: [0; 20], to: usdt, value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.fields[2].value, "2500000000000000000 (raw units of an unknown token)");
    }

    #[test]
    fn approve_unlimited() {
        let data = call_data(APPROVE, [0x22; 20], U256::MAX);
        let d = describe_call(&Call { chain_id: 56, from: [0; 20], to: [0x33; 20], value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.fields[2].value, "Unlimited");
        assert_eq!(d.warnings[0], UNKNOWN_CONTRACT_WARNING);
        assert!(d.warnings[1].starts_with("Unlimited"));
        assert_eq!(d.warnings.len(), 2);
        let mut half = [0u8; 32];
        half[0] = 0x80;
        let data = call_data(APPROVE, [0x22; 20], U256::from_be_slice(&half).unwrap());
        let d = describe_call(&Call { chain_id: 56, from: [0; 20], to: [0x33; 20], value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.fields[2].value, "Unlimited");
    }

    /// Reviewer PoC `nft`: ERC-721 `approve(address,uint256 tokenId)` and an
    /// ERC-20 `transfer` on a contract outside the token list.
    #[test]
    fn unknown_contract_is_warned() {
        let nft = [0x44; 20];
        for (sel, amount) in [(APPROVE, 0x123), (APPROVE, 0), (TRANSFER, 1_000_000)] {
            let data = call_data(sel, [0x66; 20], U256::from_u64(amount));
            let d = describe_call(&Call { chain_id: 56, from: [0; 20], to: nft, value: U256::ZERO, data: &data }).unwrap();
            assert_eq!(d.warnings[0], UNKNOWN_CONTRACT_WARNING, "{sel:?} {amount}");
        }
        // A listed token gets no such warning.
        let usdt = hex20("55d398326f99059ff775485246999027b3197955");
        let data = call_data(TRANSFER, [0x66; 20], U256::from_u64(1));
        let d = describe_call(&Call { chain_id: 56, from: [0; 20], to: usdt, value: U256::ZERO, data: &data }).unwrap();
        assert!(d.warnings.is_empty());
        // The same address on testnet is not in the list.
        let d = describe_call(&Call { chain_id: 97, from: [0; 20], to: usdt, value: U256::ZERO, data: &data }).unwrap();
        assert_eq!(d.warnings, [UNKNOWN_CONTRACT_WARNING]);
    }

    /// Reviewer PoC `approve`: 2^255 - 1 USDT used to show a 59-digit amount
    /// with only the ordinary approval note.
    #[test]
    fn near_unlimited_approvals_are_warned() {
        let usdt = hex20("55d398326f99059ff775485246999027b3197955");
        let approve = |amount: U256, to: [u8; 20]| {
            let data = call_data(APPROVE, [0x66; 20], amount);
            describe_call(&Call { chain_id: 56, from: [0; 20], to, value: U256::ZERO, data: &data }).unwrap()
        };
        let mut b = [0xffu8; 32];
        b[0] = 0x7f;
        let d = approve(U256::from_be_slice(&b).unwrap(), usdt);
        assert!(d.fields[2].value.ends_with(" USDT"));
        assert_eq!(d.warnings.len(), 1);
        assert!(d.warnings[0].starts_with("Near-unlimited approval"), "{:?}", d.warnings);
        // 10^33 base units = 10^15 USDT: near-unlimited. One less: ordinary.
        let q = U256::from_u64(1_000_000_000_000_000_000).checked_mul(&U256::from_u64(1_000_000_000_000_000)).unwrap();
        assert!(approve(q, usdt).warnings[0].starts_with("Near-unlimited"));
        let below = U256([q.0[0] - 1, q.0[1], q.0[2], q.0[3]]);
        assert!(approve(below, usdt).warnings[0].starts_with("The spender will be able"));
        // Unknown token: only the 2^128 rule applies.
        let two_128 = U256([0, 0, 1, 0]);
        let d = approve(two_128, [0x44; 20]);
        assert_eq!(d.warnings[0], UNKNOWN_CONTRACT_WARNING);
        assert!(d.warnings[1].starts_with("Near-unlimited"));
        assert!(approve(q, [0x44; 20]).warnings[1].starts_with("The spender will be able"));
        assert!(near_unlimited(&two_128, None));
        assert!(!near_unlimited(&U256([u64::MAX, u64::MAX, 0, 0]), None));
        assert!(!near_unlimited(&U256([u64::MAX, u64::MAX, 0, 0]), Some(255)));
    }

    #[test]
    fn strict_erc20() {
        let mut data = call_data(TRANSFER, [0x11; 20], U256::from_u64(1));
        data.push(0);
        assert!(describe_call(&Call { chain_id: 56, from: [0; 20], to: [1; 20], value: U256::ZERO, data: &data }).is_err());
        let mut data = call_data(TRANSFER, [0x11; 20], U256::from_u64(1));
        data[4] = 1; // high address byte
        assert!(describe_call(&Call { chain_id: 56, from: [0; 20], to: [1; 20], value: U256::ZERO, data: &data }).is_err());
        let data = [0xde, 0xad, 0xbe, 0xef, 0];
        let e = describe_call(&Call { chain_id: 56, from: [0; 20], to: [1; 20], value: U256::ZERO, data: &data }).unwrap_err();
        assert!(matches!(e, BignerError::CannotDisplay { .. }));
    }

    #[test]
    fn token_table_has_no_duplicates() {
        for (i, (a, t)) in BSC_TOKENS.iter().enumerate() {
            assert!(BSC_TOKENS[i + 1..].iter().all(|(b, u)| b != a && u.symbol != t.symbol), "{}", t.symbol);
        }
        let msft = hex20("6bfe75d1ad432050ea973c3a3dcd88f02e2444c3");
        assert_eq!(token_info(56, &msft), Some(TokenInfo { symbol: "MSFTon", decimals: 18 }));
        assert_eq!(token_info(97, &msft), None);
    }
}
