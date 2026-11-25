# AGENTS.md - Bigner

Bigner is an air-gapped cold signer for BNB Smart Chain: an offline Android
phone that holds the seed, scans transactions from MetaMask or Rabby as QR
codes (ERC-4527), shows what they do and returns signatures as QR codes.

## Rules

- Clean-room codebase, Apache-2.0. Do not copy code from Zigner, Parity
  Signer / Polkadot Vault or any GPL source. MIT/Apache code (Keystone
  firmware, AirGap) may be ported: record each source in NOTICE.
- All parsing, hashing and signing live in `rust/core`. Kotlin only draws
  screens and moves bytes between the camera and the core.
- The device decodes every transaction and computes its hash itself. Nothing
  shown on the review screen comes from the hot wallet's description.
- Chain ID 56 only (97 when testnet is switched on). Anything the review
  screen cannot show is refused, never skipped.
- No INTERNET permission, ever.
- Theme colours from BNB Chain's brand page (#F0B90B, #0B0E11, white). No
  BNB Chain logo, no "official" wording.

## Layout

- `rust/core` - `bigner_core`, uniffi 0.29 proc-macro FFI.
- `android/` - Kotlin + Jetpack Compose app, `net.rotko.bigner`.
