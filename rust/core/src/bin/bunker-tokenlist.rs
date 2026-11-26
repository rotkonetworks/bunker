//! Maintainer tool for Bunker's signed token list. Host only: built with
//! `--features tools`, never part of the Android library.
//!
//!     bunker-tokenlist keygen --out <secret-key-file>
//!     bunker-tokenlist build --entries <entries.json> --sequence <n> --key <secret-key-file>
//!                            --out <list.bin> [--chain 56|97] [--issued-at <unix seconds>]
//!                            [--frames <frames.txt>] [--fragment <bytes>]
//!     bunker-tokenlist inspect --pubkey <hex> <list.bin>
//!
//! See rust/core/README.md ("Signed token list").

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::ExitCode;

use bunker_core::keys::checksum_address;
use bunker_core::tokenlist::{self, tools, TokenEntry, TokenList};
use serde_json::Value;
use zeroize::Zeroizing;

const USAGE: &str = "usage:
  bunker-tokenlist keygen --out <secret-key-file>
  bunker-tokenlist build --entries <entries.json> --sequence <n> --key <secret-key-file> --out <list.bin>
                         [--chain 56|97] [--issued-at <unix seconds>] [--frames <frames.txt>] [--fragment <bytes>]
  bunker-tokenlist inspect --pubkey <hex> <list.bin>";

type Res<T> = Result<T, String>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("keygen") => keygen(&args[1..]),
        Some("build") => build(&args[1..]),
        Some("inspect") => inspect(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `--name value` options plus positional arguments. Every option is
/// required to be in `known`, and may appear once.
struct Args {
    opts: Vec<(String, String)>,
    positional: Vec<String>,
}

impl Args {
    fn parse(args: &[String], known: &[&str]) -> Res<Self> {
        let mut opts: Vec<(String, String)> = Vec::new();
        let mut positional = Vec::new();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(name) = a.strip_prefix("--") {
                if !known.contains(&name) {
                    return Err(format!("unknown option --{name}\n{USAGE}"));
                }
                let v = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
                if opts.iter().any(|(k, _)| k == name) {
                    return Err(format!("--{name} given twice"));
                }
                opts.push((name.to_string(), v.clone()));
            } else {
                positional.push(a.clone());
            }
        }
        Ok(Self { opts, positional })
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.opts
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn need(&self, name: &str) -> Res<&str> {
        self.get(name)
            .ok_or_else(|| format!("--{name} is required\n{USAGE}"))
    }

    fn number(&self, name: &str) -> Res<Option<u64>> {
        self.get(name)
            .map(|v| {
                v.parse::<u64>()
                    .map_err(|_| format!("--{name} must be a whole number"))
            })
            .transpose()
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex32(s: &str, what: &str) -> Res<[u8; 32]> {
    let s = s.trim();
    if s.len() != 64 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{what} must be 64 hex digits"));
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16)
            .map_err(|_| format!("{what} is not hex"))?;
    }
    Ok(out)
}

fn read_secret(path: &str) -> Res<Zeroizing<[u8; 32]>> {
    let text = Zeroizing::new(fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?);
    Ok(Zeroizing::new(unhex32(&text, "the secret key file")?))
}

fn keygen(args: &[String]) -> Res<()> {
    let a = Args::parse(args, &["out"])?;
    let out = a.need("out")?;
    let mut secret = Zeroizing::new([0u8; 32]);
    getrandom::getrandom(&mut secret[..]).map_err(|e| format!("no randomness: {e}"))?;
    let public = tools::public_key(&secret);
    // Created with mode 0600 from the start; never overwrites a key.
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(out)
        .map_err(|e| format!("{out}: {e}"))?;
    let text = Zeroizing::new(format!("{}\n", hex(&secret[..])));
    f.write_all(text.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("{out}: {e}"))?;
    println!("secret key written to {out} (mode 0600); keep it offline");
    println!("public key: {}", hex(&public));
    println!();
    println!("Set it in rust/core/src/tokenlist.rs:");
    println!(
        "pub const TOKEN_LIST_PUBLIC_KEY: [u8; 32] = {};",
        rust_array(&public)
    );
    Ok(())
}

fn rust_array(b: &[u8; 32]) -> String {
    let items: Vec<String> = b.iter().map(|x| format!("0x{x:02x}")).collect();
    format!(
        "[\n    {},\n    {},\n]",
        items[..16].join(", "),
        items[16..].join(", ")
    )
}

fn parse_address(s: &str) -> Res<[u8; 20]> {
    let h = s
        .strip_prefix("0x")
        .ok_or_else(|| format!("address {s} must start with 0x"))?;
    if h.len() != 40 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("address {s} must be 40 hex digits"));
    }
    let mut a = [0u8; 20];
    for (i, o) in a.iter_mut().enumerate() {
        *o = u8::from_str_radix(&h[2 * i..2 * i + 2], 16)
            .map_err(|_| format!("address {s} is not hex"))?;
    }
    // Mixed case is an EIP-55 checksum and must be right.
    let mixed =
        h.bytes().any(|c| c.is_ascii_lowercase()) && h.bytes().any(|c| c.is_ascii_uppercase());
    if mixed && checksum_address(&a) != s {
        return Err(format!("address {s} has a wrong EIP-55 checksum"));
    }
    Ok(a)
}

/// `[{"address": "0x..", "symbol": "..", "decimals": 18, "name": "..", "issuer": ".."}, ...]`
fn parse_entries(json: &str) -> Res<Vec<TokenEntry>> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("entries file: {e}"))?;
    let Value::Array(items) = v else {
        return Err("entries file must be a JSON array".into());
    };
    let mut out = Vec::with_capacity(items.len());
    for (i, it) in items.iter().enumerate() {
        let Value::Object(o) = it else {
            return Err(format!("entry {i} is not an object"));
        };
        if let Some(k) = o
            .keys()
            .find(|k| !["address", "symbol", "decimals", "name", "issuer"].contains(&k.as_str()))
        {
            return Err(format!("entry {i}: unknown key {k}"));
        }
        let s = |k: &str| {
            o.get(k)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("entry {i}: {k} must be a string"))
        };
        let decimals = o
            .get("decimals")
            .and_then(Value::as_u64)
            .and_then(|d| u8::try_from(d).ok())
            .ok_or_else(|| format!("entry {i}: decimals must be a whole number below 256"))?;
        out.push(TokenEntry {
            address: parse_address(s("address")?).map_err(|e| format!("entry {i}: {e}"))?,
            symbol: s("symbol")?.to_string(),
            decimals,
            name: s("name")?.to_string(),
            issuer: s("issuer")?.to_string(),
        });
    }
    out.sort_by_key(|e| e.address);
    Ok(out)
}

fn build(args: &[String]) -> Res<()> {
    let a = Args::parse(
        args,
        &[
            "entries",
            "sequence",
            "key",
            "out",
            "chain",
            "issued-at",
            "frames",
            "fragment",
        ],
    )?;
    if !a.positional.is_empty() {
        return Err(USAGE.into());
    }
    let entries_path = a.need("entries")?;
    let entries = parse_entries(
        &fs::read_to_string(entries_path).map_err(|e| format!("{entries_path}: {e}"))?,
    )?;
    let sequence = a
        .number("sequence")?
        .ok_or_else(|| format!("--sequence is required\n{USAGE}"))?;
    let chain_id = a.number("chain")?.unwrap_or(56);
    let issued_at = match a.number("issued-at")? {
        Some(t) => t,
        None => std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "the system clock is before 1970")?
            .as_secs(),
    };
    let fragment = a.number("fragment")?.unwrap_or(400);
    let fragment = u32::try_from(fragment)
        .ok()
        .filter(|f| (100..=2000).contains(f))
        .ok_or("--fragment must be 100 to 2000")?;
    let secret = read_secret(a.need("key")?)?;
    let list = TokenList {
        chain_id,
        sequence,
        issued_at,
        entries,
    };
    let signed = tools::sign(&list, &secret).map_err(|e| e.to_string())?;
    // Check the result the way the app will, under the matching public key.
    let back = tools::verify(&signed, &tools::public_key(&secret)).map_err(|e| e.to_string())?;
    if back != list {
        return Err("the signed list does not read back as built".into());
    }
    // The app would ignore these entries; fix the input instead of shipping them.
    let info = tools::info(&back);
    if !info.ignored.is_empty() {
        print_ignored(&info.ignored);
        return Err("entries contradict Bunker's built-in tokens; nothing was written".into());
    }
    let out = a.need("out")?;
    fs::write(out, &signed).map_err(|e| format!("{out}: {e}"))?;
    let frames_path = a
        .get("frames")
        .map(str::to_string)
        .unwrap_or_else(|| format!("{out}.ur.txt"));
    let frames = tools::ur_frames(&signed, fragment).map_err(|e| e.to_string())?;
    fs::write(&frames_path, frames.join("\n") + "\n").map_err(|e| format!("{frames_path}: {e}"))?;
    println!(
        "signed token list #{} for chain {}: {} entries, {} bytes",
        info.sequence,
        info.chain_id,
        info.count,
        signed.len()
    );
    println!("public key: {}", hex(&tools::public_key(&secret)));
    println!("written: {out}");
    println!(
        "UR frames ({}, show them in a loop): {frames_path}",
        frames.len()
    );
    Ok(())
}

fn print_ignored(ignored: &[String]) {
    if !ignored.is_empty() {
        println!(
            "Bunker ignores {} of the entries, as they contradict its built-in tokens:",
            ignored.len()
        );
        for m in ignored {
            println!("  {m}");
        }
    }
}

fn inspect(args: &[String]) -> Res<()> {
    let a = Args::parse(args, &["pubkey"])?;
    let [path] = a.positional.as_slice() else {
        return Err(USAGE.into());
    };
    let key = unhex32(a.need("pubkey")?, "--pubkey")?;
    let bytes = fs::read(Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
    let list = tools::verify(&bytes, &key).map_err(|e| e.to_string())?;
    let info = tools::info(&list);
    println!("valid token list, signed by {}", hex(&key));
    println!("sequence:  {}", info.sequence);
    println!("chain id:  {}", info.chain_id);
    println!("issued at: {} (unix seconds)", info.issued_at);
    println!("entries:   {}", info.count);
    println!(
        "bytes:     {} (limit {})",
        bytes.len(),
        tokenlist::MAX_LIST_BYTES
    );
    for e in &list.entries {
        println!(
            "  {} {:<16} {:>2}  {} | {}",
            checksum_address(&e.address),
            e.symbol,
            e.decimals,
            e.name,
            e.issuer
        );
    }
    print_ignored(&info.ignored);
    Ok(())
}
