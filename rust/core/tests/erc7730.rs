//! ERC-7730 clear signing through `display::describe_call`.
//!
//! Calldata comes from `erc7730_vectors.txt`: real transactions from the
//! registry's own test files and calls encoded with Foundry's `cast calldata`.
//! Neither was produced by this crate's ABI encoder.

use bunker_core::abi::{self, AbiValue as V};
use bunker_core::display::{describe_call, Call, CallDisplay, FieldKind, Tokens};
use bunker_core::erc7730;
use bunker_core::uint::U256;
use bunker_core::BunkerError;

const VECTORS: &str = include_str!("erc7730_vectors.txt");
const FROM: [u8; 20] = [0xaa; 20];

struct Vector {
    to: [u8; 20],
    value: U256,
    data: Vec<u8>,
}

fn unhex(s: &str) -> Vec<u8> {
    let s = s.strip_prefix("0x").unwrap_or(s);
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
    Vector {
        to,
        value,
        data: unhex(p[3]),
    }
}

fn describe_at(
    chain_id: u64,
    to: [u8; 20],
    v: &Vector,
    data: &[u8],
) -> Result<CallDisplay, BunkerError> {
    describe_call(&Call {
        chain_id,
        from: FROM,
        to,
        value: v.value,
        data,
        tokens: &Tokens::builtin(),
    })
}

fn show(name: &str) -> CallDisplay {
    let v = vector(name);
    describe_at(56, v.to, &v, &v.data).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn refused(name: &str) -> String {
    let v = vector(name);
    match describe_at(56, v.to, &v, &v.data) {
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
    let got = pairs(d);
    let want: Vec<(String, String)> = want
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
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
            (
                "Contract",
                "GM Token Limit Order 0x96b525B1a93f31E65F4aAf18C53842eD28525D48",
            ),
            (
                "GM Token",
                "ENLVon 0x5A9D924FC336A5EC8cf3B1909aA660533B50b015",
            ),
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
    assert_eq!(
        d.fields[3].value,
        "USDT 0x55d398326f99059fF775485246999027B3197955"
    );
    assert_eq!(d.fields[4].value, "79.475236067605668018 USD");

    let d = show("cast_ondo_buy_msfton");
    assert_eq!(
        d.fields[2].value,
        "MSFTon 0x6Bfe75D1ad432050eA973C3A3DcD88F02e2444C3"
    );
    assert_eq!(d.fields[3].value, "250 USDT");
    assert_eq!(d.fields[4].value, "512.34 USD");
    assert_eq!(d.fields[5].value, "2026-01-01 00:00:00 UTC");

    let d = show("registry_ondo_cancel_order");
    assert_eq!(d.title, "Cancel Limit Order");
    assert_eq!(
        d.fields[2],
        bunker_core::ReviewField::new("Order ID", "3903", FieldKind::Raw)
    );
}

#[test]
fn ondo_mint_and_redeem() {
    let d = show("registry_ondo_mint_googlon");
    assert_eq!(d.title, "Mint GM Token");
    assert_fields(
        &d,
        &[
            ("Protocol", "Ondo Finance"),
            (
                "Contract",
                "GM Token Manager 0x91f8Aff3738825e8eB16FC6f6b1A7A4647bDB299",
            ),
            (
                "GM Token",
                "GOOGLon 0x091FC7778e6932d4009B087B191D1EE3bac5729A",
            ),
            ("GM Token Amount", "3.109258722681446 GOOGLon"),
            ("Deposit Amount", "1237.91960356619998169 USDT"),
            ("Quote Expires", "2026-05-13 15:05:33 UTC"),
        ],
    );
    let d = show("registry_ondo_redeem_slvon");
    assert_eq!(d.title, "Redeem GM Token");
    assert_eq!(d.fields[3].value, "1.0208 SLVon");
    assert_eq!(
        d.fields[4],
        bunker_core::ReviewField::new(
            "Min Receive Amount",
            "81.751666303999999999 USDT",
            FieldKind::TokenAmount
        )
    );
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
            (
                "Contract",
                "AggregationRouterV6 0x111111125421cA6dc452d289314280a0f8842A65",
            ),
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
    assert_eq!(
        last.value,
        "0xaAaAaAaaAaAaAaaAaAAAAAAAAaaaAaAaAaaAaaAa (this account)"
    );
    // Hidden arguments are listed; empty fee lists carry no fee warning.
    let labels: Vec<&str> = d.details.iter().map(|f| f.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "execution.callTarget",
            "execution.approveTarget",
            "execution.targetData",
            "execution.desc.srcReceivers[0]",
            "execution.desc.srcAmounts[0]",
            "execution.desc.feeReceivers",
            "execution.desc.feeAmounts",
            "execution.desc.flags",
            "execution.desc.permit",
            "execution.clientData",
        ]
    );
    assert_eq!(
        d.details[1].value,
        "0x0000000000000000000000000000000000000000 (zero address)"
    );
    assert_eq!(d.details[5].value, "empty list");
    assert!(
        d.details[9].value.ends_with(" bytes, first 128 shown)"),
        "{}",
        d.details[9].value
    );
    assert!(
        d.warnings.iter().all(|w| !w.contains("fee")),
        "{:?}",
        d.warnings
    );
}

#[test]
fn paraswap() {
    // v5 swapOnUniswap: token paths are path.[0] and path.[-1].
    let d = show("cast_paraswap5_usdt_to_aaplx");
    assert_fields(
        &d,
        &[
            ("Protocol", "Velora"),
            (
                "Contract",
                "AugustusSwapperV5 0xDEF171Fe48CF0115B1d80b88dc8eAB59176FEe57",
            ),
            ("Amount to Send", "1000 USDT"),
            ("Receive before fees", "3.9 AAPLx"),
        ],
    );
    // v6.2: fields inside a group, native currency out.
    let d = show("registry_paraswap_v62_swap_out_native");
    assert_eq!(d.fields[0].value, "Velora");
    assert_eq!(
        d.fields[3],
        bunker_core::ReviewField::new("Amount to Receive", "1.18 BNB", FieldKind::TokenAmount)
    );
    assert_eq!(
        d.fields[4].value,
        "0xaAaAaAaaAaAaAaaAaAAAAAAAAaaaAaAaAaaAaaAa (this account)"
    );
}

/// Reviewer PoC `paraswap`: AugustusSwapper v5 simpleSwap with a partner and
/// a 0xffffffff feePercent used to show neither. Every argument now appears,
/// the fee arguments are warned about, and the zero beneficiary (the
/// descriptor declares no sender placeholder) is labelled as such.
#[test]
fn paraswap_v5_fee_arguments_are_shown_and_warned() {
    let d = erc7730::descriptors()
        .unwrap()
        .iter()
        .find(|d| d.file.contains("AugustusSwapper-v5"))
        .unwrap();
    let f = d
        .functions
        .iter()
        .find(|f| f.key.starts_with("simpleSwap("))
        .unwrap();
    let usdt: [u8; 20] = unhex("55d398326f99059ff775485246999027b3197955")
        .try_into()
        .unwrap();
    let wbnb: [u8; 20] = unhex("bb4cdb9cbd36b01bd1cbaebf2de08d9173bc095c")
        .try_into()
        .unwrap();
    let mut uuid = vec![0u8; 16];
    uuid[0] = 1;
    let tuple = V::Tuple(vec![
        V::Address(usdt),
        V::Address(wbnb),
        V::Uint(U256::from_u64(1_000_000_000_000_000_000)),
        V::Uint(U256::from_u64(1_000_000_000_000_000)),
        V::Uint(U256::from_u64(2_000_000_000_000_000)),
        V::Array(vec![]),
        V::Bytes(vec![]),
        V::Array(vec![]),
        V::Array(vec![]),
        V::Address([0; 20]),
        V::Address([0xba; 20]),
        V::Uint(U256::from_u64(0xffff_ffff)),
        V::Bytes(vec![]),
        V::Uint(U256::from_u64(1)),
        V::FixedBytes(uuid),
    ]);
    let mut data = f.selector.to_vec();
    data.extend(abi::encode(&[tuple]));
    let v = Vector {
        to: d.deployments[0].1,
        value: U256::ZERO,
        data: data.clone(),
    };
    let r = describe_at(56, v.to, &v, &data).unwrap();
    assert_fields(
        &r,
        &[
            ("Protocol", "Velora"),
            (
                "Contract",
                "AugustusSwapperV5 0xDEF171Fe48CF0115B1d80b88dc8eAB59176FEe57",
            ),
            ("Amount to Send", "1 USDT"),
            ("Receive before fees", "0.001 WBNB"),
            (
                "Beneficiary",
                "0x0000000000000000000000000000000000000000 (zero address)",
            ),
        ],
    );
    let partner = bunker_core::keys::checksum_address(&[0xba; 20]);
    let details: Vec<(String, String)> = r
        .details
        .iter()
        .map(|f| (f.label.clone(), f.value.clone()))
        .collect();
    let want: Vec<(String, String)> = [
        ("data.expectedAmount", "2000000000000000".to_string()),
        ("data.callees", "empty list".into()),
        ("data.exchangeData", "empty (0 bytes)".into()),
        ("data.startIndexes", "empty list".into()),
        ("data.values", "empty list".into()),
        ("data.partner", partner.clone()),
        ("data.feePercent", "4294967295".into()),
        ("data.permit", "empty (0 bytes)".into()),
        ("data.deadline", "1".into()),
        ("data.uuid", "0x01000000000000000000000000000000".into()),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.clone()))
    .collect();
    assert_eq!(details, want);
    assert_eq!(
        r.warnings,
        [
            format!("This transaction may pay a fee to {partner} (data.partner)."),
            "This transaction sets a fee: data.feePercent is 4294967295.".to_string(),
        ]
    );
}

/// Velora v6.2 hides partnerAndFee (visible: never): it is listed and warned.
#[test]
fn paraswap_v62_partner_and_fee() {
    let d = show("registry_paraswap_v62_swap_out_native");
    let pf = d
        .details
        .iter()
        .find(|f| f.label == "partnerAndFee")
        .unwrap();
    assert!(pf.value.starts_with(
        "3907842331013872389743481879228541367476454115416563821959528835011651305472"
    ));
    assert!(
        d.warnings
            .iter()
            .any(|w| w.starts_with("This transaction sets a partner fee: partnerAndFee is 39078")),
        "{:?}",
        d.warnings
    );
    assert_eq!(
        d.details
            .iter()
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>(),
        [
            "executor",
            "swapData.quotedAmount",
            "swapData.metadata",
            "partnerAndFee",
            "permit",
            "executorData"
        ]
    );
}

#[test]
fn permit2_threshold() {
    let d = show("cast_permit2_usdt_unlimited");
    assert_eq!(d.title, "Approve through Permit2");
    assert_eq!(d.fields[0].value, "Uniswap");
    assert_eq!(
        d.fields[2].value,
        "0x3333333333333333333333333333333333333333"
    );
    assert_eq!(
        d.fields[3].value,
        "Unlimited USDT (0x55d398326f99059fF775485246999027B3197955)"
    );
    assert_eq!(d.fields[4].value, "2026-01-01 00:00:00 UTC");
    assert_eq!(d.warnings, [THRESHOLD_HIT]);
    assert!(d.details.is_empty());
    // Unknown token above the threshold: message plus address, no symbol.
    let d = show("registry_permit2_unlimited");
    assert_eq!(
        d.fields[3].value,
        "Unlimited (unknown token 0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48)"
    );
    assert_eq!(d.warnings[0], THRESHOLD_HIT);
}

const THRESHOLD_HIT: &str =
    "Amount is shown as \"Unlimited\": the amount is at or above the descriptor's threshold for an unlimited amount.";

/// Reviewer PoC `approve` (Permit2 cases): one below the threshold used to
/// show ~1.46e30 USDT with no warning, the threshold itself had no warning,
/// and the uint48 maximum expiration showed as "not a date".
#[test]
fn permit2_near_unlimited_and_never_expiring() {
    let d = erc7730::descriptors()
        .unwrap()
        .iter()
        .find(|d| d.file.contains("Permit2"))
        .unwrap();
    let f = d
        .functions
        .iter()
        .find(|f| f.key.starts_with("approve("))
        .unwrap();
    let usdt: [u8; 20] = unhex("55d398326f99059ff775485246999027b3197955")
        .try_into()
        .unwrap();
    let render = |amount: [u8; 20]| {
        let mut data = f.selector.to_vec();
        data.extend(abi::encode(&[
            V::Address(usdt),
            V::Address([0x66; 20]),
            V::Uint(U256::from_be_slice(&amount).unwrap()),
            V::Uint(U256::from_u64((1 << 48) - 1)),
        ]));
        let v = Vector {
            to: d.deployments[0].1,
            value: U256::ZERO,
            data: data.clone(),
        };
        describe_at(56, v.to, &v, &data).unwrap()
    };
    let mut below = [0xffu8; 20];
    below[19] = 0xfe;
    let r = render(below);
    assert_eq!(
        r.fields[3].value,
        "1461501637330902918203684832716.283019655932542974 USDT"
    );
    assert_eq!(
        r.warnings,
        ["Amount: the amount is near-unlimited, far more than any real balance."]
    );
    assert_eq!(
        r.fields[4].value,
        "never expires (281474976710655, the uint48 maximum)"
    );
    let r = render([0xff; 20]);
    assert_eq!(
        r.fields[3].value,
        "Unlimited USDT (0x55d398326f99059fF775485246999027B3197955)"
    );
    assert_eq!(r.warnings, [THRESHOLD_HIT]);
}

/// Reviewer PoC `sel`: the ERC-20 handler runs first, so a descriptor
/// function with the transfer or approve selector would never be shown.
#[test]
fn no_descriptor_function_shadows_erc20() {
    for d in erc7730::descriptors().unwrap() {
        for f in &d.functions {
            assert!(
                f.selector != [0xa9, 0x05, 0x9c, 0xbb] && f.selector != [0x09, 0x5e, 0xa7, 0xb3],
                "{} {}",
                d.file,
                f.key
            );
        }
    }
}

// ---- refusals -----------------------------------------------------------------

#[test]
fn refuses_wrong_chain() {
    let v = vector("registry_ondo_mint_googlon");
    for chain in [1, 97, 137] {
        let e = describe_at(chain, v.to, &v, &v.data).unwrap_err();
        // No descriptor binds this contract on that chain: no handler, so
        // only blind signing could take it (and the request check refuses
        // chains other than 56 and 97 before any handler runs).
        assert!(
            matches!(e, BunkerError::NeedsBlindSigning { .. }),
            "chain {chain}"
        );
    }
}

#[test]
fn refuses_wrong_contract() {
    let v = vector("registry_ondo_mint_googlon");
    // The Ethereum deployment of the same contract is not bound on chain 56.
    let eth: [u8; 20] = unhex("2c158bc456e027b2affccadf1bdbd9f5fc4c5c8c")
        .try_into()
        .unwrap();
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
    // A known contract but no descriptor function: no handler matched.
    assert!(matches!(e, BunkerError::NeedsBlindSigning { .. }));
    assert!(e.message().contains("0xdeadbeef"));
}

#[test]
fn refuses_unsupported_format_and_path() {
    // permitAndCall shows nested calldata: refused as a whole.
    assert!(
        refused("registry_1inch_v6_permit_and_call").contains("format calldata is not supported")
    );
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
    assert!(matches!(
        describe_at(56, v.to, &v, &data),
        Err(BunkerError::CannotDisplay { .. })
    ));
    // Point the `signature` offset past the end.
    let mut data = v.data.clone();
    data[4 + 9 * 32 + 31] = 0xff;
    data[4 + 9 * 32 + 30] = 0xff;
    assert!(matches!(
        describe_at(56, v.to, &v, &data),
        Err(BunkerError::CannotDisplay { .. })
    ));
    // Cut short in the middle of the tuple.
    assert!(matches!(
        describe_at(56, v.to, &v, &v.data[..4 + 5 * 32]),
        Err(BunkerError::CannotDisplay { .. })
    ));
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
    // A real 1inch API swap carries a 4-byte tag after the arguments. On the
    // 1inch routers exactly that is accepted and listed; see
    // tests/pancakeswap.rs (oneinch_api_tag) for the refusals.
    let d = show("registry_1inch_v6_swap_with_suffix");
    let tag = d.details.last().unwrap();
    assert_eq!(
        (tag.label.as_str(), tag.value.as_str()),
        ("Extra data (1inch tracking)", "0x6963f2b1")
    );
}

#[test]
fn paraswap_megaswap_deep_nesting() {
    // megaSwap nests tuples and arrays nine levels deep; the token out is
    // data.path.[0].path.[-1].to.
    let d = show("cast_paraswap5_megaswap_usdt_to_tslax");
    assert_eq!(d.fields[2].value, "2000 USDT");
    assert_eq!(d.fields[3].value, "7 TSLAx");
    assert_eq!(
        d.fields[4].value,
        "0x4444444444444444444444444444444444444444"
    );
}
