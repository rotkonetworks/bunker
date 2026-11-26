//! The maintainer tool end to end: keygen, build, inspect, and the frames
//! it writes decoded by the app's `UrDecoder`. Runs only with
//! `--features tools`.
#![cfg(feature = "tools")]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use bunker_core::UrDecoder;

fn tool(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_bunker-tokenlist"))
        .args(args)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("tokenlist-tool-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn keygen_build_inspect_scan() {
    let d = dir();
    let p = |n: &str| d.join(n).to_str().unwrap().to_string();

    let (ok, out) = tool(&["keygen", "--out", &p("key")]);
    assert!(ok, "{out}");
    let mode = std::fs::metadata(p("key")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let public = out
        .lines()
        .find_map(|l| l.strip_prefix("public key: "))
        .unwrap()
        .to_string();
    assert!(out.contains("pub const TOKEN_LIST_PUBLIC_KEY: [u8; 32] = ["));
    // Never overwrites a key.
    assert!(!tool(&["keygen", "--out", &p("key")]).0);

    let entries: Vec<String> = (0..300u32)
        .map(|i| {
            format!(
                r#"{{"address": "0x{:040x}", "symbol": "TKN{i}on", "decimals": 18, "name": "Example {i} Tokenized Stock", "issuer": "Example Markets"}}"#,
                0x1000 + 7919 * u64::from(300 - i)
            )
        })
        .collect();
    std::fs::write(p("entries.json"), format!("[{}]", entries.join(","))).unwrap();
    let (ok, out) = tool(&[
        "build",
        "--entries",
        &p("entries.json"),
        "--sequence",
        "5",
        "--key",
        &p("key"),
        "--out",
        &p("list.bin"),
        "--issued-at",
        "1764028800",
    ]);
    assert!(ok, "{out}");
    assert!(
        out.contains("signed token list #5 for chain 56: 300 entries"),
        "{out}"
    );

    let (ok, out) = tool(&["inspect", "--pubkey", &public, &p("list.bin")]);
    assert!(ok, "{out}");
    assert!(
        out.contains("sequence:  5") && out.contains("entries:   300"),
        "{out}"
    );
    let (ok, out) = tool(&["inspect", "--pubkey", &"11".repeat(32), &p("list.bin")]);
    assert!(!ok && out.contains("signature"), "{out}");

    // The frames scan back to the exact list bytes.
    let list = std::fs::read(p("list.bin")).unwrap();
    let frames = std::fs::read_to_string(p("list.bin.ur.txt")).unwrap();
    let dec = UrDecoder::new();
    let mut done = false;
    for f in frames.lines() {
        if dec.receive(f.to_uppercase()).unwrap().complete {
            done = true;
            break;
        }
    }
    assert!(done);
    let r = dec.result().unwrap();
    assert_eq!(r.ur_type, "bunker-token-list");
    assert_eq!(r.cbor, list);
    // This build has no key: the app's entry point refuses it.
    assert!(bunker_core::verify_token_list(list)
        .unwrap_err()
        .message()
        .contains("signing key not set"));

    // Bad input is refused and nothing is written.
    std::fs::write(p("bad.json"), r#"[{"address": "0x1111111111111111111111111111111111111111", "symbol": "BNB", "decimals": 18, "name": "N", "issuer": "I"}]"#).unwrap();
    let (ok, out) = tool(&[
        "build",
        "--entries",
        &p("bad.json"),
        "--sequence",
        "6",
        "--key",
        &p("key"),
        "--out",
        &p("bad.bin"),
    ]);
    assert!(!ok && out.contains("BNB"), "{out}");
    assert!(!d.join("bad.bin").exists());
    std::fs::remove_dir_all(&d).unwrap();
}
