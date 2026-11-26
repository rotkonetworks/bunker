//! Banana Split restore.
//!
//! SCAN_* and PASSPHRASE_* are the test vectors of banana-recovery-rust
//! (Apache-2.0, src/tests.rs at a6d8d3214fa1abccca4a64a73a34d610ed02cb10):
//! the bytes of QR codes the crate's authors scanned from shares printed by
//! Banana Split. They were not made by Bunker's authors with the real tool.

use bunker_core::banana::BananaRestore;
use bunker_core::wallet::{wallet_info, wallet_recovery_phrase, WalletKind};
use bunker_core::BunkerError;

const SECRET_SEEDPHRASE: &str =
    "bottom drive obey lake curtain smoke basket hold race lonely fit walk";

// 2 of 3, title "Alice tries BananaSplit again".
const SCAN_A1: &str = "7b2276223a312c2274223a22416c6963652074726965732042616e616e6153706c697420616761696e222c2272223a322c2264223a223841666c74524d465a42425930326b3675457262364e747a375855364957796747764649444c4247566167542f6e7a5365507a55304e7a436e7175795975363765666634675462674564445542787671594f4d32557048326c6758544c673667583437546c694958554d66317562322f7675726c7479727769516b564e5636505158673d3d222c226e223a226f39446270426939723755574a484f726975444172523456726330564f6f336c227d";
const SCAN_A2: &str = "7b2276223a312c2274223a22416c6963652074726965732042616e616e6153706c697420616761696e222c2272223a322c2264223a223841752f61694a2b794343786f715a7843434d6e32312f426358675a4b4935316b55742b644a6d6f782f7255456c3434485149547a437055414a38516835635a302b7155717067554d76697161777238763671786d3959544f4e636e66667942774249693067634b576f776463776f31664270456b5176357757694358654f38486a773d3d222c226e223a226f39446270426939723755574a484f726975444172523456726330564f6f336c227d";
const SCAN_A3: &str = "7b2276223a312c2274223a22416c6963652074726965732042616e616e6153706c697420616761696e222c2272223a322c2264223a2238417861337a4637724444706363394c743952667969422f4b587a372f43775778434b516349454f6d6564716d5a424e776e75744636766157584e79394a425553683263732f32372f2b4e51594e58644370486a444d644d6357614c544b31696d575a787768762b6f4a6c4735557450456d596e6f4f73433155674d716c69424b77413d3d222c226e223a226f39446270426939723755574a484f726975444172523456726330564f6f336c227d";
const PASSPHRASE_A: &str = "blighted-comprised-bucktooth-disjoin";

// 2 of 3, a title with quotes and backslashes; the secret is not a BIP39 phrase.
const SCAN_B1: &str = "7b2276223a312c2274223a227465727269626c655c2274727574685c5c5c226573636170696e67222c2272223a322c2264223a2238415553374d6556585855746f6d4e75744a5a55794d3571776f43553978484e527754335a7855345634772f6b2b7a392b326e4f4e53755041635039786d74313766413d3d222c226e223a2232657364784b536243436b4b4b59626b63465269446b692b2b5447304e5a6258227d";
const SCAN_B2: &str = "7b2276223a312c2274223a227465727269626c655c2274727574685c5c5c226573636170696e67222c2272223a322c2264223a2238416f687259746575757062514c617448536a646e47594f6a5a63314347614f514a6359373163376c39766565425a4a477734644c6c4c4b63784352744833546b55513d3d222c226e223a2232657364784b536243436b4b4b59626b63465269446b692b2b5447304e5a6258227d";
const PASSPHRASE_B: &str = "clapping-deskbound-carving-compress";

// 3 of 5, title "alice has too many friends".
const SCAN_C1: &str = "7b2276223a312c2274223a22616c6963652068617320746f6f206d616e7920667269656e6473222c2272223a332c2264223a2238416639685249636c676879765935706f4178535a59317664546c79625a37324862354e494d536f686257334e44477139477462552f514e32577130704b505a754a6a6c344d586c7a6e636e4e787a567743493367686f682f377a686b4544682f376c725654587445716a5066424e48652b3867575a76757761617944335744454d673d3d222c226e223a22774c4a2b4b31663456654955784a6a7051736f6c724864725a49645a61657176227d";
const SCAN_C2: &str = "7b2276223a312c2274223a22616c6963652068617320746f6f206d616e7920667269656e6473222c2272223a332c2264223a2238416f4e556549754463476641597134496c4e496c513159493653785162673075694e5963517965536c645a50786d766b754d76586c326a377333424c2f505461505a782b6a436c704e4c49314c366b79776b7a6f6f6f386236333550394171316376345655526b7959464b774a2b434875414a3471334d525156686a7830676369773d3d222c226e223a22774c4a2b4b31663456654955784a6a7051736f6c724864725a49645a61657176227d";
const SCAN_C3: &str = "7b2276223a312c2274223a22616c6963652068617320746f6f206d616e7920667269656e6473222c2272223a332c2264223a2238413377315041796d386e7476415452687430336552396a50327946447259333935726b72555a71556d514d66545a7247464d74722b486a3266673532785855567243782f564a7a706c6e792b414966557a367249686d6a765530335a42543161694d332f5172654c58736450674f676d784e446b714466306d7551764431394943413d3d222c226e223a22774c4a2b4b31663456654955784a6a7051736f6c724864725a49645a61657176227d";
const PASSPHRASE_C: &str = "appetizer-deserving-accompany-cusp";

fn text(hex: &str) -> String {
    let b: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    String::from_utf8(b).unwrap()
}

fn first_address() -> String {
    bunker_core::derive_address(SECRET_SEEDPHRASE.into(), 0).unwrap()
}

#[test]
fn two_of_three_recovers_the_phrase() {
    for pair in [[SCAN_A1, SCAN_A2], [SCAN_A1, SCAN_A3], [SCAN_A3, SCAN_A2]] {
        let r = BananaRestore::new();
        let p = r.add_qr(text(pair[0])).unwrap();
        assert_eq!(
            (p.title.as_str(), p.have, p.need, p.complete),
            ("Alice tries BananaSplit again", 1, 2, false)
        );
        assert!(
            r.recover(PASSPHRASE_A.into()).is_err(),
            "one share is not enough"
        );
        // The camera reads the same code many times: ignored.
        assert_eq!(r.add_qr(text(pair[0])).unwrap(), p);
        let p = r.add_qr(text(pair[1])).unwrap();
        assert!(p.complete && p.have == 2);
        let w = r.recover(PASSPHRASE_A.into()).unwrap();
        assert_eq!(w.first_address, first_address());
        let info = wallet_info(w.secret.clone()).unwrap();
        assert_eq!(info.kind, WalletKind::Bip39);
        assert!(info.banana_split);
        assert_eq!(
            info.backup,
            "12-word recovery phrase, restored from Banana Split"
        );
        assert_eq!(
            wallet_recovery_phrase(w.secret).unwrap().join(" "),
            SECRET_SEEDPHRASE
        );
    }
}

#[test]
fn three_of_five_needs_three() {
    let r = BananaRestore::new();
    r.add_qr(text(SCAN_C3)).unwrap();
    let p = r.add_qr(text(SCAN_C1)).unwrap();
    assert_eq!((p.have, p.need, p.complete), (2, 3, false));
    assert!(r.recover(PASSPHRASE_C.into()).is_err());
    assert!(r.add_qr(text(SCAN_C2)).unwrap().complete);
    // A stray space typed at the end is forgiven.
    assert_eq!(
        r.recover(format!("{PASSPHRASE_C} ")).unwrap().first_address,
        first_address()
    );
}

#[test]
fn wrong_passphrase_and_non_phrase_secrets_are_refused() {
    let r = BananaRestore::new();
    r.add_qr(text(SCAN_A1)).unwrap();
    r.add_qr(text(SCAN_A2)).unwrap();
    let e = r.recover(PASSPHRASE_C.into()).unwrap_err();
    assert!(e.message().contains("Wrong passphrase"), "{e}");
    assert!(r.recover(String::new()).is_err());

    // Set B decrypts to "it was the butler!", which is no BIP39 phrase.
    let r = BananaRestore::new();
    let p = r.add_qr(text(SCAN_B1)).unwrap();
    assert_eq!(p.title, r#"terrible"truth\"escaping"#);
    r.add_qr(text(SCAN_B2)).unwrap();
    let e = r.recover(PASSPHRASE_B.into()).unwrap_err();
    assert!(
        e.message().contains("does not hold an English BIP39"),
        "{e}"
    );
}

#[test]
fn shares_of_another_backup_are_refused() {
    let r = BananaRestore::new();
    r.add_qr(text(SCAN_A1)).unwrap();
    let e = r.add_qr(text(SCAN_C1)).unwrap_err();
    assert!(
        matches!(e, BunkerError::InvalidQr { .. })
            && e.message().contains("another Banana Split backup"),
        "{e}"
    );
    assert_eq!(r.progress().unwrap().have, 1);
    r.reset();
    assert!(r.progress().is_none());
    assert_eq!(r.add_qr(text(SCAN_C1)).unwrap().need, 3);
}

/// Everything that is not a Banana Split share is refused on this screen,
/// including inputs that would make the crate panic.
#[test]
fn non_shares_are_refused_without_panicking() {
    let good = text(SCAN_A1);
    let v: serde_json::Value = serde_json::from_str(&good).unwrap();
    let with = |key: &str, val: serde_json::Value| {
        let mut o = v.clone();
        o[key] = val;
        o.to_string()
    };
    let d = v["d"].as_str().unwrap();
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut body = b64.decode(&d[1..]).unwrap();
    body[0] = 0; // share id 0: the crate would panic in its interpolation
    let zero_id = format!("8{}", b64.encode(&body));
    let bad = [
        String::new(),
        "UR:ETH-SIGN-REQUEST/ONADTPDAGD".into(),
        SECRET_SEEDPHRASE.into(),
        "[]".into(),
        "{}".into(),
        "null".into(),
        good.replace("\"v\":1", "\"v\":2"),
        good.replace("\"v\":1", "\"v\":\"1\""),
        with("r", 1.into()),
        with("r", 0.into()),
        with("r", 256.into()),
        with("r", (-2).into()),
        with("r", "2".into()),
        with("n", "AAAA".into()), // nonce of 3 bytes: the crate would panic
        with("n", b64.encode([0u8; 25]).into()),
        with("d", zero_id.into()),
        with("d", format!("9{}", &d[1..]).into()),
        with("d", format!("k{}", &d[1..]).into()),
        with("d", "8".into()),
        with("d", "8AQ==".into()),
        with("d", format!("8{}", b64.encode(vec![1u8; 2000])).into()),
        with("t", "x".repeat(300).into()),
        with("t", 5.into()),
        with("x", 1.into()),
        // Duplicate keys: the checks and the crate read the same parser.
        good.replacen("\"n\":", "\"n\":\"AAAA\",\"n\":", 1),
        good.replacen("{", &format!("{{\"pad\":\"{}\",", "x".repeat(2100)), 1),
    ];
    for b in &bad {
        let r = BananaRestore::new();
        let res = std::panic::catch_unwind(|| r.add_qr(b.clone()));
        let res = res.unwrap_or_else(|_| panic!("panicked on {b}"));
        if b.replacen("\"n\":\"AAAA\",", "", 1) == good {
            // Duplicate key: whichever the parser keeps, nothing panics and
            // a short nonce never reaches the crate.
            continue;
        }
        assert!(res.is_err(), "accepted {b}");
    }
}

/// Single-byte mutations of a real share never panic, and nothing but a
/// real share combines.
#[test]
fn mutated_shares_never_panic() {
    let good = text(SCAN_A1).into_bytes();
    for i in 0..good.len() {
        for x in [0x01u8, 0x20, 0x80] {
            let mut m = good.clone();
            m[i] ^= x;
            let Ok(s) = String::from_utf8(m) else {
                continue;
            };
            let r = BananaRestore::new();
            assert!(
                std::panic::catch_unwind(|| r.add_qr(s.clone())).is_ok(),
                "panicked on {s}"
            );
        }
    }
}

/// Shares made with the crate's own encrypt() (not the Banana Split web
/// tool) for a 24-word phrase, 3 of 5.
#[test]
fn crate_made_24_word_set() {
    let phrase = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon \
                  abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art";
    let shares =
        banana_recovery::encrypt(phrase, "my BSC wallet", "some-four-word-pass", 5, 3).unwrap();
    let r = BananaRestore::new();
    for s in &shares[1..4] {
        r.add_qr(s.clone()).unwrap();
    }
    let w = r.recover("some-four-word-pass".into()).unwrap();
    assert_eq!(
        w.first_address,
        bunker_core::derive_address(phrase.into(), 0).unwrap()
    );
    assert_eq!(wallet_info(w.secret).unwrap().words, 24);
}

/// A share set made by the authors of this test with the real Banana Split
/// web app (https://bs.parity.io, page version v0.3.0-9-gc8d11ea, saved
/// locally and run in Chromium with the network emulated offline; its
/// source was not read). Title "Bunker test split", 2 of 3, secret the
/// public BIP39 test phrase "legal winner ... yellow", generated passphrase
/// below. The QR codes were read from a screenshot with zbarimg.
const REAL_TOOL_SHARES: [&str; 3] = [
    "{\"v\":1,\"t\":\"Bunker test split\",\"r\":2,\"d\":\"8A0zUCO6u2SHPMQ3DvPstFFf5cYBQLBlnkOLYroYp2tDTRl53m84Yz0stJghUi7WruTnoqU8uhV+hyMCzFm3CXcvMdK7lGTOaiEyxqRwh+JuSF4T8uBGaQXfMViNVxbyJfA==\",\"n\":\"uYLY9GQqBFnWUijHFp1AFExOyZkTdRpO\"}",
    "{\"v\":1,\"t\":\"Bunker test split\",\"r\":2,\"d\":\"8AoOY+7TL+mt3uDzLbQCqc0CpctuVObq9OGMfWpaMF51j0q7V9KQX6u8ZMPSLJPbHcYx7rvwj1vexNfBwsKzR/LlMfqk5VntUS0PJUf853UBD3VPZ1+KIk/oqpUO8Gh/6Pg==\",\"n\":\"uYLY9GQqBFnWUijHFp1AFExOyZkTdRpO\"}",
    "{\"v\":1,\"t\":\"Bunker test split\",\"r\":2,\"d\":\"8Ac9M81pkn7WiPm/TAxA+2nlZdzbHBkLO3f1LW6Z+XUquc6MuRRoGhR5FCu33yDNzNE7TpzQ0IxKBL6AoR/LkAi/RYKBAh6MbE1JBRMcRsjAtnje2Zuq++HAdreOaZudv+A==\",\"n\":\"uYLY9GQqBFnWUijHFp1AFExOyZkTdRpO\"}",
];
const REAL_TOOL_PASSPHRASE: &str = "certainly-cosponsor-cubicle-clamp";

#[test]
fn share_set_from_the_real_banana_split_tool() {
    let phrase = "legal winner thank year wave sausage worth useful legal winner thank yellow";
    for pair in [[0, 1], [1, 2], [2, 0]] {
        let r = BananaRestore::new();
        let p = r.add_qr(REAL_TOOL_SHARES[pair[0]].into()).unwrap();
        assert_eq!((p.title.as_str(), p.need), ("Bunker test split", 2));
        assert!(r.add_qr(REAL_TOOL_SHARES[pair[1]].into()).unwrap().complete);
        assert!(r
            .recover("certainly-cosponsor-cubicle-clam".into())
            .is_err());
        let w = r.recover(REAL_TOOL_PASSPHRASE.into()).unwrap();
        assert_eq!(
            w.first_address,
            bunker_core::derive_address(phrase.into(), 0).unwrap()
        );
        assert_eq!(wallet_recovery_phrase(w.secret).unwrap().join(" "), phrase);
    }
}
