//! A stand-in for the phone, for testing a site that uses the companion SDK
//! without a device: it runs Bunker's own core on a throwaway test phrase.
//!
//!     cargo run -p bunker_companion --example phone -- pair
//!     cargo run -p bunker_companion --example phone -- pair-address 2
//!     cargo run -p bunker_companion --example phone -- sign [--testnet] [--unreviewed] <ur:eth-sign-request/...>...
//!
//! `pair` prints the whole key set's pairing code as text, `pair-address` the
//! code for one address. `sign` prints the signature code's
//! text. By default `sign` takes the app's path, review included, so a call
//! Bunker cannot show is refused exactly as on the phone. `--unreviewed`
//! skips the review and signs whatever decodes: only for exercising a site
//! against contracts Bunker has no descriptor for yet. The real app has no
//! such switch.
//!
//! NEVER fund this phrase on a real network: it is public.

use bunker_core::{keys, request, UrDecoder};

const MN: &str =
    "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("pair") => {
            let enc = bunker_core::export_account(MN.into(), 2000).unwrap();
            println!("{}", enc.next_part().unwrap().to_ascii_uppercase());
        }
        Some("pair-address") => {
            let index: u32 = args.get(1).and_then(|i| i.parse().ok()).unwrap_or(0);
            let xpub = bunker_core::account_xpub(MN.into()).unwrap();
            println!("{}", bunker_core::export_address(xpub, index).unwrap().to_ascii_uppercase());
        }
        Some("sign") => {
            let testnet = args.iter().any(|a| a == "--testnet");
            let unreviewed = args.iter().any(|a| a == "--unreviewed");
            let scanner = UrDecoder::new();
            for frame in args[1..].iter().filter(|a| !a.starts_with("--")) {
                scanner.receive(frame.clone()).expect("not a sign request");
            }
            let cbor = scanner
                .result()
                .expect("the request is incomplete: pass every part")
                .cbor;
            let signature = if unreviewed {
                let seed = keys::seed_from_phrase(MN).unwrap();
                let checked = request::check(&cbor, &*seed, testnet).unwrap_or_else(|e| fail(e));
                eprintln!("UNREVIEWED: signing without showing the call");
                request::signature_cbor(
                    checked.request.request_id.as_ref(),
                    &request::sign(&checked).unwrap(),
                )
            } else {
                let xpub = bunker_core::account_xpub(MN.into()).unwrap();
                bunker_core::sign_request_cbor(MN, &xpub, &cbor, testnet)
                    .unwrap_or_else(|e| fail(e))
            };
            println!(
                "{}",
                ur::ur::encode(&signature, &ur::ur::Type::Custom(request::UR_SIGNATURE))
                    .to_ascii_uppercase()
            );
        }
        _ => eprintln!("usage: phone pair | phone pair-address <index> | phone sign [--testnet] [--unreviewed] <ur...>"),
    }
}

fn fail(e: bunker_core::BunkerError) -> ! {
    eprintln!("the phone refuses: {e}");
    std::process::exit(1)
}
