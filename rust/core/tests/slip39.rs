//! SLIP-39 against the official test vectors (slip39_vectors.json, from
//! trezor/python-shamir-mnemonic, MIT; see NOTICE). Every vector uses the
//! passphrase "TREZOR". Valid vectors give the master secret and the BIP32
//! root xprv derived from it; invalid ones (empty secret) must be refused.

use bip32::{Prefix, XPrv};
use bunker_core::backup::Slip39Restore;
use bunker_core::slip39::{self, combine_mnemonics};
use bunker_core::wallet::{wallet_account_xpub, wallet_info, WalletKind};

struct Vector {
    name: String,
    mnemonics: Vec<String>,
    secret: Vec<u8>,
    xprv: String,
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn vectors() -> Vec<Vector> {
    let v: serde_json::Value = serde_json::from_str(include_str!("slip39_vectors.json")).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|c| Vector {
            name: c[0].as_str().unwrap().to_string(),
            mnemonics: c[1].as_array().unwrap().iter().map(|m| m.as_str().unwrap().to_string()).collect(),
            secret: unhex(c[2].as_str().unwrap()),
            xprv: c[3].as_str().unwrap().to_string(),
        })
        .collect()
}

#[test]
fn official_vectors_combine() {
    let all = vectors();
    assert_eq!(all.len(), 45);
    let (mut valid, mut invalid) = (0, 0);
    for v in &all {
        let refs: Vec<&str> = v.mnemonics.iter().map(String::as_str).collect();
        let got = combine_mnemonics(&refs, "TREZOR");
        if v.secret.is_empty() {
            assert!(got.is_err(), "{}: accepted", v.name);
            invalid += 1;
        } else {
            let got = got.unwrap_or_else(|e| panic!("{}: {e}", v.name));
            assert_eq!(&got[..], &v.secret[..], "{}", v.name);
            // The master secret is the BIP32 seed.
            let root = XPrv::new(&v.secret).unwrap();
            assert_eq!(&*root.to_string(Prefix::XPRV), v.xprv.as_str(), "{}", v.name);
            valid += 1;
        }
    }
    assert_eq!((valid, invalid), (15, 30));
}

/// The restore screen's collector gives the same answers: valid sets
/// recover the vector's secret (seen through its account xpub), invalid sets
/// are refused when a share is added or when combining.
#[test]
fn official_vectors_through_the_restore_collector() {
    for v in vectors() {
        let r = Slip39Restore::new();
        let mut refused = false;
        for m in &v.mnemonics {
            if r.add_share(m.clone()).is_err() {
                refused = true;
                break;
            }
        }
        let recovered = if refused { None } else { r.recover("TREZOR".into()).ok() };
        if v.secret.is_empty() {
            assert!(recovered.is_none(), "{}: accepted", v.name);
            continue;
        }
        let w = recovered.unwrap_or_else(|| panic!("{}: refused", v.name));
        let info = wallet_info(w.secret.clone()).unwrap();
        assert_eq!(info.kind, WalletKind::Slip39);
        assert_eq!(info.words as usize, v.mnemonics[0].split(' ').count(), "{}", v.name);
        // Same account key as deriving straight from the vector's secret.
        let root = XPrv::new(&v.secret).unwrap();
        let expect_fp = u32::from_be_bytes(root.public_key().fingerprint());
        assert_eq!(w.fingerprint, format!("{expect_fp:08x}"), "{}", v.name);
        assert!(wallet_account_xpub(w.secret).unwrap().starts_with(&format!("[{expect_fp:08x}/44'/60'/0']xpub")));
    }
}

/// Without the passphrase every valid vector still gives a wallet, just
/// another one (SLIP-39 cannot tell a wrong passphrase).
#[test]
fn wrong_passphrase_gives_another_secret() {
    for v in vectors().iter().filter(|v| !v.secret.is_empty()) {
        let refs: Vec<&str> = v.mnemonics.iter().map(String::as_str).collect();
        assert_ne!(&combine_mnemonics(&refs, "").unwrap()[..], &v.secret[..], "{}", v.name);
    }
}

/// Bunker-made shares for python-shamir-mnemonic:
/// `cargo test --test slip39 dump_for_python -- --ignored --nocapture`
/// prints `SECRET <hex>` and `SHARE <words>` lines (passphrase "TREZOR").
#[test]
#[ignore]
fn dump_for_python() {
    for (t, n) in [(2, 3), (3, 5)] {
        let b = slip39::create(t, n, "TREZOR").unwrap();
        println!("SET {t} {n}");
        println!("SECRET {}", b.master_secret.iter().map(|x| format!("{x:02x}")).collect::<String>());
        for s in &b.shares {
            println!("SHARE {}", s.as_str());
        }
    }
}

/// Shares made by python-shamir-mnemonic 0.3.1 at commit 4c63da0a (generate_mnemonics, one group,
/// extendable, iteration exponent 1, passphrase "TREZOR", master secret
/// 00 01 .. 1f), checked here for every threshold-subset.
const PYTHON_SETS: &[(usize, &str, &[&str])] = &[
    (2, "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f", &[
        "being buyer academic acid alien smell loyalty guard apart sniff step meaning welfare tadpole pleasure luck merchant founder tracks favorite angel oven flavor edge corner belong adapt member aircraft alto duke elegant clothes",
        "being buyer academic agency arena peaceful twin aluminum excuse parcel source welfare amazing cage lend luxury eyebrow health repeat romp western numerous enjoy width husband exchange flea busy mailman square relate destroy anatomy",
        "being buyer academic always advance military galaxy smoking earth intimate skin grownup carpet flea width ordinary papa knit fridge kidney triumph mild iris deny distance holy quantity sack replace grasp pipeline muscle failure",
    ]),
    (3, "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f", &[
        "video racism academic acne album space friar taught husky payroll ending clinic therapy emerald erode decrease sister level hunting mama tricycle animal gather racism leaf license vintage twin gray dominant makeup pregnant axis",
        "video racism academic agree alien lungs client twice listen daughter equip filter playoff soldier elder surprise nail curious airport short burden lips metric change multiple enjoy born facility capital yield raisin sack exact",
        "video racism academic amazing anxiety laundry wisdom prisoner golden thumb wireless upstairs detailed desert valid venture legend lungs downtown reunion timely knife hour hesitate sprinkle pickup railroad transfer injury oven very starting rhythm",
        "video racism academic arcade answer clinic lily petition military guilt veteran leaf jury papa wealthy cards subject column fake wisdom boundary vegan owner watch romp glimpse fiscal fatal aspect force single repair testify",
        "video racism academic axle aquatic hamster fragment always favorite failure ordinary universe realize manual reunion review simple taste vampire location surprise always literary plan loud detect dismiss cover episode slice explain legal object",
    ]),
];

#[test]
fn python_made_shares_recover() {
    for (t, ms, shares) in PYTHON_SETS {
        let n = shares.len();
        for mask in 0u32..(1 << n) {
            let pick: Vec<&str> = (0..n).filter(|i| mask & (1 << i) != 0).map(|i| shares[i]).collect();
            if pick.len() != *t {
                continue;
            }
            assert_eq!(&combine_mnemonics(&pick, "TREZOR").unwrap()[..], &unhex(ms)[..]);
        }
    }
}
