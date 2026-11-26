//! PancakeSwap routers, WBNB, ERC-20 extras and the 1inch API tag, through
//! `display::describe_call`.
//!
//! Calldata comes from `pancakeswap_vectors.txt`: real chain-56 transactions
//! and calls encoded with Foundry's `cast calldata`. None was produced by this
//! crate's ABI encoder.

use bunker_core::display::{describe_call, Call, CallDisplay, Tokens};
use bunker_core::uint::U256;
use bunker_core::BunkerError;

const VECTORS: &str = include_str!("pancakeswap_vectors.txt");
/// Sender for vectors without one.
const ME: [u8; 20] = [0xaa; 20];

struct Vector {
    to: [u8; 20],
    value: U256,
    data: Vec<u8>,
    from: [u8; 20],
}

fn unhex(s: &str) -> Vec<u8> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    assert!(s.len().is_multiple_of(2), "odd hex");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn vector(name: &str) -> Vector {
    let line = VECTORS
        .lines()
        .find(|l| l.split_whitespace().next() == Some(name))
        .unwrap_or_else(|| panic!("no vector {name}"));
    let p: Vec<&str> = line.split_whitespace().collect();
    let to: [u8; 20] = unhex(p[1]).try_into().unwrap();
    let value = U256::from_be_slice(&p[2].parse::<u128>().unwrap().to_be_bytes()).unwrap();
    let from = p.get(4).map(|f| unhex(f).try_into().unwrap()).unwrap_or(ME);
    Vector {
        to,
        value,
        data: unhex(p[3]),
        from,
    }
}

fn describe(chain_id: u64, v: &Vector, data: &[u8]) -> Result<CallDisplay, BunkerError> {
    describe_call(&Call {
        chain_id,
        from: v.from,
        to: v.to,
        value: v.value,
        data,
        tokens: &Tokens::builtin(),
    })
}

fn show(name: &str) -> CallDisplay {
    let v = vector(name);
    describe(56, &v, &v.data).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn refused(name: &str) -> String {
    let v = vector(name);
    match describe(56, &v, &v.data) {
        Err(BunkerError::CannotDisplay { message }) => message,
        other => panic!("{name}: expected CannotDisplay, got {other:?}"),
    }
}

/// (label, value) pairs, for compact assertions.
fn pairs(d: &CallDisplay) -> Vec<(String, String)> {
    d.fields
        .iter()
        .map(|f| (f.label.clone(), f.value.clone()))
        .collect()
}

fn assert_fields(d: &CallDisplay, want: &[(&str, &str)]) {
    let want: Vec<(String, String)> = want
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    assert_eq!(pairs(d), want);
}

fn detail<'a>(d: &'a CallDisplay, label: &str) -> &'a str {
    &d.details
        .iter()
        .find(|x| x.label == label)
        .unwrap_or_else(|| panic!("no detail {label}: {:?}", d.details))
        .value
}

const PANCAKE_V2: &str = "PancakeSwap v2 Router 0x10ED43C718714eb63d5aA57B78B54704E256024E";
const SWAP_ROUTER: &str = "PancakeSwap v3 SwapRouter 0x1b81D678ffb9C0263b24A97847620C99d213eB14";
const SMART_ROUTER: &str = "PancakeSwap Smart Router 0x13f4EA83D0bd40E75C8222255bc855a974568Dd4";
const ME_TEXT: &str = "0xaAaAaAaaAaAaAaaAaAAAAAAAAaaaAaAaAaaAaaAa (this account)";

// ---- PancakeSwap v2 Router ----------------------------------------------------

#[test]
fn v2_router_swaps() {
    let d = show("real_v2router_swapExactTokensForTokensFot");
    assert_eq!(d.title, "Swap");
    assert_fields(
        &d,
        &[
            ("Protocol", "PancakeSwap"),
            ("Contract", PANCAKE_V2),
            ("Amount to send", "106 USDT"),
            ("Minimum to receive", "1056942424746209770154 raw units of unknown token 0x37922A99816cbA52f02415870aD4344ab0948Df0"),
            ("Recipient", "0x09cB556E61c0B6e2F00dED41406b34352BAf16F6 (this account)"),
            ("Deadline", "2026-11-26 13:23:14 UTC"),
        ],
    );
    // The whole route is in the details, first and last token included.
    assert_eq!(
        detail(&d, "path[0]"),
        "0x55d398326f99059fF775485246999027B3197955"
    );
    assert_eq!(
        detail(&d, "path[1]"),
        "0x37922A99816cbA52f02415870aD4344ab0948Df0"
    );
    assert_eq!(d.details.len(), 2);

    // BNB out: the WBNB at the end of the path is paid out as BNB.
    let d = show("real_v2router_swapExactTokensForETHFot");
    assert_eq!(d.fields[3].value, "0.258458667755795376 BNB");
    let d = show("real_v2router_swapExactETHForTokens");
    assert_eq!(
        d.fields[2],
        bunker_core::ReviewField::new(
            "Amount to send",
            "0.0909 BNB",
            bunker_core::FieldKind::Amount
        )
    );
    let d = show("cast_v2_swapTokensForExactETH");
    assert_eq!(
        pairs(&d)[2..4],
        [
            ("Amount to receive".into(), "1.5 BNB".into()),
            ("Maximum to send".into(), "1000 USDT".into())
        ]
    );

    // Another recipient is shown without "(this account)"; a three-token
    // route lists every token.
    let d = show("cast_v2_swapExactTokensForTokens_3hop_other");
    assert_eq!(
        d.fields[4].value,
        "0x2222222222222222222222222222222222222222"
    );
    assert_eq!(d.fields[3].value, "99 USDC");
    assert_eq!(
        detail(&d, "path[1]"),
        "0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c"
    );
    assert_eq!(d.details.len(), 3);

    // Every V2 swap seen on chain renders.
    for n in [
        "real_v2router_swapExactTokensForETH",
        "real_v2router_swapExactTokensForTokens",
        "real_v2router_swapExactETHForTokensFot",
        "real_v2router_swapTokensForExactTokens",
        "real_v2router_swapETHForExactTokens",
    ] {
        assert_eq!(show(n).title, "Swap", "{n}");
    }
}

#[test]
fn v2_router_liquidity() {
    let d = show("cast_v2_addLiquidityETH");
    assert_eq!(d.title, "Add liquidity");
    assert_fields(
        &d,
        &[
            ("Protocol", "PancakeSwap"),
            ("Contract", PANCAKE_V2),
            ("Maximum to add", "1200 USDT"),
            ("Maximum BNB to add", "2 BNB"),
            ("Minimum to add", "1190 USDT"),
            ("Minimum BNB to add", "1.99 BNB"),
            ("LP tokens to", ME_TEXT),
            ("Deadline", "2027-01-01 00:00:00 UTC"),
        ],
    );
    let d = show("cast_v2_removeLiquidityWithPermit");
    assert_eq!(d.title, "Remove liquidity");
    assert_fields(
        &d,
        &[
            ("Protocol", "PancakeSwap"),
            ("Contract", PANCAKE_V2),
            ("LP tokens to remove", "2.5 Cake-LP"),
            ("Minimum to receive", "10 USDT"),
            ("Minimum to receive", "0.02 WBNB"),
            ("Recipient", ME_TEXT),
            ("Deadline", "2027-01-01 00:00:00 UTC"),
            ("Permit for unlimited LP tokens", "true"),
        ],
    );
    let labels: Vec<&str> = d.details.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(labels, ["v", "r", "s"]);
    for n in [
        "cast_v2_removeLiquidityETHWithPermit",
        "cast_v2_removeLiquidityETHWithPermitSupportingFeeOnTransferTokens",
        "cast_v2_removeLiquidityETHSupportingFeeOnTransferTokens",
        "real_v2router_removeLiquidityETH",
    ] {
        let d = show(n);
        assert_eq!(d.title, "Remove liquidity", "{n}");
        assert!(
            d.fields.iter().any(|f| f.label == "Minimum BNB to receive"),
            "{n}"
        );
    }
    assert_eq!(show("real_v2router_addLiquidity").title, "Add liquidity");
    assert_eq!(show("real_v2router_addLiquidityETH").title, "Add liquidity");
    assert_eq!(
        show("real_v2router_removeLiquidity").title,
        "Remove liquidity"
    );
}

// ---- v3 SwapRouter and Smart Router ------------------------------------------------

#[test]
fn v3_routes_are_decoded() {
    let d = show("cast_swaprouter_exactInput_2hop");
    assert_fields(
        &d,
        &[
            ("Protocol", "PancakeSwap"),
            ("Contract", SWAP_ROUTER),
            ("Amount to send", "500 USDT"),
            ("Minimum to receive", "0.0007 BTCB"),
            ("Recipient", ME_TEXT),
            ("Deadline", "2027-01-01 00:00:00 UTC"),
        ],
    );
    assert_eq!(
        detail(&d, "params.path"),
        "USDT 0x55d398326f99059fF775485246999027B3197955 -> 0.05% pool -> WBNB 0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c \
         -> 0.25% pool -> BTCB 0x7130d2A12B9BCbFAe4f2634d864A1Ee1Ce3Ead9c"
    );
    // exactOutput routes are encoded output first: the received token is the
    // first one, the paid token the last (as the chain confirms for tx
    // 0x77b5b29b...). The details show the route in trading order.
    let d = show("real_smartrouter_exactOutput");
    assert_eq!(d.fields[2].value, "517858500000000000000 raw units of unknown token 0x10D4183389e99233db3cc981c43443Ebd28Ebd5e");
    assert_eq!(d.fields[3].value, "484.6691 USDT");
    assert!(detail(&d, "params.path").starts_with(
        "USDT 0x55d398326f99059fF775485246999027B3197955 -> 0.01% pool -> unknown token"
    ));
    assert!(detail(&d, "params.path").ends_with("(encoded output token first)"));
    let d = show("real_swaprouter_exactOutput");
    assert_eq!(d.fields[3].value, "13.071246303547909 USDT");
    // A threshold amount reads "Unlimited", with a warning.
    let d = show("cast_smartrouter_exactOutput_unlimited");
    assert_eq!(
        d.fields[3].value,
        "Unlimited USDT (0x55d398326f99059fF775485246999027B3197955)"
    );
    // 0x...01 reads as the sender only where a receipt showed it
    // (exactInputSingle); here it stays raw.
    assert_eq!(
        d.fields[4].value,
        "0x0000000000000000000000000000000000000001"
    );
    assert_eq!(d.warnings.len(), 1);

    let d = show("real_smartrouter_exactInputSingle");
    assert_eq!(d.fields[1].value, SMART_ROUTER);
    assert_eq!(pairs(&d)[2..5], [
        ("Amount to send".into(), "1.9382 USDT".into()),
        ("Minimum to receive".into(), "241827755060053780813 raw units of unknown token 0xab77156D0Ba1E65C370442Ce1b8B2fa516b92d77".into()),
        ("Pool fee".into(), "0.25 %".into()),
    ]);
    assert_eq!(detail(&d, "params.sqrtPriceLimitX96"), "0");
    for n in [
        "real_swaprouter_exactInputSingle",
        "real_swaprouter_exactInput",
        "real_swaprouter_exactOutputSingle",
        "real_smartrouter_exactInput",
        "real_smartrouter_exactOutputSingle",
        "cast_smartrouter_swapTokensForExactTokens",
    ] {
        assert_eq!(show(n).title, "Swap", "{n}");
    }
}

#[test]
fn router_placeholders_only_where_checked() {
    // Smart Router exactInputSingle: 0x...01 is the sender (tx 0xe60f87ad...).
    let v = vector("real_smartrouter_exactInputSingle");
    let mut data = v.data.clone();
    data[4 + 3 * 32 + 31] = 1;
    data[4 + 3 * 32 + 12..4 + 3 * 32 + 31].fill(0);
    let d = describe(56, &v, &data).unwrap();
    assert_eq!(
        d.fields[5].value,
        "0xe8e53d951eFa9E7D70620c171D0848e34c086883 (this account)"
    );
    // unwrapWETH9 was never seen with a placeholder: raw address, and the
    // v3 SwapRouter's zero address there is just the zero address.
    let d = show("cast_smartrouter_multicall_unwrap_to_0x01");
    assert_eq!(
        d.fields[4].value,
        "0x0000000000000000000000000000000000000001"
    );
    let d = show("cast_swaprouter_unwrap_to_zero_in_multicall");
    assert_eq!(
        d.fields[4].value,
        "0x0000000000000000000000000000000000000000 (zero address)"
    );
}

#[test]
fn malformed_v3_routes_are_refused() {
    for n in [
        "cast_swaprouter_exactInput_path44",
        "cast_swaprouter_exactInput_path20",
    ] {
        assert!(refused(n).contains("the swap route is"), "{n}");
    }
}

#[test]
fn multicalls() {
    // Real: exactInput to the router (recipient zero on this router), then
    // unwrapWETH9 to the sender.
    let d = show("real_swaprouter_multicall_exactInput_unwrap");
    assert_eq!(d.title, "Swap + Unwrap WBNB");
    let p = pairs(&d);
    assert_eq!(p[2], ("Step 1 of 2".into(), "Swap".into()));
    assert_eq!(
        p[5],
        (
            "1. Recipient".into(),
            "0x0000000000000000000000000000000000000000 (router)".into()
        )
    );
    assert_eq!(p[7], ("Step 2 of 2".into(), "Unwrap WBNB".into()));
    assert_eq!(
        p[9],
        (
            "2. Recipient".into(),
            "0xfAcbEF09E995363F38f68c35aAF8B62d05439861 (this account)".into()
        )
    );
    assert!(detail(&d, "Step 1: params.path")
        .ends_with("-> 0.01% pool -> WBNB 0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c"));

    // Real: V2 swap and exactInput to the router, the second paying with the
    // router's balance (amount 0), then unwrap.
    let d = show("real_smartrouter_multicall_deadline_v2swap_exactInput_unwrap");
    assert_eq!(
        d.fields[2],
        bunker_core::ReviewField::new(
            "Deadline",
            "2026-11-26 11:33:25 UTC",
            bunker_core::FieldKind::Raw
        )
    );
    let p = pairs(&d);
    assert_eq!(
        p[6].1,
        "0x13f4EA83D0bd40E75C8222255bc855a974568Dd4 (router)"
    );
    assert_eq!(p[8].1, "everything the router holds of unknown token 0x9b8E987e6fEc8Cf1380C4dcA7071e2C7853AEEA1 (amount 0)");
    assert!(
        d.warnings.iter().all(|w| w.starts_with("Step ")),
        "{:?}",
        d.warnings
    );

    // Real: exactOutputSingle to 0x...02 (the router), then sweepToken.
    let d = show("real_smartrouter_multicall_exactOutputSingle_sweep");
    assert_eq!(
        d.fields[6].value,
        "0x0000000000000000000000000000000000000002 (router)"
    );
    assert_eq!(d.title, "Swap + Sweep tokens");
    let d = show("real_smartrouter_multicall_deadline_wrap_v2swap");
    assert_eq!(d.fields[4].value, "0.000090123347662211 BNB");
    assert_eq!(
        d.fields[6].value,
        "everything the router holds of WBNB (amount 0)"
    );
    for n in [
        "real_smartrouter_multicall_deadline_exactInputSingle",
        "real_smartrouter_multicall_exactOutputSingle_refund",
    ] {
        show(n);
    }

    // Cast: refundETH and sweepToken.
    let d = show("cast_swaprouter_multicall_refund_sweep");
    assert_fields(
        &d,
        &[
            ("Protocol", "PancakeSwap"),
            ("Contract", SWAP_ROUTER),
            ("Step 1 of 2", "Refund unused BNB"),
            ("1. Refund to", ME_TEXT),
            ("Step 2 of 2", "Sweep tokens"),
            ("2. Minimum to receive", "5 USDT"),
            ("2. Recipient", ME_TEXT),
        ],
    );
}

#[test]
fn multicall_details_cover_every_inner_argument() {
    // Every inner argument is a field or a "Step N:" detail: the inner
    // renders are the descriptor renders, which the unit test
    // `every_argument_is_on_the_review` checks; here the wrapper must keep
    // them all.
    let v = vector("real_smartrouter_multicall_deadline_v2swap_exactInput_unwrap");
    let d = describe(56, &v, &v.data).unwrap();
    let labels: Vec<&str> = d.details.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(
        labels,
        ["Step 1: path[0]", "Step 1: path[1]", "Step 2: params.path"]
    );
    // Step 1 shows amountIn, amountOutMin, to; step 2 amountIn,
    // amountOutMinimum, recipient; step 3 amountMinimum, recipient.
    assert_eq!(
        d.fields
            .iter()
            .filter(|f| f.label.starts_with(|c: char| c.is_ascii_digit()))
            .count(),
        8
    );
}

#[test]
fn multicalls_are_refused_unless_every_call_is_shown() {
    for (n, want) in [
        (
            "cast_swaprouter_multicall_nested",
            "call 1 of the multicall (function 0xac9650d8)",
        ),
        (
            "cast_swaprouter_multicall_unknown_inner",
            "call 2 of the multicall (function 0xf3995c67)",
        ),
        ("cast_swaprouter_multicall_empty", "no calls"),
        (
            "cast_swaprouter_multicall_short_inner",
            "shorter than a selector",
        ),
        ("cast_smartrouter_multicall_deadline_9", "at most 8"),
        ("real_smartrouter_multicall_40x_sweepWithFee", "at most 8"),
        // multicall(uint256,bytes[]) is not in the v3 SwapRouter's bytecode;
        // multicall(bytes32,bytes[]) is not supported.
        ("cast_swaprouter_multicall_deadline", "function 0x5ae401dc"),
        (
            "cast_smartrouter_multicall_blockhash",
            "function 0x1f0464d1",
        ),
    ] {
        let e = refused(n);
        assert!(e.contains(want), "{n}: {e}");
    }
}

// ---- WBNB and ERC-20 -------------------------------------------------------------

#[test]
fn wbnb() {
    let d = show("real_wbnb_deposit");
    assert_eq!(d.title, "Wrap BNB");
    assert_fields(
        &d,
        &[
            ("Protocol", "WBNB"),
            (
                "Contract",
                "Wrapped BNB 0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c",
            ),
            ("Amount", "0.001 BNB"),
        ],
    );
    let d = show("real_wbnb_withdraw");
    assert_eq!(d.title, "Unwrap WBNB");
    assert_eq!(d.fields[2].value, "0.009241907935633808 WBNB");
}

#[test]
fn erc20_transfer_from_and_allowance_changes() {
    let d = show("real_usdt_transferFrom");
    assert_eq!(d.title, "Move tokens with an allowance");
    assert_fields(
        &d,
        &[
            ("Token", "USDT 0x55d398326f99059fF775485246999027B3197955"),
            ("From", "0xba07271cDad915A04944866fE81A5a5824467548"),
            ("To", "0x973C5f7088d3b84E2916D88B8A23a2cA8ee8c85a"),
            ("Amount", "11.4001140011400114 USDT"),
        ],
    );
    assert_eq!(
        d.warnings,
        ["This moves tokens out of 0xba07271cDad915A04944866fE81A5a5824467548, not this account, using an allowance that address gave this account."]
    );
    let d = show("cast_usdt_transferFrom_self");
    assert_eq!(d.fields[1].value, ME_TEXT);
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);

    let d = show("real_usdt_increaseAllowance");
    assert_eq!(d.title, "Increase token allowance");
    assert_eq!(
        pairs(&d)[1..],
        [
            (
                "Spender".into(),
                "0x31c2F6fcFf4F8759b3Bd5Bf0e1084A055615c768".into()
            ),
            ("Increase by".into(), "1.06 USDT".into()),
        ]
    );
    assert!(d
        .warnings
        .iter()
        .any(|w| w.contains("the new total may be higher")));
    let d = show("cast_usdt_increaseAllowance_huge");
    assert!(d.warnings[0].starts_with("Near-unlimited increase"));
    let d = show("cast_usdt_decreaseAllowance");
    assert_eq!(d.title, "Decrease token allowance");
    assert_eq!(d.fields[2].value, "1 USDT");
    assert!(d.warnings.is_empty());
    // On a contract outside the token list (an ERC-721 shares the selector).
    let v = vector("cast_usdt_transferFrom_self");
    let d = describe_call(&Call {
        chain_id: 56,
        from: ME,
        to: [0x44; 20],
        value: U256::ZERO,
        data: &v.data,
        tokens: &Tokens::builtin(),
    })
    .unwrap();
    assert_eq!(
        d.warnings[0],
        bunker_core::display::UNKNOWN_CONTRACT_WARNING
    );
}

// ---- Universal Router ---------------------------------------------------------------

#[test]
fn universal_router_real_calls() {
    let d = show("real_ur_infinity_000604");
    assert_eq!(d.title, "Swap + Pay a share + Sweep");
    assert_fields(
        &d,
        &[
            ("Protocol", "PancakeSwap"),
            (
                "Contract",
                "PancakeSwap Infinity Universal Router 0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB",
            ),
            ("Deadline", "2026-11-26 13:50:04 UTC"),
            ("Step 1 of 3", "Swap"),
            ("1. Pay", "0.331184196470668085 ETH"),
            ("1. Receive at least", "562.068772458168656484 USDT"),
            (
                "1. Recipient",
                "0x0000000000000000000000000000000000000002 (router)",
            ),
            ("1. Paid from", "this account (through Permit2)"),
            ("1. Pools", "PancakeSwap v3"),
            ("Step 2 of 3", "Pay a share"),
            ("2. Share", "0.25% of what the router holds of USDT"),
            ("2. Recipient", "0x6A80f57ac54123cB71e6c79B3935A381b87B4308"),
            ("Step 3 of 3", "Sweep"),
            ("3. Token", "everything the router holds of USDT"),
            ("3. At least", "560.649583937010059262 USDT"),
            (
                "3. Recipient",
                "0xd3EF61586CE0Bc58a2e9524b8eAfF2544fF35AB6 (this account)",
            ),
        ],
    );
    assert_eq!(
        detail(&d, "Step 1: path"),
        "ETH 0x2170Ed0880ac9A755fd29B2688956BD959F933F8 -> 0.01% pool -> WBNB 0xbb4CdB9CBd36B01bD1cBaEBF2De08d9173bc095c \
         -> 0.01% pool -> USDT 0x55d398326f99059fF775485246999027B3197955"
    );
    assert_eq!(d.warnings, ["Step 2: 0.25% of the router's USDT goes to 0x6A80f57ac54123cB71e6c79B3935A381b87B4308. This may be a fee."]);

    // PERMIT2_PERMIT on the v3 Universal Router: unlimited, for this router.
    let d = show("real_ur_v3_0a000c");
    assert_eq!(
        pairs(&d)[4..8],
        [
            (
                "1. Token".into(),
                "Unknown token 0xe9e7CEA3DedcA5984780Bafc599bD69ADd087D56".into()
            ),
            ("1. Allowance".into(), "Unlimited".into()),
            (
                "1. Spender".into(),
                "0x1A0A18AC4BECDDbd6389559687d1A73d8927E416 (this router)".into()
            ),
            (
                "1. Allowance expires".into(),
                "2026-11-28 08:22:17 UTC".into()
            ),
        ]
    );
    assert!(d
        .warnings
        .iter()
        .any(|w| w.contains("carries a signed Permit2 allowance")));
    assert!(d
        .warnings
        .iter()
        .any(|w| w.starts_with("Step 1: unlimited Permit2 allowance")));
    assert!(d.warnings.iter().any(
        |w| w.contains("the unwrapped BNB goes to 0xd5147F60c140A8b3Fb44A661ABdb4B6054dC7986")
    ));
    assert_eq!(detail(&d, "Step 1: permitSingle.details.nonce"), "0");
    assert!(detail(&d, "Step 1: signature").ends_with("(65 bytes)"));

    // V3 exact output: pays the last token of the route, receives the first
    // (the receipt of tx 0x4f86a46a... shows 2500 USDT received).
    let d = show("real_ur_infinity_01");
    assert_eq!(d.fields[5].value, "2500 USDT");
    assert_eq!(d.fields[4].label, "1. Pay at most");
    // V2 exact output: path[0] is paid.
    let d = show("real_ur_infinity_0909");
    assert_eq!(d.fields[5].value, "36.363636363636363636 USDT");

    let d = show("real_ur_infinity_0b00");
    assert_eq!(d.fields[2].value, "Wrap BNB");
    assert_eq!(
        d.fields[4].value,
        "0x0000000000000000000000000000000000000002 (router)"
    );
    assert_eq!(d.fields[9].value, "tokens already held by the router");
    assert!(d.warnings[0].contains("no deadline"));
    // PERMIT2_PERMIT, PERMIT2_TRANSFER_FROM to the router, PAY_PORTION, then
    // a V2 swap of the router's whole balance.
    let d = show("real_ur_infinity_0a020608");
    assert_eq!(
        d.title,
        "Permit2 allowance + Move tokens with Permit2 + Pay a share + Swap"
    );
    let p = pairs(&d);
    let at = p.iter().position(|(l, _)| l == "Step 2 of 4").unwrap();
    assert_eq!(p[at + 1].1, "0.0058 BTCB");
    assert_eq!(
        p[at + 3].1,
        "0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB (router)"
    );
    assert!(p
        .iter()
        .any(|(l, v)| l == "3. Share" && v == "0.3% of what the router holds of BTCB"));
    assert!(p
        .iter()
        .any(|(l, v)| l == "4. Pay" && v == "everything the router holds of BTCB"));
    for n in [
        "real_ur_infinity_0805",
        "real_ur_infinity_000c",
        "real_ur_infinity_0a0805",
        "real_ur_infinity_0b08",
        "real_ur_infinity_080c",
        "real_ur_infinity_0008",
        "real_ur_v3_0b08",
        "real_ur_v3_080c",
    ] {
        show(n);
    }
}

#[test]
fn universal_router_cast_calls() {
    let d = show("cast_ur_p2t_v2_pay_sweep_allow_revert");
    let p = pairs(&d);
    assert_eq!(
        p[2..6],
        [
            ("Step 1 of 4".into(), "Move tokens with Permit2".into()),
            ("1. Amount".into(), "250 USDT".into()),
            (
                "1. From".into(),
                "0xaAaAaAaaAaAaAaaAaAAAAAAAAaaaAaAaAaaAaaAa (this account, through Permit2)".into()
            ),
            (
                "1. To".into(),
                "0x0000000000000000000000000000000000000002 (router)".into()
            ),
        ]
    );
    assert_eq!(
        p[6],
        ("Step 2 of 4".into(), "Swap (allowed to fail)".into())
    );
    assert_eq!(
        p[7],
        (
            "2. Pay".into(),
            "everything the router holds of USDT".into()
        )
    );
    assert_eq!(p[9].1, ME_TEXT, "0x...01 is this account");
    assert_eq!(
        p[15..18],
        [
            ("Step 4 of 4".into(), "Sweep".into()),
            (
                "4. Token".into(),
                "everything the router holds of BNB".into()
            ),
            ("4. At least".into(), "0.001 BNB".into()),
        ]
    );
    assert!(d
        .warnings
        .iter()
        .any(|w| w.starts_with("Step 2 (Swap) is allowed to fail")));
    assert!(d.warnings.iter().any(|w| w.contains("This may be a fee")));

    let d = show("cast_ur_v3_exact_out");
    assert_eq!(
        pairs(&d)[4..6],
        [
            ("1. Pay at most".into(), "400 USDT".into()),
            ("1. Receive".into(), "1 WBNB".into())
        ]
    );

    let d = show("cast_ur_permit_other_spender");
    assert!(d.warnings.iter().any(|w| w == "Step 1: the Permit2 allowance is for 0x2222222222222222222222222222222222222222, not this router."));
    assert!(d
        .warnings
        .iter()
        .any(|w| w.contains("can move up to 1000 USDT from this account")));
}

#[test]
fn universal_router_refusals() {
    // INFI_SWAP (0x10), stable swap (0x22) and BALANCE_CHECK_ERC20 (0x0e):
    // real transactions, refused.
    for (n, b) in [
        ("real_ur_infinity_10", "0x10"),
        ("real_ur_infinity_0a22", "0x22"),
        ("real_ur_infinity_0e0a0805", "0x0e"),
        ("cast_ur_infi_swap", "0x10"),
    ] {
        let e = refused(n);
        assert!(
            e.contains(&format!("command {b}, which Bunker does not decode")),
            "{n}: {e}"
        );
    }
    assert!(refused("cast_ur_truncated_input").contains("step 1 (V3_SWAP_EXACT_OUT)"));
    // SWEEP was never seen on the v3 Universal Router.
    assert!(refused("cast_ur_v3_sweep")
        .contains("command 0x04, which Bunker does not decode on this router"));
    // An input cut short inside a real call.
    let v = vector("real_ur_infinity_0805");
    for cut in [1, 32, 100] {
        let data = &v.data[..v.data.len() - cut];
        assert!(
            matches!(
                describe(56, &v, data),
                Err(BunkerError::CannotDisplay { .. })
            ),
            "cut {cut}"
        );
    }
}

// ---- trailing calldata, the 1inch tag, chains ------------------------------------------

#[test]
fn oneinch_api_tag() {
    let d = show("real_1inch6_swap_tag_4e5bdafc");
    assert_eq!(
        d.details.last().unwrap().label,
        "Extra data (1inch tracking)"
    );
    assert_eq!(d.details.last().unwrap().value, "0x4e5bdafc");
    assert_eq!(d.fields[2].value, "12 USDT");
    let d = show("real_1inch5_swap_tag_4e5bdafc");
    assert_eq!(detail(&d, "Extra data (1inch tracking)"), "0x4e5bdafc");
    assert_eq!(
        detail(&show("real_1inch6_swap"), "Extra data (1inch tracking)"),
        "0x854edd14"
    );
    assert_eq!(
        detail(&show("real_1inch5_swap"), "Extra data (1inch tracking)"),
        "0xbf6c8c4a"
    );

    // Without the tag the same call renders without the detail; any other
    // amount of trailing data is refused.
    let v = vector("real_1inch6_swap_tag_4e5bdafc");
    let bare = &v.data[..v.data.len() - 4];
    let d = describe(56, &v, bare).unwrap();
    assert!(d
        .details
        .iter()
        .all(|x| x.label != "Extra data (1inch tracking)"));
    for extra in [
        &[0x4e][..],
        &[1, 2, 3],
        &[1, 2, 3, 4, 5],
        &[0; 8],
        &[0; 32],
        &[0; 36],
    ] {
        let mut data = bare.to_vec();
        data.extend_from_slice(extra);
        assert!(
            matches!(
                describe(56, &v, &data),
                Err(BunkerError::CannotDisplay { .. })
            ),
            "{} extra bytes",
            extra.len()
        );
    }
}

#[test]
fn trailing_calldata_is_refused_elsewhere() {
    for n in [
        "real_v2router_swapExactTokensForTokensFot",
        "real_swaprouter_exactInput",
        "real_smartrouter_exactInputSingle",
        "real_smartrouter_multicall_deadline_exactInputSingle",
        "real_wbnb_withdraw",
        "real_wbnb_deposit",
        "real_usdt_transferFrom",
        "real_usdt_increaseAllowance",
        "real_ur_infinity_0805",
        "real_ur_v3_0a000c",
    ] {
        let v = vector(n);
        for extra in [&[0x4e, 0x5b, 0xda, 0xfc][..], &[0; 32]] {
            let mut data = v.data.clone();
            data.extend_from_slice(extra);
            match describe(56, &v, &data) {
                Err(BunkerError::CannotDisplay { message }) => {
                    assert!(message.contains("canonical"), "{n}: {message}")
                }
                other => panic!("{n}: {other:?}"),
            }
        }
    }
}

#[test]
fn other_chains_are_refused() {
    for n in [
        "real_v2router_swapExactTokensForTokensFot",
        "real_swaprouter_exactInput",
        "real_smartrouter_exactInputSingle",
        "real_smartrouter_multicall_deadline_exactInputSingle",
        "real_wbnb_deposit",
        "real_ur_infinity_0805",
        "real_ur_v3_0a000c",
        "real_1inch6_swap_tag_4e5bdafc",
    ] {
        let v = vector(n);
        // PancakeSwap's v3 SwapRouter has the same address on chain 97, so
        // only there is a chain-56 call to it also a chain-97 one.
        // There its mainnet tokens are unknown: no chain-56 symbol leaks.
        let chains: &[u64] = if n == "real_swaprouter_exactInput" {
            let d = describe(97, &v, &v.data).unwrap();
            let text: Vec<&str> = d
                .fields
                .iter()
                .chain(&d.details)
                .map(|f| f.value.as_str())
                .collect();
            assert!(text.iter().any(|t| t.contains("unknown token")), "{text:?}");
            assert!(
                !text
                    .iter()
                    .any(|t| t.contains("USDT") || t.contains("WBNB") || t.contains("BTCB")),
                "{text:?}"
            );
            &[1]
        } else {
            &[97, 1]
        };
        for &chain in chains {
            assert!(
                matches!(
                    describe(chain, &v, &v.data),
                    Err(BunkerError::CannotDisplay { .. })
                ),
                "{n} on {chain}"
            );
        }
    }
}

#[test]
#[ignore]
fn dump() {
    for line in VECTORS
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
    {
        let name = line.split_whitespace().next().unwrap();
        let v = vector(name);
        match describe(56, &v, &v.data) {
            Ok(d) => {
                println!("== {name}: {}", d.title);
                for f in &d.fields {
                    println!("   F {} = {}", f.label, f.value);
                }
                for f in &d.details {
                    println!("   D {} = {}", f.label, f.value);
                }
                for w in &d.warnings {
                    println!("   W {w}");
                }
            }
            Err(e) => println!("== {name}: REFUSED {e}"),
        }
    }
}
