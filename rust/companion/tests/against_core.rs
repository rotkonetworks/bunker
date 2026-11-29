//! The companion against the real signer (`bunker_core`): pairing, a request
//! the phone reviews and signs, and the signature coming back, each through
//! the same QR strings the camera would carry.

use bunker_companion::{
    checksum_address, qr, ur, Account, Error, SignRequest, Tx, UR_HDKEY, UR_SIGNATURE,
    UR_SIGN_REQUEST,
};
use bunker_core::{keys, request, UrDecoder};

const MN: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
/// the well-known first address of that phrase
const FIRST: &str = "0x9858EfFD232B4033E47d90003D41EC34EcaEda94";
const WBNB_TESTNET: &str = "ae13d989dac2f0debff460ac112a837c89baa7cd";

fn addr(h: &str) -> [u8; 20] {
    hex::decode(h).unwrap().try_into().unwrap()
}

/// Show `cbor` as QR strings and read them back with `dec`, a frame at a time.
fn carry(
    cbor: &[u8],
    ur_type: &'static str,
    fragment: usize,
    mut receive: impl FnMut(&str) -> bool,
) {
    let mut enc = ur::Encoder::new(cbor, ur_type, fragment).unwrap();
    for _ in 0..enc.part_count() * 4 + 4 {
        if receive(&enc.next_part().unwrap()) {
            return;
        }
    }
    panic!("the message never completed");
}

/// Pair by scanning what the phone shows under "Connect to MetaMask / Rabby".
fn pair() -> Account {
    let shown = bunker_core::export_account(MN.into(), 200).unwrap();
    let mut dec = ur::Decoder::new(UR_HDKEY);
    while !dec.receive(&shown.next_part().unwrap()).unwrap().complete {}
    Account::from_hdkey(dec.message().unwrap()).unwrap()
}

/// The phone's side: scan the request, review it, sign, show the signature.
/// This is the path the app takes, review included, so a call Bunker cannot
/// show fails here just as it would on the phone.
fn phone(
    req: &SignRequest,
    fragment: usize,
    testnet: bool,
) -> Result<Vec<u8>, bunker_core::BunkerError> {
    let scanner = UrDecoder::new();
    carry(&req.cbor, UR_SIGN_REQUEST, fragment, |frame| {
        scanner.receive(frame.into()).unwrap().complete
    });
    let scanned = scanner.result().unwrap();
    assert_eq!(scanned.ur_type, UR_SIGN_REQUEST);
    assert_eq!(scanned.cbor, req.cbor);
    let xpub = bunker_core::account_xpub(MN.into()).unwrap();
    bunker_core::sign_request_cbor(MN, &xpub, &scanned.cbor, testnet)
}

/// A minimal RLP reader for the test: the items of one list, as byte strings.
fn rlp_items(raw: &[u8]) -> Vec<Vec<u8>> {
    let (mut at, end) = match raw[0] {
        b @ 0xc0..=0xf7 => (1, 1 + (b - 0xc0) as usize),
        b => {
            let n = (b - 0xf7) as usize;
            let len = raw[1..1 + n]
                .iter()
                .fold(0usize, |a, x| (a << 8) | *x as usize);
            (1 + n, 1 + n + len)
        }
    };
    assert_eq!(end, raw.len());
    let mut out = Vec::new();
    while at < end {
        let b = raw[at];
        let (start, len) = match b {
            0..=0x7f => (at, 1),
            0x80..=0xb7 => (at + 1, (b - 0x80) as usize),
            _ => {
                let n = (b - 0xb7) as usize;
                (
                    at + 1 + n,
                    raw[at + 1..at + 1 + n]
                        .iter()
                        .fold(0usize, |a, x| (a << 8) | *x as usize),
                )
            }
        };
        out.push(raw[start..start + len].to_vec());
        at = start + len;
    }
    out
}

fn minimal(be: &[u8]) -> Vec<u8> {
    be.iter().skip_while(|b| **b == 0).copied().collect()
}

fn legacy_fields(tx: &Tx) -> Vec<Vec<u8>> {
    vec![
        minimal(&tx.nonce.to_be_bytes()),
        minimal(&tx.gas_price.to_be_bytes()),
        minimal(&tx.gas_limit.to_be_bytes()),
        tx.to.to_vec(),
        minimal(&tx.value.to_be_bytes()),
        tx.data.clone(),
    ]
}

/// The six fields of a signed legacy transaction, then v, r, s.
fn signed_fields(raw: &[u8]) -> (Vec<Vec<u8>>, u64, Vec<u8>, Vec<u8>) {
    let items = rlp_items(raw);
    assert_eq!(items.len(), 9);
    let v = items[6].iter().fold(0u64, |a, x| (a << 8) | *x as u64);
    (items[..6].to_vec(), v, items[7].clone(), items[8].clone())
}

/// Who signed: recover over the EIP-155 signing hash, as a node would.
fn sender(tx: &Tx, parity: u8, r: &[u8], s: &[u8]) -> [u8; 20] {
    use k256::ecdsa::{RecoveryId, Signature, VerifyingKey};
    let mut rs = [0u8; 64];
    rs[32 - r.len()..32].copy_from_slice(r);
    rs[64 - s.len()..].copy_from_slice(s);
    let key = VerifyingKey::recover_from_prehash(
        &bunker_companion::keccak256(&tx.unsigned()),
        &Signature::from_slice(&rs).unwrap(),
        RecoveryId::from_byte(parity).unwrap(),
    )
    .unwrap();
    let point = key.to_sec1_point(false);
    bunker_companion::keccak256(&point.as_bytes()[1..])[12..]
        .try_into()
        .unwrap()
}

fn transfer(chain_id: u64) -> Tx {
    Tx {
        chain_id,
        nonce: 7,
        gas_price: 100_000_000,
        gas_limit: 21_000,
        to: addr("00000000000000000000000000000000000000aa"),
        value: 1_500_000_000_000_000_000,
        data: vec![],
    }
}

#[test]
fn pairing_gives_the_phones_addresses() {
    let account = pair();
    let seed = keys::seed_from_phrase(MN).unwrap();
    assert_eq!(
        account.master_fingerprint,
        keys::master_fingerprint(&*seed).unwrap()
    );
    assert_eq!(account.name, "Bunker");
    assert_eq!(checksum_address(&account.address(0).unwrap()), FIRST);
    for i in [0, 1, 4, 1000] {
        assert_eq!(
            account.address(i).unwrap(),
            keys::address_at(&*seed, i).unwrap()
        );
    }
    // a stored pairing reads back the same
    let again = Account::from_hdkey(account.hdkey()).unwrap();
    assert_eq!(again.address(3).unwrap(), account.address(3).unwrap());
}

#[test]
fn pairing_with_one_address_reveals_only_that_address() {
    let xpub = bunker_core::account_xpub(MN.into()).unwrap();
    let seed = keys::seed_from_phrase(MN).unwrap();
    for index in [0, 3] {
        let shown = bunker_core::export_address(xpub.clone(), index).unwrap();
        let mut dec = ur::Decoder::new(UR_HDKEY);
        assert!(dec.receive(&shown).unwrap().complete);
        let account = Account::from_hdkey(dec.message().unwrap()).unwrap();
        assert_eq!(account.only_index(), Some(index));
        assert_eq!(
            account.master_fingerprint,
            keys::master_fingerprint(&*seed).unwrap()
        );
        assert_eq!(
            account.address(index).unwrap(),
            keys::address_at(&*seed, index).unwrap()
        );
        // no other address can be had from it, and the code carries no chain code
        assert!(account.address(index + 1).is_err());
        assert!(SignRequest::new(&account, index + 1, transfer(97), [1; 16], "test").is_err());
        let whole = pair();
        assert!(account.hdkey().len() < whole.hdkey().len() - 32);
        // the phone signs for it like for any other pairing
        let req = SignRequest::new(&account, index, transfer(97), [5; 16], "test").unwrap();
        let signature = phone(&req, 2000, true).unwrap();
        assert!(req.finish(&signature).is_ok());
    }
    assert_eq!(pair().only_index(), None);
}

#[test]
fn a_transfer_is_reviewed_signed_and_assembled() {
    let account = pair();
    for (chain, testnet) in [(56, false), (97, true)] {
        for index in [0, 2] {
            let req = SignRequest::new(&account, index, transfer(chain), [9; 16], "test").unwrap();
            // the phone decodes the same transaction the site built
            let seed = keys::seed_from_phrase(MN).unwrap();
            let checked = request::check(&req.cbor, &*seed, testnet).unwrap();
            let tx = checked.payload.tx().unwrap();
            assert_eq!(
                (tx.chain_id, tx.nonce, tx.gas_limit, tx.to),
                (chain, 7, 21_000, Some(req.tx.to))
            );
            assert_eq!(checked.from, req.from);

            let signature = phone(&req, 2000, testnet).unwrap();
            // back through QR strings, as the site's camera reads them
            let mut dec = ur::Decoder::new(UR_SIGNATURE);
            carry(&signature, UR_SIGNATURE, 2000, |f| {
                dec.receive(f).unwrap().complete
            });
            let signed = req.finish(dec.message().unwrap()).unwrap();
            // the signed transaction decodes to the six fields asked for, then v, r, s,
            // and its sender, recovered the way a node does, is the paired address
            let (fields, v, r, s) = signed_fields(&signed.raw);
            assert_eq!(fields, legacy_fields(&req.tx));
            let parity = v - (35 + 2 * chain);
            assert!(parity <= 1);
            assert_eq!(sender(&req.tx, parity as u8, &r, &s), req.from);
            assert_eq!(signed.hash, bunker_companion::keccak256(&signed.raw));
        }
    }
}

#[test]
fn a_contract_call_goes_through_many_small_qr_codes() {
    // WBNB deposit() on testnet: a call Bunker has a descriptor for
    let account = pair();
    let tx = Tx {
        chain_id: 97,
        nonce: 0,
        gas_price: 100_000_000,
        gas_limit: 60_000,
        to: addr(WBNB_TESTNET),
        value: 10u128.pow(17),
        data: hex::decode("d0e30db0").unwrap(),
    };
    let req = SignRequest::new(&account, 0, tx, [1; 16], "test").unwrap();
    let signature = phone(&req, 30, true).unwrap();
    assert!(req.finish(&signature).is_ok());
}

#[test]
fn the_phone_refuses_what_it_cannot_show() {
    let account = pair();
    let mut tx = transfer(97);
    tx.data = hex::decode("deadbeef").unwrap();
    let req = SignRequest::new(&account, 0, tx, [1; 16], "test").unwrap();
    assert!(phone(&req, 200, true).is_err());
    // and a testnet request while the phone is on mainnet
    let req = SignRequest::new(&account, 0, transfer(97), [1; 16], "test").unwrap();
    assert!(matches!(
        phone(&req, 200, false),
        Err(bunker_core::BunkerError::TestnetRequest { .. })
    ));
}

#[test]
fn wrong_signatures_are_refused() {
    let account = pair();
    let req = SignRequest::new(&account, 0, transfer(97), [1; 16], "test").unwrap();
    let good = phone(&req, 200, true).unwrap();
    assert!(req.finish(&good).is_ok());

    // the answer to another request
    let other = SignRequest::new(&account, 0, transfer(97), [2; 16], "test").unwrap();
    assert_eq!(
        other.finish(&good),
        Err(Error::BadSignature(
            "this signature answers a different request"
        ))
    );

    // the same id, but the phone signed a different transaction
    let mut changed = transfer(97);
    changed.value += 1;
    let changed = SignRequest::new(&account, 0, changed, [1; 16], "test").unwrap();
    assert!(matches!(changed.finish(&good), Err(Error::BadSignature(_))));

    // another address of the same wallet
    let second = SignRequest::new(&account, 1, transfer(97), [1; 16], "test").unwrap();
    assert!(matches!(second.finish(&good), Err(Error::BadSignature(_))));

    // a flipped bit anywhere in r or s
    let at = good.len() - 40;
    let mut bent = good.clone();
    bent[at] ^= 1;
    assert!(matches!(req.finish(&bent), Err(Error::BadSignature(_))));

    // signed for mainnet, offered for testnet
    let mainnet = SignRequest::new(&account, 0, transfer(56), [1; 16], "test").unwrap();
    let sig56 = phone(&mainnet, 200, false).unwrap();
    assert!(matches!(req.finish(&sig56), Err(Error::BadSignature(_))));

    // other signers write v as bare parity or 27/28: same signature, same transaction
    let n = good.len();
    let v_at = (0..n)
        .rev()
        .find(|i| good[*i] == 229 || good[*i] == 230)
        .unwrap();
    let parity = good[v_at] - 229;
    for v in [parity, 27 + parity] {
        let mut alt = good.clone();
        alt[v_at] = v;
        assert_eq!(req.finish(&alt), req.finish(&good));
    }
    // and the wrong parity recovers someone else
    let mut flipped = good.clone();
    flipped[v_at] = 1 - parity;
    assert!(matches!(req.finish(&flipped), Err(Error::BadSignature(_))));

    // the same signature in its other form (s replaced by n - s, parity flipped)
    // verifies mathematically; it is refused because only the low-s form is canonical
    {
        use k256::ecdsa::Signature;
        let sig_at = v_at - 64;
        let low = Signature::from_slice(&good[sig_at..v_at]).unwrap();
        let (r, s) = (low.r(), low.s());
        let high = Signature::from_scalars(r.to_bytes(), (-*s).to_bytes()).unwrap();
        let mut malleated = good.clone();
        malleated[sig_at..v_at].copy_from_slice(&high.to_bytes());
        malleated[v_at] = 229 + (1 - parity);
        assert_eq!(
            req.finish(&malleated),
            Err(Error::BadSignature(
                "the signature is not in its canonical (low-s) form"
            ))
        );
    }

    assert!(matches!(req.finish(&[0xa0]), Err(Error::BadSignature(_))));
    assert!(req.finish(&[]).is_err());
}

#[test]
fn requests_are_refused_for_other_chains() {
    let account = pair();
    assert!(SignRequest::new(&account, 0, transfer(1), [1; 16], "test").is_err());
}

#[test]
fn the_scanner_takes_only_what_it_asked_for() {
    let account = pair();
    let req = SignRequest::new(&account, 0, transfer(97), [1; 16], "test").unwrap();
    let mut enc = ur::Encoder::new(&req.cbor, UR_SIGN_REQUEST, 2000).unwrap();
    let mut dec = ur::Decoder::new(UR_SIGNATURE);
    assert!(matches!(
        dec.receive(&enc.next_part().unwrap()),
        Err(Error::Unexpected(_))
    ));
    assert!(dec.receive("https://example.com").is_err());
    assert!(dec.receive("").is_err());
    // a private key is never read as a pairing
    let mut w = Vec::from([0xa1u8, 0x02, 0xf5]);
    assert!(Account::from_hdkey(&w).is_err());
    w.clear();
    assert!(Account::from_hdkey(&w).is_err());
}

#[test]
fn a_qr_code_survives_drawing_and_reading() {
    let account = pair();
    let req = SignRequest::new(&account, 0, transfer(97), [1; 16], "test").unwrap();
    let text = ur::Encoder::new(&req.cbor, UR_SIGN_REQUEST, 2000)
        .unwrap()
        .next_part()
        .unwrap();
    let code = qr::encode(&text).unwrap();
    // draw it 4 pixels a module with a quiet zone, as a canvas would
    let (scale, quiet) = (4, 4);
    let side = (code.size + 2 * quiet) * scale;
    let mut luma = vec![255u8; side * side];
    for y in 0..code.size {
        for x in 0..code.size {
            if code.modules[y * code.size + x] == 1 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        luma[((y + quiet) * scale + dy) * side + (x + quiet) * scale + dx] = 0;
                    }
                }
            }
        }
    }
    assert_eq!(
        qr::decode_luma(&luma, side, side).as_deref(),
        Some(text.as_str())
    );
    let rgba: Vec<u8> = luma.iter().flat_map(|l| [*l, *l, *l, 255]).collect();
    assert_eq!(
        qr::decode_rgba(&rgba, side, side).as_deref(),
        Some(text.as_str())
    );
    assert_eq!(qr::decode_luma(&vec![255; 64 * 64], 64, 64), None);
}
