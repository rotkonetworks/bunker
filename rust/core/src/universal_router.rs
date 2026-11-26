//! PancakeSwap Universal Router `execute(bytes commands, bytes[] inputs[,
//! uint256 deadline])`: a native handler, since ERC-7730 cannot describe a
//! command stream.
//!
//! Each command byte is a 1-bit allow-revert flag (0x80) and a 7-bit command
//! (PancakeSwap's "Perform a swap" guide,
//! https://developer.pancakeswap.finance/contracts/infinity/guides/perform-a-swap).
//! That guide names the commands and documents each input struct, but gives
//! byte values only for PERMIT2_PERMIT (0x0a) and V3_SWAP_EXACT_IN (0x00). The
//! other values are those of Uniswap's published table
//! (https://developers.uniswap.org/docs/protocols/universal-router/concepts/commands),
//! of which PancakeSwap's router is a fork. Each byte is accepted only on a
//! deployment where real chain-56 `execute` calls with it decode strictly as
//! the documented struct and show the documented effect ([`Command::evidence`]).
//! The chain-97 (BSC Testnet) deployments accept the commands of their
//! chain-56 counterparts ([`TESTNET_DEPLOYMENTS`]).
//! Every other command, including INFI_SWAP and the stable-swap,
//! position-manager, batch-permit and sub-plan commands, refuses the
//! transaction.
//!
//! Every input is decoded strictly (canonical ABI, no trailing bytes), and
//! every argument appears on the review, as a field or in the details.

use crate::abi::{self, AbiType, AbiValue};
use crate::display::{
    hex20, near_unlimited, Call, CallDisplay, CallHandler, FieldKind, ReviewField,
};
use crate::erc7730::{detail_value, format_date_of, reason, route_text};
use crate::error::{BunkerError, Result};
use crate::keys::checksum_address;
use crate::uint::U256;

/// Universal Router deployments on chain 56, from
/// https://developer.pancakeswap.finance/contracts/universal-router/addresses
/// (fetched 2026-11-26; BSC rows of "PancakeSwap Infinity Universal Router
/// Addresses" and "PancakeSwap v3 Universal Router Addresses"). Both have code
/// on chain 56 (eth_getCode, 2026-11-26).
///
/// With the commands accepted on each: on the v3 Universal Router only those
/// seen in its own chain-56 transactions.
pub const DEPLOYMENTS: &[([u8; 20], &str, &[Command])] = &[
    (
        hex20("d9c500dff816a1da21a48a732d3498bf09dc9aeb"),
        "PancakeSwap Infinity Universal Router",
        &Command::ALL,
    ),
    (
        hex20("1a0a18ac4becddbd6389559687d1a73d8927e416"),
        "PancakeSwap v3 Universal Router",
        &[
            Command::V3SwapExactIn,
            Command::V2SwapExactIn,
            Command::Permit2Permit,
            Command::WrapEth,
            Command::UnwrapWeth,
        ],
    ),
];

/// Universal Router deployments on chain 97 (BSC Testnet), from the same page
/// (fetched 2026-11-27; "BSC testnet" rows of both tables). Both have code on
/// chain 97 (eth_getCode, 2026-11-27), and each one's bytecode is the same
/// length as its chain-56 counterpart's and differs from it only in
/// immutable addresses (WBNB, the factories, position managers), so each
/// accepts the same commands as its chain-56 counterpart.
pub const TESTNET_DEPLOYMENTS: &[([u8; 20], &str, &[Command])] = &[
    (
        hex20("87fd5305e6a40f378da124864b2d479c2028bd86"),
        "PancakeSwap Infinity Universal Router",
        DEPLOYMENTS[0].2,
    ),
    (
        hex20("9a082015c919ad0e47861e5db9a1c7070e81a2c7"),
        "PancakeSwap v3 Universal Router",
        DEPLOYMENTS[1].2,
    ),
];

/// The deployments on `chain_id`: [`DEPLOYMENTS`] on 56,
/// [`TESTNET_DEPLOYMENTS`] on 97, none elsewhere.
pub fn deployments(chain_id: u64) -> &'static [([u8; 20], &'static str, &'static [Command])] {
    match chain_id {
        crate::request::MAINNET => DEPLOYMENTS,
        crate::request::TESTNET => TESTNET_DEPLOYMENTS,
        _ => &[],
    }
}

/// `execute(bytes,bytes[],uint256)`.
pub const EXECUTE_DEADLINE: [u8; 4] = [0x35, 0x93, 0x56, 0x4c];
/// `execute(bytes,bytes[])`.
pub const EXECUTE: [u8; 4] = [0x24, 0x85, 0x6b, 0xc3];

/// Most commands in one transaction.
pub const MAX_COMMANDS: usize = 8;

const FLAG_ALLOW_REVERT: u8 = 0x80;
const COMMAND_MASK: u8 = 0x7f;

/// Recipient placeholders the router replaces: 0x...01 is the caller (this
/// account), 0x...02 the router itself. Confirmed on chain 56: a V3 swap to
/// 0x...01 paid tx.from and a V2 swap to 0x...02 paid the router (tx
/// 0x50c50845...); WRAP_ETH to 0x...02 deposited for the router (tx
/// 0x3d5b6b3e...); UNWRAP_WETH to 0x...01 raised the sender's BNB balance by
/// at least amountMin net of gas (tx 0xf3db6cce..., balances at blocks N-1
/// and N).
const MSG_SENDER: [u8; 20] = hex20("0000000000000000000000000000000000000001");
const ADDRESS_THIS: [u8; 20] = hex20("0000000000000000000000000000000000000002");

/// Amount placeholder for "the router's whole balance" (2^255), in swaps paid
/// by the router and in WRAP_ETH. Confirmed from tx 0x50c50845...: a V3 swap
/// with this amount paid exactly what the previous step left in the router.
fn contract_balance() -> U256 {
    U256([0, 0, 0, 1 << 63])
}

/// Token address 0 in SWEEP, TRANSFER and PAY_PORTION is BNB. Confirmed on
/// chain 56: a TRANSFER of token 0 and 10^14 raised the recipient's BNB
/// balance by exactly 10^14 (tx 0x514ec1c5..., balances at blocks N-1 and N).
const NATIVE: [u8; 20] = [0; 20];

/// Largest PAY_PORTION share, in basis points (100%).
const MAX_BIPS: u64 = 10_000;

/// Largest uint160 (Permit2's "unlimited" amount).
fn max_u160() -> U256 {
    U256([u64::MAX, u64::MAX, u64::from(u32::MAX), 0])
}

fn refuse(m: impl std::fmt::Display) -> BunkerError {
    BunkerError::cannot_display(format!(
        "Bunker cannot show this Universal Router call: {m}. It was not signed."
    ))
}

pub struct UniversalRouterHandler;

fn deployment(chain_id: u64, to: &[u8; 20]) -> Option<(&'static str, &'static [Command])> {
    deployments(chain_id)
        .iter()
        .find(|(a, _, _)| a == to)
        .map(|(_, n, c)| (*n, *c))
}

impl CallHandler for UniversalRouterHandler {
    fn matches(&self, chain_id: u64, to: &[u8; 20], selector: [u8; 4]) -> bool {
        deployment(chain_id, to).is_some() && (selector == EXECUTE || selector == EXECUTE_DEADLINE)
    }

    fn render(&self, call: &Call) -> Result<CallDisplay> {
        Ok(render_covered(call)?.0)
    }
}

/// One command: its byte value, name, and input parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    V3SwapExactIn,
    V3SwapExactOut,
    Permit2TransferFrom,
    Sweep,
    Transfer,
    PayPortion,
    V2SwapExactIn,
    V2SwapExactOut,
    Permit2Permit,
    WrapEth,
    UnwrapWeth,
}

impl Command {
    pub const ALL: [Command; 11] = [
        Command::V3SwapExactIn,
        Command::V3SwapExactOut,
        Command::Permit2TransferFrom,
        Command::Sweep,
        Command::Transfer,
        Command::PayPortion,
        Command::V2SwapExactIn,
        Command::V2SwapExactOut,
        Command::Permit2Permit,
        Command::WrapEth,
        Command::UnwrapWeth,
    ];

    pub fn byte(self) -> u8 {
        match self {
            Command::V3SwapExactIn => 0x00,
            Command::V3SwapExactOut => 0x01,
            Command::Permit2TransferFrom => 0x02,
            Command::Sweep => 0x04,
            Command::Transfer => 0x05,
            Command::PayPortion => 0x06,
            Command::V2SwapExactIn => 0x08,
            Command::V2SwapExactOut => 0x09,
            Command::Permit2Permit => 0x0a,
            Command::WrapEth => 0x0b,
            Command::UnwrapWeth => 0x0c,
        }
    }

    pub fn from_byte(b: u8) -> Option<Command> {
        Command::ALL.into_iter().find(|c| c.byte() == b)
    }

    /// PancakeSwap's name for the command.
    pub fn name(self) -> &'static str {
        match self {
            Command::V3SwapExactIn => "V3_SWAP_EXACT_IN",
            Command::V3SwapExactOut => "V3_SWAP_EXACT_OUT",
            Command::Permit2TransferFrom => "PERMIT2_TRANSFER_FROM",
            Command::Sweep => "SWEEP",
            Command::Transfer => "TRANSFER",
            Command::PayPortion => "PAY_PORTION",
            Command::V2SwapExactIn => "V2_SWAP_EXACT_IN",
            Command::V2SwapExactOut => "V2_SWAP_EXACT_OUT",
            Command::Permit2Permit => "PERMIT2_PERMIT",
            Command::WrapEth => "WRAP_ETH",
            Command::UnwrapWeth => "UNWRAP_WETH",
        }
    }

    /// The input struct, as the guide documents it: (name, type).
    pub fn params(self) -> Vec<(&'static str, AbiType)> {
        use AbiType::*;
        let addr = || Address;
        let u256 = || Uint(256);
        match self {
            Command::V3SwapExactIn => {
                vec![
                    ("recipient", addr()),
                    ("amountIn", u256()),
                    ("amountOutMin", u256()),
                    ("path", Bytes),
                    ("payerIsUser", Bool),
                ]
            }
            Command::V3SwapExactOut => {
                vec![
                    ("recipient", addr()),
                    ("amountOut", u256()),
                    ("amountInMax", u256()),
                    ("path", Bytes),
                    ("payerIsUser", Bool),
                ]
            }
            Command::V2SwapExactIn => vec![
                ("recipient", addr()),
                ("amountIn", u256()),
                ("amountOutMin", u256()),
                ("path", Array(Box::new(Address))),
                ("payerIsUser", Bool),
            ],
            Command::V2SwapExactOut => vec![
                ("recipient", addr()),
                ("amountOut", u256()),
                ("amountInMax", u256()),
                ("path", Array(Box::new(Address))),
                ("payerIsUser", Bool),
            ],
            Command::Permit2TransferFrom => vec![
                ("token", addr()),
                ("recipient", addr()),
                ("amount", Uint(160)),
            ],
            Command::Sweep => vec![
                ("token", addr()),
                ("recipient", addr()),
                ("amountMin", Uint(160)),
            ],
            Command::Transfer => vec![("token", addr()), ("recipient", addr()), ("value", u256())],
            Command::PayPortion => vec![("token", addr()), ("recipient", addr()), ("bips", u256())],
            Command::Permit2Permit => vec![
                (
                    "permitSingle",
                    Tuple(vec![
                        Tuple(vec![Address, Uint(160), Uint(48), Uint(48)]),
                        Address,
                        Uint(256),
                    ]),
                ),
                ("signature", Bytes),
            ],
            Command::WrapEth => vec![("recipient", addr()), ("amount", u256())],
            Command::UnwrapWeth => vec![("recipient", addr()), ("amountMin", u256())],
        }
    }

    /// The chain-56 transaction that shows this command's effect (receipt
    /// logs or balances), on the Infinity Universal Router.
    pub fn evidence(self) -> &'static str {
        match self {
            Command::V3SwapExactIn => {
                "0x50c508459c7df1d209be56c1fa2d0753723f7856bb184911ba576380532d3219"
            }
            Command::V3SwapExactOut => {
                "0x4f86a46a43577bd899ecf8ffa11788a8124d67876265b4f71cdb2237253c365f"
            }
            Command::Permit2TransferFrom => {
                "0xc27200b8aabde34af16516ede02b6d4d77f587dbdf3e175d52dc328d4362c5a7"
            }
            Command::Sweep => "0x4371ea63b2a1293b558a12d878ebfef236ab1b5a3ad02e9cd81dc13e7e0b907a",
            Command::Transfer => {
                "0x514ec1c523ec9d52c406f7200737ab32c01f858faa69a5316f99550ce410112b"
            }
            Command::PayPortion => {
                "0xc27200b8aabde34af16516ede02b6d4d77f587dbdf3e175d52dc328d4362c5a7"
            }
            Command::V2SwapExactIn => {
                "0x19f6c7d7644e1f70f97b91b770a0d1bd94eef9200026d3f9be50e3d568e7f655"
            }
            Command::V2SwapExactOut => {
                "0x94539f54170af20a08bae778f3ebf3d25d54131173c7fad4280d49c4fcec8bd1"
            }
            Command::Permit2Permit => {
                "0xe493d8900771d4d97c0fe6ba1e5c18c3221fc396f8c05c5b5ebe735c099cba47"
            }
            Command::WrapEth => {
                "0x3d5b6b3eb62d6aff1ecd5e9421d32c87eb6cc24fd99757a02a8837ccf36e723e"
            }
            Command::UnwrapWeth => {
                "0x19f6c7d7644e1f70f97b91b770a0d1bd94eef9200026d3f9be50e3d568e7f655"
            }
        }
    }

    /// Step title shown on the review.
    pub fn title(self) -> &'static str {
        match self {
            Command::V3SwapExactIn
            | Command::V3SwapExactOut
            | Command::V2SwapExactIn
            | Command::V2SwapExactOut => "Swap",
            Command::Permit2TransferFrom => "Move tokens with Permit2",
            Command::Sweep => "Sweep",
            Command::Transfer => "Transfer from router",
            Command::PayPortion => "Pay a share",
            Command::Permit2Permit => "Permit2 allowance",
            Command::WrapEth => "Wrap BNB",
            Command::UnwrapWeth => "Unwrap WBNB",
        }
    }
}

/// Names of the leaves of a command's input, as the details label them
/// (`permitSingle.details.token` and so on).
pub fn leaf_names(c: Command) -> Vec<String> {
    match c {
        Command::Permit2Permit => [
            "permitSingle.details.token",
            "permitSingle.details.amount",
            "permitSingle.details.expiration",
            "permitSingle.details.nonce",
            "permitSingle.spender",
            "permitSingle.sigDeadline",
            "signature",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        _ => c.params().iter().map(|(n, _)| n.to_string()).collect(),
    }
}

/// What a render covered, for tests: for each step, the names of the input
/// leaves its fields show.
pub type Covered = Vec<(Command, Vec<String>)>;

/// One step's output.
struct Step {
    fields: Vec<ReviewField>,
    /// Input leaves the fields show.
    covered: Vec<&'static str>,
    /// Extra details (e.g. a decoded route), by leaf name.
    details: Vec<(&'static str, String)>,
    warnings: Vec<String>,
}

fn u256(v: &AbiValue) -> Result<U256> {
    match v {
        AbiValue::Uint(u) => Ok(*u),
        _ => Err(BunkerError::internal(
            "ABI decode returned unexpected types.",
        )),
    }
}

fn address(v: &AbiValue) -> Result<[u8; 20]> {
    match v {
        AbiValue::Address(a) => Ok(*a),
        _ => Err(BunkerError::internal(
            "ABI decode returned unexpected types.",
        )),
    }
}

fn boolean(v: &AbiValue) -> Result<bool> {
    match v {
        AbiValue::Bool(b) => Ok(*b),
        _ => Err(BunkerError::internal(
            "ABI decode returned unexpected types.",
        )),
    }
}

/// A recipient, with the router's placeholders resolved: "(this account)" for
/// 0x...01 and the signer's own address, "(router)" for 0x...02.
fn recipient(call: &Call, a: &[u8; 20]) -> (String, Whose) {
    if *a == MSG_SENDER {
        (
            format!("{} (this account)", checksum_address(&call.from)),
            Whose::Me,
        )
    } else if *a == call.from {
        (format!("{} (this account)", checksum_address(a)), Whose::Me)
    } else if *a == ADDRESS_THIS || *a == call.to {
        (format!("{} (router)", checksum_address(a)), Whose::Router)
    } else if *a == [0; 20] {
        (
            format!("{} (zero address)", checksum_address(a)),
            Whose::Other,
        )
    } else {
        (checksum_address(a), Whose::Other)
    }
}

#[derive(PartialEq, Eq)]
enum Whose {
    Me,
    Router,
    Other,
}

/// "2.5 USDT", BNB for the native placeholder where `native` allows it, or
/// raw units with the token address (and a warning) for an unknown token.
fn amount_of(
    call: &Call,
    token: &[u8; 20],
    amount: &U256,
    native: bool,
    label: &str,
    warnings: &mut Vec<String>,
) -> String {
    if native && *token == NATIVE {
        if near_unlimited(amount, Some(18)) {
            warnings.push(format!(
                "{label}: the amount is near-unlimited, far more than any real balance."
            ));
        }
        return format!("{} BNB", amount.format_units(18));
    }
    match call.tokens.info(call.chain_id, token) {
        Some(t) => {
            if near_unlimited(amount, Some(t.decimals)) {
                warnings.push(format!(
                    "{label}: the amount is near-unlimited, far more than any real balance."
                ));
            }
            t.amount(amount)
        }
        None => {
            if near_unlimited(amount, None) {
                warnings.push(format!(
                    "{label}: the amount is near-unlimited, far more than any real balance."
                ));
            }
            warnings.push(format!(
                "{label}: token {} is not in Bunker's token list; the amount is in the token's raw units.",
                checksum_address(token)
            ));
            format!(
                "{} raw units of unknown token {}",
                amount.to_dec_string(),
                checksum_address(token)
            )
        }
    }
}

/// The symbol (or address) of a token, for phrases like "the router's USDT".
fn token_name(call: &Call, token: &[u8; 20], native: bool) -> String {
    if native && *token == NATIVE {
        return "BNB".into();
    }
    match call.tokens.info(call.chain_id, token) {
        Some(t) => format!("{}{}", t.symbol, t.source_note()),
        None => format!("unknown token {}", checksum_address(token)),
    }
}

fn not_mine(step: usize, what: &str, who: &str) -> String {
    format!("Step {step}: {what} goes to {who}, which is not this account.")
}

fn swap(call: &Call, c: Command, v: &[AbiValue], step: usize) -> Result<Step> {
    let exact_in = matches!(c, Command::V3SwapExactIn | Command::V2SwapExactIn);
    let (rcpt, a1, a2, path, payer) = (
        address(&v[0])?,
        u256(&v[1])?,
        u256(&v[2])?,
        &v[3],
        boolean(&v[4])?,
    );
    let mut warnings = Vec::new();
    // Tokens in trading order, and the route for the details.
    let (token_in, token_out, route) = match (c, path) {
        (Command::V3SwapExactIn | Command::V3SwapExactOut, AbiValue::Bytes(b)) => {
            // V3 routes are encoded output token first for exact output
            // (confirmed from tx 0x4f86a46a...).
            let output_first = c == Command::V3SwapExactOut;
            let route = route_text(b, output_first, call)
                .map_err(|e| refuse(format!("step {step}: {}", reason(&e))))?;
            let first: [u8; 20] = b[..20].try_into().expect("route checked");
            let last: [u8; 20] = b[b.len() - 20..].try_into().expect("route checked");
            if output_first {
                (last, first, route)
            } else {
                (first, last, route)
            }
        }
        (_, AbiValue::Array(xs)) => {
            if xs.len() < 2 || xs.len() > crate::erc7730::MAX_ROUTE_HOPS + 1 {
                return Err(refuse(format!(
                    "step {step}: the swap path has {} tokens, not 2 to {}",
                    xs.len(),
                    crate::erc7730::MAX_ROUTE_HOPS + 1
                )));
            }
            let tokens = xs.iter().map(address).collect::<Result<Vec<_>>>()?;
            let route = tokens
                .iter()
                .map(|t| match call.tokens.info(call.chain_id, t) {
                    Some(i) => i.label(t),
                    None => format!("unknown token {}", checksum_address(t)),
                })
                .collect::<Vec<_>>()
                .join(" -> ");
            (tokens[0], tokens[tokens.len() - 1], route)
        }
        _ => {
            return Err(BunkerError::internal(
                "ABI decode returned unexpected types.",
            ))
        }
    };
    let n = |s: &str| format!("{step}. {s}");
    let mut fields = Vec::new();
    let (pay_amount, receive_amount) = if exact_in { (a1, a2) } else { (a2, a1) };
    let pay_label = if exact_in { "Pay" } else { "Pay at most" };
    let pay = if exact_in && !payer && pay_amount == contract_balance() {
        format!(
            "everything the router holds of {}",
            token_name(call, &token_in, false)
        )
    } else {
        amount_of(
            call,
            &token_in,
            &pay_amount,
            false,
            &n(pay_label),
            &mut warnings,
        )
    };
    fields.push(ReviewField::new(&n(pay_label), pay, FieldKind::TokenAmount));
    let recv_label = if exact_in {
        "Receive at least"
    } else {
        "Receive"
    };
    let recv = amount_of(
        call,
        &token_out,
        &receive_amount,
        false,
        &n(recv_label),
        &mut warnings,
    );
    fields.push(ReviewField::new(
        &n(recv_label),
        recv,
        FieldKind::TokenAmount,
    ));
    let (who, whose) = recipient(call, &rcpt);
    if whose == Whose::Other {
        warnings.push(not_mine(step, "the swap output", &checksum_address(&rcpt)));
    }
    fields.push(ReviewField::new(&n("Recipient"), who, FieldKind::Raw));
    let source = if payer {
        "this account (through Permit2)"
    } else {
        "tokens already held by the router"
    };
    fields.push(ReviewField::new(&n("Paid from"), source, FieldKind::Raw));
    let pool = if matches!(c, Command::V3SwapExactIn | Command::V3SwapExactOut) {
        "PancakeSwap v3"
    } else {
        "PancakeSwap v2"
    };
    fields.push(ReviewField::new(&n("Pools"), pool, FieldKind::Raw));
    let covered = if exact_in {
        vec!["recipient", "amountIn", "amountOutMin", "payerIsUser"]
    } else {
        vec!["recipient", "amountOut", "amountInMax", "payerIsUser"]
    };
    Ok(Step {
        fields,
        covered,
        details: vec![("path", route)],
        warnings,
    })
}

fn permit(call: &Call, v: &[AbiValue], step: usize) -> Result<Step> {
    let (AbiValue::Tuple(ps), AbiValue::Bytes(_)) = (&v[0], &v[1]) else {
        return Err(BunkerError::internal(
            "ABI decode returned unexpected types.",
        ));
    };
    let AbiValue::Tuple(d) = &ps[0] else {
        return Err(BunkerError::internal(
            "ABI decode returned unexpected types.",
        ));
    };
    let (token, amount, expiration) = (address(&d[0])?, u256(&d[1])?, u256(&d[2])?);
    let (spender, sig_deadline) = (address(&ps[1])?, u256(&ps[2])?);
    let n = |s: &str| format!("{step}. {s}");
    let mut warnings = Vec::new();
    let token_field = match call.tokens.info(call.chain_id, &token) {
        Some(t) => t.label(&token),
        None => {
            warnings.push(format!(
                "Step {step}: token {} is not in Bunker's token list; the allowance is in the token's raw units.",
                checksum_address(&token)
            ));
            format!("Unknown token {}", checksum_address(&token))
        }
    };
    let unlimited = amount == max_u160();
    let allowance = if unlimited {
        "Unlimited".to_string()
    } else {
        amount_of(call, &token, &amount, false, &n("Allowance"), &mut warnings)
    };
    let spender_text = if spender == call.to {
        format!("{} (this router)", checksum_address(&spender))
    } else {
        warnings.push(format!(
            "Step {step}: the Permit2 allowance is for {}, not this router.",
            checksum_address(&spender)
        ));
        checksum_address(&spender)
    };
    let expires = format_date_of(&expiration, 48);
    let what = if unlimited {
        format!("any amount of {}", token_name(call, &token, false))
    } else {
        format!("up to {allowance}")
    };
    warnings.push(format!(
        "Step {step}: this transaction carries a signed Permit2 allowance. Once it runs, {} can move {what} from this account through Permit2 until {expires}.",
        checksum_address(&spender),
    ));
    if unlimited {
        warnings.push(format!(
            "Step {step}: unlimited Permit2 allowance: the spender can move all of this token from this account until the allowance expires."
        ));
    }
    let fields = vec![
        ReviewField::new(&n("Token"), token_field, FieldKind::Raw),
        ReviewField::new(&n("Allowance"), allowance, FieldKind::TokenAmount),
        ReviewField::new(&n("Spender"), spender_text, FieldKind::Raw),
        ReviewField::new(&n("Allowance expires"), expires, FieldKind::Raw),
        ReviewField::new(
            &n("Signature valid until"),
            format_date_of(&sig_deadline, 256),
            FieldKind::Raw,
        ),
    ];
    Ok(Step {
        fields,
        covered: vec![
            "permitSingle.details.token",
            "permitSingle.details.amount",
            "permitSingle.details.expiration",
            "permitSingle.spender",
            "permitSingle.sigDeadline",
        ],
        details: Vec::new(),
        warnings,
    })
}

fn render_step(call: &Call, c: Command, v: &[AbiValue], step: usize) -> Result<Step> {
    let n = |s: &str| format!("{step}. {s}");
    let mut warnings = Vec::new();
    let step_out = match c {
        Command::V3SwapExactIn
        | Command::V3SwapExactOut
        | Command::V2SwapExactIn
        | Command::V2SwapExactOut => return swap(call, c, v, step),
        Command::Permit2Permit => return permit(call, v, step),
        Command::Permit2TransferFrom => {
            let (token, to, amount) = (address(&v[0])?, address(&v[1])?, u256(&v[2])?);
            let (who, whose) = recipient(call, &to);
            if whose == Whose::Other {
                warnings.push(not_mine(step, "the transfer", &checksum_address(&to)));
            }
            Step {
                fields: vec![
                    ReviewField::new(
                        &n("Amount"),
                        amount_of(call, &token, &amount, false, &n("Amount"), &mut warnings),
                        FieldKind::TokenAmount,
                    ),
                    ReviewField::new(
                        &n("From"),
                        format!(
                            "{} (this account, through Permit2)",
                            checksum_address(&call.from)
                        ),
                        FieldKind::Raw,
                    ),
                    ReviewField::new(&n("To"), who, FieldKind::Raw),
                ],
                covered: vec!["token", "recipient", "amount"],
                details: Vec::new(),
                warnings: Vec::new(),
            }
        }
        Command::Sweep => {
            let (token, to, min) = (address(&v[0])?, address(&v[1])?, u256(&v[2])?);
            let (who, whose) = recipient(call, &to);
            if whose == Whose::Other {
                warnings.push(not_mine(step, "the sweep", &checksum_address(&to)));
            }
            Step {
                fields: vec![
                    ReviewField::new(
                        &n("Token"),
                        format!(
                            "everything the router holds of {}",
                            token_name(call, &token, true)
                        ),
                        FieldKind::Raw,
                    ),
                    ReviewField::new(
                        &n("At least"),
                        amount_of(call, &token, &min, true, &n("At least"), &mut warnings),
                        FieldKind::TokenAmount,
                    ),
                    ReviewField::new(&n("Recipient"), who, FieldKind::Raw),
                ],
                covered: vec!["token", "recipient", "amountMin"],
                details: Vec::new(),
                warnings: Vec::new(),
            }
        }
        Command::Transfer => {
            let (token, to, value) = (address(&v[0])?, address(&v[1])?, u256(&v[2])?);
            let (who, whose) = recipient(call, &to);
            if whose == Whose::Other {
                warnings.push(not_mine(step, "the transfer", &checksum_address(&to)));
            }
            Step {
                fields: vec![
                    ReviewField::new(
                        &n("Amount"),
                        amount_of(call, &token, &value, true, &n("Amount"), &mut warnings),
                        FieldKind::TokenAmount,
                    ),
                    ReviewField::new(&n("From"), "tokens held by the router", FieldKind::Raw),
                    ReviewField::new(&n("Recipient"), who, FieldKind::Raw),
                ],
                covered: vec!["token", "recipient", "value"],
                details: Vec::new(),
                warnings: Vec::new(),
            }
        }
        Command::PayPortion => {
            let (token, to, bips) = (address(&v[0])?, address(&v[1])?, u256(&v[2])?);
            let b = (bips.0[1] == 0 && bips.0[2] == 0 && bips.0[3] == 0 && bips.0[0] <= MAX_BIPS)
                .then_some(bips.0[0])
                .ok_or_else(|| {
                    refuse(format!(
                        "step {step}: a share of {} basis points is more than 100%",
                        bips.to_dec_string()
                    ))
                })?;
            let (who, whose) = recipient(call, &to);
            if whose != Whose::Me {
                warnings.push(format!(
                    "Step {step}: {}% of the router's {} goes to {}. This may be a fee.",
                    U256::from_u64(b).format_units(2),
                    token_name(call, &token, true),
                    checksum_address(&to)
                ));
            }
            Step {
                fields: vec![
                    ReviewField::new(
                        &n("Share"),
                        format!(
                            "{}% of what the router holds of {}",
                            U256::from_u64(b).format_units(2),
                            token_name(call, &token, true)
                        ),
                        FieldKind::Raw,
                    ),
                    ReviewField::new(&n("Recipient"), who, FieldKind::Raw),
                ],
                covered: vec!["token", "recipient", "bips"],
                details: Vec::new(),
                warnings: Vec::new(),
            }
        }
        Command::WrapEth => {
            let (to, amount) = (address(&v[0])?, u256(&v[1])?);
            let (who, whose) = recipient(call, &to);
            if whose == Whose::Other {
                warnings.push(not_mine(step, "the wrapped BNB", &checksum_address(&to)));
            }
            let text = if amount == contract_balance() {
                "all BNB the router holds".to_string()
            } else {
                amount_of(call, &NATIVE, &amount, true, &n("Amount"), &mut warnings)
            };
            Step {
                fields: vec![
                    ReviewField::new(&n("Amount"), text, FieldKind::Amount),
                    ReviewField::new(&n("WBNB to"), who, FieldKind::Raw),
                ],
                covered: vec!["recipient", "amount"],
                details: Vec::new(),
                warnings: Vec::new(),
            }
        }
        Command::UnwrapWeth => {
            let (to, min) = (address(&v[0])?, u256(&v[1])?);
            let (who, whose) = recipient(call, &to);
            if whose == Whose::Other {
                warnings.push(not_mine(step, "the unwrapped BNB", &checksum_address(&to)));
            }
            Step {
                fields: vec![
                    ReviewField::new(&n("Amount"), "all WBNB the router holds", FieldKind::Raw),
                    ReviewField::new(
                        &n("At least"),
                        amount_of(call, &NATIVE, &min, true, &n("At least"), &mut warnings),
                        FieldKind::Amount,
                    ),
                    ReviewField::new(&n("BNB to"), who, FieldKind::Raw),
                ],
                covered: vec!["recipient", "amountMin"],
                details: Vec::new(),
                warnings: Vec::new(),
            }
        }
    };
    Ok(Step {
        warnings: [step_out.warnings, warnings].concat(),
        ..step_out
    })
}

/// Leaves of a decoded input, by name, in ABI order.
fn named_leaves(c: Command, v: &[AbiValue]) -> Vec<(String, AbiValue)> {
    let names = leaf_names(c);
    let mut flat = Vec::new();
    fn walk(v: &AbiValue, out: &mut Vec<AbiValue>) {
        match v {
            AbiValue::Tuple(xs) => xs.iter().for_each(|x| walk(x, out)),
            other => out.push(other.clone()),
        }
    }
    v.iter().for_each(|x| walk(x, &mut flat));
    names.into_iter().zip(flat).collect()
}

/// Render an `execute` call; also returns what each step's fields cover.
pub fn render_covered(call: &Call) -> Result<(CallDisplay, Covered)> {
    let (name, allowed) = deployment(call.chain_id, &call.to)
        .ok_or_else(|| refuse("not a known Universal Router"))?;
    let with_deadline = call.selector() == EXECUTE_DEADLINE;
    let mut types = vec![AbiType::Bytes, AbiType::Array(Box::new(AbiType::Bytes))];
    if with_deadline {
        types.push(AbiType::Uint(256));
    }
    let values = abi::decode(&types, call.args())?;
    let (AbiValue::Bytes(commands), AbiValue::Array(inputs)) = (&values[0], &values[1]) else {
        return Err(BunkerError::internal(
            "ABI decode returned unexpected types.",
        ));
    };
    if commands.is_empty() {
        return Err(refuse("there are no commands"));
    }
    if commands.len() > MAX_COMMANDS {
        return Err(refuse(format!(
            "there are {} commands; Bunker shows at most {MAX_COMMANDS}",
            commands.len()
        )));
    }
    if commands.len() != inputs.len() {
        return Err(refuse(format!(
            "{} commands come with {} inputs",
            commands.len(),
            inputs.len()
        )));
    }
    let mut fields = vec![
        ReviewField::new("Protocol", "PancakeSwap", FieldKind::Raw),
        ReviewField::new(
            "Contract",
            format!("{name} {}", checksum_address(&call.to)),
            FieldKind::Raw,
        ),
    ];
    let mut warnings = Vec::new();
    match values.get(2) {
        Some(AbiValue::Uint(t)) => fields.push(ReviewField::new(
            "Deadline",
            format_date_of(t, 256),
            FieldKind::Raw,
        )),
        _ => warnings
            .push("This call has no deadline: it can be executed at any later time.".to_string()),
    }
    let (mut details, mut titles, mut covered) = (Vec::new(), Vec::<&str>::new(), Covered::new());
    let total = commands.len();
    for (i, (&byte, input)) in commands.iter().zip(inputs).enumerate() {
        let step = i + 1;
        let c = Command::from_byte(byte & COMMAND_MASK)
            .filter(|c| allowed.contains(c))
            .ok_or_else(|| {
                refuse(format!(
                    "step {step} is command 0x{:02x}, which Bunker does not decode on this router",
                    byte & COMMAND_MASK
                ))
            })?;
        let AbiValue::Bytes(input) = input else {
            return Err(BunkerError::internal(
                "ABI decode returned unexpected types.",
            ));
        };
        let types: Vec<AbiType> = c.params().into_iter().map(|(_, t)| t).collect();
        let v = abi::decode(&types, input)
            .map_err(|e| refuse(format!("step {step} ({}): {}", c.name(), reason(&e))))?;
        let s = render_step(call, c, &v, step)?;
        let mut header = c.title().to_string();
        if byte & FLAG_ALLOW_REVERT != 0 {
            header.push_str(" (allowed to fail)");
            warnings.push(format!(
                "Step {step} ({}) is allowed to fail without stopping the transaction; the later steps run either way.",
                c.title()
            ));
        }
        fields.push(ReviewField::new(
            &format!("Step {step} of {total}"),
            header,
            FieldKind::Raw,
        ));
        fields.extend(s.fields);
        warnings.extend(s.warnings);
        for (leaf, value) in named_leaves(c, &v) {
            if s.covered.contains(&leaf.as_str()) {
                continue;
            }
            let (text, kind) = match s.details.iter().find(|(n, _)| *n == leaf) {
                Some((_, t)) => (t.clone(), FieldKind::Raw),
                None => detail_value(Some(&value)),
            };
            details.push(ReviewField {
                label: format!("Step {step}: {leaf}"),
                value: text,
                kind,
            });
        }
        covered.push((c, s.covered.iter().map(|x| x.to_string()).collect()));
        if !titles.contains(&c.title()) {
            titles.push(c.title());
        }
    }
    Ok((
        CallDisplay {
            title: titles.join(" + "),
            fields,
            details,
            warnings,
        },
        covered,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::Tokens;
    use crate::keys::keccak256;

    #[test]
    fn selectors() {
        assert_eq!(
            keccak256(b"execute(bytes,bytes[],uint256)")[..4],
            EXECUTE_DEADLINE
        );
        assert_eq!(keccak256(b"execute(bytes,bytes[])")[..4], EXECUTE);
        assert_eq!(contract_balance().to_be_bytes()[0], 0x80);
        assert_eq!(
            max_u160().to_dec_string(),
            "1461501637330902918203684832716283019655932542975"
        );
    }

    /// A sample input for a command, with distinct non-zero values.
    fn sample(c: Command) -> Vec<AbiValue> {
        let usdt = hex20("55d398326f99059ff775485246999027b3197955");
        let wbnb = hex20("bb4cdb9cbd36b01bd1cbaebf2de08d9173bc095c");
        let a = |x: u8| AbiValue::Address([x; 20]);
        let u = |x: u64| AbiValue::Uint(U256::from_u64(x));
        let route = {
            let mut b = usdt.to_vec();
            b.extend([0, 0, 100]);
            b.extend(wbnb);
            b
        };
        match c {
            Command::V3SwapExactIn | Command::V3SwapExactOut => {
                vec![
                    a(0x11),
                    u(5),
                    u(6),
                    AbiValue::Bytes(route),
                    AbiValue::Bool(true),
                ]
            }
            Command::V2SwapExactIn | Command::V2SwapExactOut => vec![
                a(0x11),
                u(5),
                u(6),
                AbiValue::Array(vec![
                    AbiValue::Address(usdt),
                    a(0x33),
                    AbiValue::Address(wbnb),
                ]),
                AbiValue::Bool(false),
            ],
            Command::Permit2TransferFrom | Command::Sweep | Command::Transfer => {
                vec![AbiValue::Address(usdt), a(0x11), u(7)]
            }
            Command::PayPortion => vec![AbiValue::Address(usdt), a(0x11), u(25)],
            Command::Permit2Permit => vec![
                AbiValue::Tuple(vec![
                    AbiValue::Tuple(vec![AbiValue::Address(usdt), u(9), u(1_800_000_000), u(3)]),
                    a(0x44),
                    u(1_800_000_001),
                ]),
                AbiValue::Bytes(vec![0x5a; 65]),
            ],
            Command::WrapEth | Command::UnwrapWeth => vec![a(0x11), u(8)],
        }
    }

    fn execute(cmds: &[u8], inputs: Vec<Vec<u8>>, deadline: Option<u64>) -> Vec<u8> {
        let mut vals = vec![
            AbiValue::Bytes(cmds.to_vec()),
            AbiValue::Array(inputs.into_iter().map(AbiValue::Bytes).collect()),
        ];
        let sel = match deadline {
            Some(t) => {
                vals.push(AbiValue::Uint(U256::from_u64(t)));
                EXECUTE_DEADLINE
            }
            None => EXECUTE,
        };
        let mut d = sel.to_vec();
        d.extend(abi::encode(&vals));
        d
    }

    /// Every supported command: each leaf of its input is shown by a field or
    /// listed in the details, never both and never neither.
    #[test]
    fn every_argument_is_on_the_review() {
        let tokens = Tokens::builtin();
        for c in Command::ALL {
            let v = sample(c);
            let data = execute(&[c.byte()], vec![abi::encode(&v)], Some(1_800_000_000));
            let call = Call {
                chain_id: 56,
                from: [0xaa; 20],
                to: DEPLOYMENTS[0].0,
                value: U256::ZERO,
                data: &data,
                tokens: &tokens,
            };
            let (d, covered) =
                render_covered(&call).unwrap_or_else(|e| panic!("{}: {e}", c.name()));
            let shown = &covered[0].1;
            let names = leaf_names(c);
            assert_eq!(names.len(), named_leaves(c, &v).len(), "{}", c.name());
            for leaf in &names {
                let listed = d
                    .details
                    .iter()
                    .any(|x| x.label == format!("Step 1: {leaf}"));
                assert!(
                    shown.contains(leaf) ^ listed,
                    "{}: {leaf} shown={} listed={listed}",
                    c.name(),
                    shown.contains(leaf)
                );
            }
            assert_eq!(d.details.len(), names.len() - shown.len(), "{}", c.name());
            for s in shown {
                assert!(names.contains(s), "{}: {s}", c.name());
            }
        }
    }

    #[test]
    fn unknown_and_malformed_commands_are_refused() {
        let tokens = Tokens::builtin();
        let to = DEPLOYMENTS[0].0;
        let render = |data: &[u8]| {
            let call = Call {
                chain_id: 56,
                from: [0xaa; 20],
                to,
                value: U256::ZERO,
                data,
                tokens: &tokens,
            };
            render_covered(&call).map(|r| r.0)
        };
        let wrap = abi::encode(&sample(Command::WrapEth));
        assert!(render(&execute(&[0x0b], vec![wrap.clone()], Some(1))).is_ok());
        // INFI_SWAP, stable swap, batch permit, sub-plan, balance check, and an
        // unknown value: refused.
        for b in [0x10u8, 0x22, 0x03, 0x21, 0x0e, 0x07, 0x7f] {
            let e = render(&execute(&[b], vec![wrap.clone()], Some(1))).unwrap_err();
            assert!(e.message().contains("does not decode"), "{b:#x}: {e}");
        }
        // Command and input counts must match; empty and over-long streams.
        assert!(render(&execute(&[0x0b, 0x0b], vec![wrap.clone()], None))
            .unwrap_err()
            .message()
            .contains("2 commands come with 1"));
        assert!(render(&execute(&[], vec![], None)).is_err());
        assert!(render(&execute(&[0x0b; 9], vec![wrap.clone(); 9], None))
            .unwrap_err()
            .message()
            .contains("at most 8"));
        // Truncated and padded inputs.
        assert!(render(&execute(
            &[0x0b],
            vec![wrap[..wrap.len() - 1].to_vec()],
            None
        ))
        .is_err());
        let mut long = wrap.clone();
        long.extend([0; 32]);
        assert!(render(&execute(&[0x0b], vec![long], None)).is_err());
        // A V3 route of the wrong length.
        let mut v = sample(Command::V3SwapExactIn);
        let AbiValue::Bytes(b) = &mut v[3] else {
            panic!()
        };
        b.push(0);
        let e = render(&execute(&[0x00], vec![abi::encode(&v)], None)).unwrap_err();
        assert!(e.message().contains("swap route is 44 bytes"), "{e}");
        // A V2 path of one token.
        let mut v = sample(Command::V2SwapExactIn);
        v[3] = AbiValue::Array(vec![AbiValue::Address([1; 20])]);
        assert!(render(&execute(&[0x08], vec![abi::encode(&v)], None))
            .unwrap_err()
            .message()
            .contains("1 tokens"));
        // More than 100% in PAY_PORTION.
        let mut v = sample(Command::PayPortion);
        v[2] = AbiValue::Uint(U256::from_u64(10_001));
        assert!(render(&execute(&[0x06], vec![abi::encode(&v)], None)).is_err());
        // Another chain, or another contract.
        let data = execute(&[0x0b], vec![wrap], None);
        assert!(!UniversalRouterHandler.matches(97, &to, EXECUTE));
        assert!(!UniversalRouterHandler.matches(56, &[1; 20], EXECUTE));
        assert!(UniversalRouterHandler.matches(56, &DEPLOYMENTS[1].0, EXECUTE));
        assert!(render(&data).is_ok());
        // The v3 Universal Router takes only the commands seen on it.
        let v3 = |data: &[u8]| {
            let call = Call {
                chain_id: 56,
                from: [0xaa; 20],
                to: DEPLOYMENTS[1].0,
                value: U256::ZERO,
                data,
                tokens: &tokens,
            };
            render_covered(&call).map(|r| r.0)
        };
        assert!(v3(&data).is_ok());
        let sweep = abi::encode(&sample(Command::Sweep));
        assert!(v3(&execute(&[0x04], vec![sweep.clone()], None))
            .unwrap_err()
            .message()
            .contains("on this router"));
        assert!(render(&execute(&[0x04], vec![sweep], None)).is_ok());
    }

    #[test]
    fn allow_revert_flag_and_placeholders() {
        let tokens = Tokens::builtin();
        let wrap = abi::encode(&[
            AbiValue::Address(ADDRESS_THIS),
            AbiValue::Uint(contract_balance()),
        ]);
        let unwrap = abi::encode(&[
            AbiValue::Address(MSG_SENDER),
            AbiValue::Uint(U256::from_u64(1)),
        ]);
        let data = execute(&[0x8b, 0x0c], vec![wrap, unwrap], None);
        let call = Call {
            chain_id: 56,
            from: [0xaa; 20],
            to: DEPLOYMENTS[0].0,
            value: U256::ZERO,
            data: &data,
            tokens: &tokens,
        };
        let (d, _) = render_covered(&call).unwrap();
        let f: Vec<(&str, &str)> = d
            .fields
            .iter()
            .map(|f| (f.label.as_str(), f.value.as_str()))
            .collect();
        assert_eq!(
            f,
            [
                ("Protocol", "PancakeSwap"),
                ("Contract", "PancakeSwap Infinity Universal Router 0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB"),
                ("Step 1 of 2", "Wrap BNB (allowed to fail)"),
                ("1. Amount", "all BNB the router holds"),
                ("1. WBNB to", "0x0000000000000000000000000000000000000002 (router)"),
                ("Step 2 of 2", "Unwrap WBNB"),
                ("2. Amount", "all WBNB the router holds"),
                ("2. At least", "0.000000000000000001 BNB"),
                ("2. BNB to", "0xaAaAaAaaAaAaAaaAaAAAAAAAAaaaAaAaAaaAaaAa (this account)"),
            ]
        );
        assert_eq!(d.title, "Wrap BNB + Unwrap WBNB");
        assert!(d.warnings[0].contains("no deadline"), "{:?}", d.warnings);
        assert!(
            d.warnings[1].contains("Step 1 (Wrap BNB) is allowed to fail"),
            "{:?}",
            d.warnings
        );
        assert!(d.details.is_empty());
    }
}
