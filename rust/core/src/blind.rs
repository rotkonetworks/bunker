//! Blind signing: the review of a transaction whose calldata no handler or
//! descriptor recognises, built only when the caller passes
//! `allow_blind = true`.
//!
//! Only [`crate::display::Dispatch::NoHandler`] gets here. Everything else
//! about the transaction has passed the same checks as any other (request,
//! chain, account, path, RLP, fees), and the review shows what Bunker can
//! still verify: the contract and what it is known as, the BNB sent, the
//! fee, the nonce, the calldata length, its selector (with a name if the
//! small table below knows it) and a fingerprint of the calldata.

use crate::display::{Call, FieldKind, ReviewField};
use crate::error::Result;
use crate::keys::{checksum_address, keccak256};

/// Shown above everything else on a blind review.
pub const BLIND_NOTICE: &str =
    "Bunker cannot read this transaction. If your computer or wallet is compromised, \
                                signing this can lose everything in this account.";

/// Title of a blind review.
pub const BLIND_TITLE: &str = "Blind contract call";

/// Function signatures Bunker can name from a selector. The selector is
/// keccak256 of the signature, computed here, never typed in. A name is a
/// guess: any contract can give any function any selector.
const SELECTOR_TABLE: &[(&str, Option<&str>)] = &[
    (
        "setApprovalForAll(address,bool)",
        Some(
            "If this is setApprovalForAll, it lets the operator take every NFT this account holds in that \
             collection.",
        ),
    ),
    ("safeTransferFrom(address,address,uint256)", None),
    ("safeTransferFrom(address,address,uint256,bytes)", None),
    ("safeTransferFrom(address,address,uint256,uint256,bytes)", None),
    (
        "safeBatchTransferFrom(address,address,uint256[],uint256[],bytes)",
        None,
    ),
    (
        "permit(address,address,uint256,uint256,uint8,bytes32,bytes32)",
        Some("If this is permit, it grants a token allowance like an approval."),
    ),
    (
        "transferOwnership(address)",
        Some("If this is transferOwnership, it hands control of the contract to another address."),
    ),
    ("deposit()", None),
    ("deposit(uint256)", None),
    ("withdraw(uint256)", None),
    ("withdraw()", None),
    ("stake(uint256)", None),
    ("unstake(uint256)", None),
    ("claim()", None),
    ("harvest(uint256)", None),
    ("mint(uint256)", None),
    ("multicall(bytes[])", None),
    ("multicall(uint256,bytes[])", None),
    ("execute(bytes,bytes[])", None),
    ("execute(bytes,bytes[],uint256)", None),
    ("swapExactTokensForTokens(uint256,uint256,address[],address,uint256)", None),
    ("swapExactETHForTokens(uint256,address[],address,uint256)", None),
    ("swapExactTokensForETH(uint256,uint256,address[],address,uint256)", None),
];

/// The table's signature for `selector`, with its extra warning.
pub fn function_name(selector: [u8; 4]) -> Option<(&'static str, Option<&'static str>)> {
    SELECTOR_TABLE
        .iter()
        .find(|(sig, _)| keccak256(sig.as_bytes())[..4] == selector)
        .copied()
}

/// First 8 hex digits of keccak256(calldata): short enough to compare with
/// what a dApp or block explorer shows for the same calldata.
pub fn calldata_fingerprint(data: &[u8]) -> String {
    keccak256(data)[..4]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What the contract at `call.to` is known as: a token (built-in or signed
/// list), a protocol with a descriptor or router, or nothing.
fn contract_kind(call: &Call) -> Result<String> {
    if let Some(t) = call.tokens.info(call.chain_id, &call.to) {
        return Ok(format!("Known token: {}{}", t.symbol, t.source_note()));
    }
    if let Some(n) = crate::universal_router::router_name(call.chain_id, &call.to) {
        return Ok(format!("Known protocol: {n}"));
    }
    if let Some(p) = crate::erc7730::protocol_at(call.chain_id, &call.to)? {
        return Ok(format!("Known protocol: {p}"));
    }
    Ok("Unknown contract".into())
}

/// The action fields and warnings of a blind review (before the BNB value,
/// fee and nonce fields, which the caller adds as for any transaction).
/// `call.data` is at least 4 bytes (checked by the dispatch).
pub fn describe(call: &Call) -> Result<(Vec<ReviewField>, Vec<String>)> {
    let sel = call.selector();
    let sel_hex: String = sel.iter().map(|b| format!("{b:02x}")).collect();
    let mut warnings = Vec::new();
    let function = match function_name(sel) {
        Some((sig, warning)) => {
            warnings.extend(warning.map(String::from));
            format!(
                "0x{sel_hex} {sig} (guessed from the selector; the contract may do something else)"
            )
        }
        None => format!("0x{sel_hex} (not in Bunker's table)"),
    };
    let fields = vec![
        ReviewField::new("Contract", checksum_address(&call.to), FieldKind::Address),
        ReviewField::new("Contract is", contract_kind(call)?, FieldKind::Raw),
        ReviewField::new("Function", function, FieldKind::Raw),
        ReviewField::new(
            "Calldata length",
            format!("{} bytes", call.data.len()),
            FieldKind::Raw,
        ),
        ReviewField::new(
            "Calldata fingerprint",
            calldata_fingerprint(call.data),
            FieldKind::Raw,
        ),
    ];
    warnings.extend(call.tokens.take_warnings());
    Ok((fields, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_selectors_are_the_known_ones() {
        // Well-known selectors, from the ERC-721 and Uniswap v2 interfaces.
        let known = [
            ([0xa2, 0x2c, 0xb4, 0x65], "setApprovalForAll(address,bool)"),
            (
                [0x42, 0x84, 0x2e, 0x0e],
                "safeTransferFrom(address,address,uint256)",
            ),
            ([0xd0, 0xe3, 0x0d, 0xb0], "deposit()"),
            ([0xac, 0x96, 0x50, 0xd8], "multicall(bytes[])"),
        ];
        for (sel, sig) in known {
            assert_eq!(function_name(sel).unwrap().0, sig);
        }
        assert!(function_name([0x12, 0x34, 0x56, 0x78]).is_none());
        // No two entries share a selector.
        for (i, (a, _)) in SELECTOR_TABLE.iter().enumerate() {
            for (b, _) in &SELECTOR_TABLE[i + 1..] {
                assert_ne!(keccak256(a.as_bytes())[..4], keccak256(b.as_bytes())[..4]);
            }
        }
    }

    #[test]
    fn fingerprint_is_eight_hex_digits_of_keccak() {
        // keccak256("") = c5d24601...
        assert_eq!(calldata_fingerprint(&[]), "c5d24601");
        assert_eq!(calldata_fingerprint(&[1, 2, 3, 4]).len(), 8);
    }
}
