//! ERC-7730 clear signing through `display::describe_call`.
//!
//! Calldata comes from `erc7730_vectors.txt`: real transactions from the
//! registry's own test files and calls encoded with Foundry's `cast calldata`.
//! Neither was produced by this crate's ABI encoder.

use bigner_core::display::{describe_call, Call, CallDisplay, FieldKind};
use bigner_core::uint::U256;
use bigner_core::BignerError;

const VECTORS: &str = include_str!("erc7730_vectors.txt");
const FROM: [u8; 20] = [0xaa; 20];

struct Vector {
    to: [u8; 20],
    value: U256,
    data: Vec<u8>,
}

fn unhex(s: &str) -> Vec<u8> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn vector(name: &str) -> Vector {
    let line = VECTORS
        .lines()
        .find(|l| l.split_whitespace().next() == Some(name))
        .unwrap_or_else(|| panic!("no vector {name}"));
    let p: Vec<&str> = line.split_whitespace().collect();
    let to: [u8; 20] = unhex(p[1]).try_into().unwrap();
    let value = U256::from_be_slice(&p[2].parse::<u128>().unwrap().to_be_bytes()).unwrap();
    Vector { to, value, data: unhex(p[3]) }
}

fn describe_at(chain_id: u64, to: [u8; 20], v: &Vector, data: &[u8]) -> Result<CallDisplay, BignerError> {
    describe_call(&Call { chain_id, from: FROM, to, value: v.value, data })
}

fn show(name: &str) -> CallDisplay {
    let v = vector(name);
    describe_at(56, v.to, &v, &v.data).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn refused(name: &str) -> String {
    let v = vector(name);
    match describe_at(56, v.to, &v, &v.data) {
        Err(BignerError::CannotDisplay { message }) => message,
        other => panic!("{name}: expected CannotDisplay, got {other:?}"),
    }
}

/// (label, value) pairs, for compact assertions.
fn pairs(d: &CallDisplay) -> Vec<(String, String)> {
    d.fields.iter().map(|f| (f.label.clone(), f.value.clone())).collect()
}

fn assert_fields(d: &CallDisplay, want: &[(&str, &str)]) {
    let got = pairs(d);
    let want: Vec<(String, String)> = want.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    assert_eq!(got, want);
}

// ---- Ondo Global Markets ------------------------------------------------------

#[test]
fn ondo_limit_orders() {
    let d = show("registry_ondo_limit_buy_enlvon");
    assert_eq!(d.title, "Limit Buy GM Token");
    assert_fields(
        &d,
        &[
            ("Protocol", "Ondo Finance"),
            ("Contract", "GM Token Limit Order 0x96b525B1a93f31E65F4aAf18C53842eD28525D48"),
            ("GM Token", "ENLVon 0x5A9D924FC336A5EC8cf3B1909aA660533B50b015"),
            ("Spend Amount", "105 USDT"),
            ("Max Price", "0.80250155914148666 USD"),
            ("Order Expires", "2026-05-13 13:37:07 UTC"),
        ],
    );
    assert!(d.warnings.is_empty());

    let d = show("registry_ondo_limit_sell_slvon");
    assert_eq!(d.title, "Limit Sell GM Token");
    assert_eq!(d.fields[2].value, "10 SLVon");
    assert_eq!(d.fields[2].kind, FieldKind::TokenAmount);
    assert_eq!(d.fields[3].value, "USDT 0x55d398326f99059fF775485246999027B3197955");
    assert_eq!(d.fields[4].value, "79.475236067605668018 USD");

    let d = show("cast_ondo_buy_msfton");
    assert_eq!(d.fields[2].value, "MSFTon 0x6Bfe75D1ad432050eA973C3A3DcD88F02e2444C3");
    assert_eq!(d.fields[3].value, "250 USDT");
    assert_eq!(d.fields[4].value, "512.34 USD");
    assert_eq!(d.fields[5].value, "2026-01-01 00:00:00 UTC");

    let d = show("registry_ondo_cancel_order");
    assert_eq!(d.title, "Cancel Limit Order");
    assert_eq!(d.fields[2], bigner_core::ReviewField::new("Order ID", "3903", FieldKind::Raw));
}

#[test]
fn ondo_mint_and_redeem() {
    let d = show("registry_ondo_mint_googlon");
    assert_eq!(d.title, "Mint GM Token");
    assert_fields(
        &d,
        &[
            ("Protocol", "Ondo Finance"),
            ("Contract", "GM Token Manager 0x91f8Aff3738825e8eB16FC6f6b1A7A4647bDB299"),
            ("GM Token", "GOOGLon 0x091FC7778e6932d4009B087B191D1EE3bac5729A"),
            ("GM Token Amount", "3.109258722681446 GOOGLon"),
            ("Deposit Amount", "1237.91960356619998169 USDT"),
            ("Quote Expires", "2026-05-13 15:05:33 UTC"),
        ],
    );
    let d = show("registry_ondo_redeem_slvon");
    assert_eq!(d.title, "Redeem GM Token");
    assert_eq!(d.fields[3].value, "1.0208 SLVon");
    assert_eq!(d.fields[4], bigner_core::ReviewField::new("Min Receive Amount", "81.751666303999999999 USDT", FieldKind::TokenAmount));
}

// ---- routers ----------------------------------------------------------------

#[test]
fn oneinch() {
    // Native BNB in (0xEeee... placeholder), TSLAx out, other receiver.
    let d = show("cast_1inch6_bnb_to_tslax");
    assert_eq!(d.title, "Swap");
    assert_fields(
        &d,
        &[
            ("Protocol", "1inch Network"),
            ("Contract", "AggregationRouterV6 0x111111125421cA6dc452d289314280a0f8842A65"),
            ("Amount to Send", "0.5 BNB"),
            ("Minimum to Receive", "1.25 TSLAx"),
            ("Beneficiary", "0x2222222222222222222222222222222222222222"),
        ],
    );
    assert_eq!(d.fields[4].kind, FieldKind::Address);

    let d = show("registry_1inch_v6_cancel_order");
    assert_eq!(d.title, "Cancel limit orders");

    // Ethereum tokens replayed on BSC are unknown: raw units plus the address.
    let d = show("registry_1inch_v5_swap");
    assert_eq!(
        d.fields[2].value,
        "17000000 raw units of unknown token 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"
    );
    assert_eq!(d.warnings.len(), 2);
    assert!(d.warnings[0].contains("0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48"));
}

#[test]
fn kyberswap_receiver_zero_is_sender() {
    let d = show("registry_kyberswap_swap_to_sender");
    assert_eq!(d.title, "Swap");
    assert_eq!(d.fields[0].value, "KyberSwap");
    let last = d.fields.last().unwrap();
    assert_eq!(last.label, "Beneficiary");
    assert_eq!(last.value, "0xaAaAaAaaAaAaAaaAaAAAAAAAAaaaAaAaAaaAaaAa (this account)");
}

#[test]
fn paraswap() {
    // v5 swapOnUniswap: token paths are path.[0] and path.[-1].
    let d = show("cast_paraswap5_usdt_to_aaplx");
    assert_fields(
        &d,
        &[
            ("Protocol", "Velora"),
            ("Contract", "AugustusSwapperV5 0xDEF171Fe48CF0115B1d80b88dc8eAB59176FEe57"),
            ("Amount to Send", "1000 USDT"),
            ("Receive before fees", "3.9 AAPLx"),
        ],
    );
    // v6.2: fields inside a group, native currency out.
    let d = show("registry_paraswap_v62_swap_out_native");
    assert_eq!(d.fields[0].value, "Velora");
    assert_eq!(d.fields[3], bigner_core::ReviewField::new("Amount to Receive", "1.18 BNB", FieldKind::TokenAmount));
    assert_eq!(d.fields[4].value, "0xaAaAaAaaAaAaAaaAaAAAAAAAAaaaAaAaAaaAaaAa (this account)");
}

#[test]
fn permit2_threshold() {
    let d = show("cast_permit2_usdt_unlimited");
    assert_eq!(d.title, "Approve through Permit2");
    assert_eq!(d.fields[0].value, "Uniswap");
    assert_eq!(d.fields[2].value, "0x3333333333333333333333333333333333333333");
    assert_eq!(d.fields[3].value, "Unlimited USDT (0x55d398326f99059fF775485246999027B3197955)");
    assert_eq!(d.fields[4].value, "2026-01-01 00:00:00 UTC");
    // Unknown token above the threshold: message plus address, no symbol.
    let d = show("registry_permit2_unlimited");
    assert_eq!(d.fields[3].value, "Unlimited (unknown token 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48)");
}

// ---- refusals -----------------------------------------------------------------

#[test]
fn refuses_wrong_chain() {
    let v = vector("registry_ondo_mint_googlon");
    for chain in [1, 97, 137] {
        let e = describe_at(chain, v.to, &v, &v.data).unwrap_err();
        assert!(matches!(e, BignerError::CannotDisplay { .. }), "chain {chain}");
    }
}

#[test]
fn refuses_wrong_contract() {
    let v = vector("registry_ondo_mint_googlon");
    // The Ethereum deployment of the same contract is not bound on chain 56.
    let eth: [u8; 20] = unhex("2c158bc456e027b2affccadf1bdbd9f5fc4c5c8c").try_into().unwrap();
    for to in [eth, [0x11; 20]] {
        let e = describe_at(56, to, &v, &v.data).unwrap_err();
        assert!(e.message().contains("function 0x445df08b"), "{e}");
    }
}

#[test]
fn refuses_unknown_selector_on_known_contract() {
    let v = vector("registry_ondo_mint_googlon");
    let mut data = v.data.clone();
    data[..4].copy_from_slice(&[0xde, 0xad, 0xbe, 0xef]);
    let e = describe_at(56, v.to, &v, &data).unwrap_err();
    assert!(matches!(e, BignerError::CannotDisplay { .. }));
    assert!(e.message().contains("0xdeadbeef"));
}

#[test]
fn refuses_unsupported_format_and_path() {
    // permitAndCall shows nested calldata: refused as a whole.
    assert!(refused("registry_1inch_v6_permit_and_call").contains("format calldata is not supported"));
    // 1inch V6 unoswap reads the token from a byte slice of a uint256.
    let mut data = vec![0x83, 0x80, 0x0a, 0x8e];
    data.extend([0u8; 128]);
    let v = vector("registry_1inch_v6_cancel_order");
    let e = describe_at(56, v.to, &v, &data).unwrap_err();
    assert!(e.message().contains("slice"), "{e}");
}

#[test]
fn refuses_malformed_tuple() {
    let v = vector("registry_ondo_mint_googlon");
    // Word 3 of the quote tuple is the asset address: dirty its high bytes.
    let mut data = v.data.clone();
    data[4 + 3 * 32] = 1;
    assert!(matches!(describe_at(56, v.to, &v, &data), Err(BignerError::CannotDisplay { .. })));
    // Point the `signature` offset past the end.
    let mut data = v.data.clone();
    data[4 + 9 * 32 + 31] = 0xff;
    data[4 + 9 * 32 + 30] = 0xff;
    assert!(matches!(describe_at(56, v.to, &v, &data), Err(BignerError::CannotDisplay { .. })));
    // Cut short in the middle of the tuple.
    assert!(matches!(describe_at(56, v.to, &v, &v.data[..4 + 5 * 32]), Err(BignerError::CannotDisplay { .. })));
}

#[test]
fn refuses_trailing_calldata() {
    let v = vector("cast_ondo_buy_msfton");
    for extra in [&[0u8][..], &[0u8; 32][..]] {
        let mut data = v.data.clone();
        data.extend_from_slice(extra);
        let e = describe_at(56, v.to, &v, &data).unwrap_err();
        assert!(e.message().contains("canonical"), "{e}");
    }
    // A real 1inch API swap carries a 4-byte tracking suffix: refused too.
    assert!(refused("registry_1inch_v6_swap_with_suffix").contains("canonical"));
}

#[test]
fn paraswap_megaswap_deep_nesting() {
    // megaSwap nests tuples and arrays nine levels deep; the token out is
    // data.path.[0].path.[-1].to.
    let d = show("cast_paraswap5_megaswap_usdt_to_tslax");
    assert_eq!(d.fields[2].value, "2000 USDT");
    assert_eq!(d.fields[3].value, "7 TSLAx");
    assert_eq!(d.fields[4].value, "0x4444444444444444444444444444444444444444");
}
