# bigner_core

Rust core of Bigner: seeds, keys, ERC-4527 QR messages, transaction decoding,
review and signing. Exposed to Kotlin through uniffi 0.29 proc-macros
(package `uniffi.bigner_core`, library `libbigner_core.so`). All exports are
synchronous.

The `uniffi-bindgen` binary is behind the `cli` feature (host only):

    cargo run -p bigner_core --features cli --bin uniffi-bindgen -- \
        generate --library target/debug/libbigner_core.so --language kotlin --out-dir <dir>

## Flow

1. Setup: `generate_mnemonic()` or `validate_mnemonic(typed)`, then store the
   returned phrase (Android Keystore-encrypted, app side).
2. Pairing: `export_account(phrase, 200)` and loop `next_part()` on screen.
   In MetaMask choose "Add hardware wallet" and then "QR-based"; Rabby works the same way.
3. Signing: feed every camera string to a `UrDecoder` until `complete`, then
   `review_sign_request(phrase, result.cbor, testnet)` and show the `TxReview`.
   On approval call `sign_request(phrase, result.cbor, testnet, 200)` with the
   same bytes and loop the returned encoder's `next_part()`.

## Functions

```kotlin
fun coreVersion(): String
fun generateMnemonic(): String                                   // 24 words
fun validateMnemonic(phrase: String): String                     // normalised phrase
fun deriveAddress(mnemonic: String, index: UInt): String         // EIP-55, m/44'/60'/0'/0/index
fun masterFingerprint(mnemonic: String): String                  // 8 hex chars
fun exportAccount(mnemonic: String, maxFragmentLen: UInt): UrEncoder          // ur:crypto-hdkey
fun reviewSignRequest(mnemonic: String, requestCbor: ByteArray, testnet: Boolean): TxReview
fun signRequest(mnemonic: String, requestCbor: ByteArray, testnet: Boolean,
                maxFragmentLen: UInt): UrEncoder                 // ur:eth-signature
```

Every function that can fail throws a subclass of `BignerException` (Rust
`BignerError`, a flat error). `e.message` is the user-facing text:

| Variant | Meaning |
|---|---|
| `InvalidMnemonic` | wrong word, word count or checksum |
| `InvalidQr` | not a UR, wrong UR type, corrupt or mismatched frame |
| `NotSupported` | typed data (EIP-712) or personal message: not supported yet |
| `WrongChain` | request or transaction chain id isn't 56 (or 97 when `testnet`) |
| `WrongAccount` | other path, other wallet fingerprint, or address mismatch |
| `CannotDisplay` | contract call/creation, access list or other content Bigner can't show |
| `Malformed` | bad CBOR/RLP, trailing bytes, oversize, data-type mismatch |
| `Internal` | randomness or derivation failure |

## Objects

```kotlin
class UrDecoder() {
    fun receive(frame: String): DecodeProgress   // throws on bad/mismatched frames
    fun result(): ScannedUr?                     // non-null once complete
    fun reset()
}
class UrEncoder {
    fun nextPart(): String   // single-part: always the same string; multi-part: endless fountain
    fun partCount(): UInt    // 1 = static QR
}
```

`UrDecoder` accepts only `eth-sign-request` and is case-insensitive. Repeated
reads of the same frame are ignored, so it is fine to feed every camera
result. It caps frames at 4096 chars, 1024 fragments and 96 KiB per message,
and stops accepting frames after 4x the fragment count plus 64 distinct ones. Frames from a different
code are refused; call `reset()` to scan again.

## Records

```kotlin
data class DecodeProgress(complete: Boolean, urType: String, framesReceived: UInt, totalParts: UInt)
data class ScannedUr(urType: String, cbor: ByteArray)
data class TxReview(
    title: String,            // "Send BNB", "Send token", "Approve token spending", "Revoke token approval"
    chainName: String, chainId: ULong,
    fromAddress: String, accountIndex: UInt,
    txType: String,           // "Legacy (EIP-155)" | "EIP-1559"
    fields: List<ReviewField>,
    warnings: List<String>,
    signingHash: String,      // 0x keccak256 of the signed payload
    requestId: String?)       // UUID
data class ReviewField(label: String, value: String, kind: FieldKind)
enum class FieldKind { ADDRESS, AMOUNT, TOKEN_AMOUNT, RAW }
```

`fields` lists the action's fields first (e.g. To, Amount, or Token, Spender,
Allowance). For contract calls, "BNB sent with call" comes next. Then come
Max network fee, Gas limit, Gas price (or Max fee per gas and Max priority
fee) and Nonce. Show them in order. Amounts are exact decimals.

## What is refused

- Chain id other than 56 (97 with `testnet = true`) in the request or the
  transaction. A missing request chain id is also refused.
- Derivation paths other than `m/44'/60'/0'/0/i`, a source fingerprint that
  isn't this seed's, or an `address` that isn't the derived one.
- Data types 2 and 3 (not supported yet). Typed transactions other than 0x02.
  Pre-EIP-155 legacy transactions. Non-empty access lists.
- Non-canonical RLP, trailing bytes, unknown CBOR keys, oversize inputs.
- Calldata other than strictly encoded ERC-20 `transfer` and `approve`.
  Contract creation is refused too.

Calldata goes through `display::HANDLERS`. Each handler says whether it knows
`(chain, to, selector)` and renders a title plus fields. The ERC-20 handler is
the first one, and an ERC-7730 handler can be appended later. Token symbols
and decimals come only from `display::token_info`.

## Secrets

Inside the core, the phrase, seed and entropy are held in `Zeroizing`
buffers. Strings crossing the FFI (the phrase passed in, the generated
phrase returned) are JVM strings and cannot be wiped by Rust.

## Test vectors

`tests/vectors.rs` holds sign requests built the way MetaMask builds them
(ethereumjs + Keystone's JS UR registry) and signatures from Python
eth_account. `tests/xcheck/run.sh` regenerates them and checks Bigner's
output with the JS libraries.
