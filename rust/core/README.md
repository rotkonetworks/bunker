# bigner_core

Rust core of Bigner: seeds, keys, ERC-4527 QR messages, transaction decoding,
review and signing. Exposed to Kotlin through uniffi 0.29 proc-macros
(package `uniffi.bigner_core`, library `libbigner_core.so`). All exports are
synchronous.

The `uniffi-bindgen` binary is behind the `cli` feature (host only):

    cargo run -p bigner_core --features cli --bin uniffi-bindgen -- \
        generate --library target/debug/libbigner_core.so --language kotlin --out-dir <dir>

The `bigner-tokenlist` maintainer tool is behind the `tools` feature (host
only, see [Signed token list](#signed-token-list)). Neither feature is enabled
for the Android library.

## Flow

1. Setup: `generate_mnemonic()` or `validate_mnemonic(typed)`, then store the
   returned phrase (Android Keystore-encrypted, app side).
2. Pairing: `export_account(phrase, 200)` and loop `next_part()` on screen.
   In MetaMask choose "Add hardware wallet" and then "QR-based"; Rabby works the same way.
3. Signing: feed every camera string to a `UrDecoder` until `complete`, then
   `review_sign_request_public(xpub, result.cbor, testnet)` (or
   `review_sign_request(phrase, ...)`) and show the `TxReview`. On approval
   unlock the phrase and call
   `sign_request(phrase, xpub, result.cbor, testnet, 200)` with the same
   `xpub` string and the same bytes the review used. Then loop the returned
   encoder's `next_part()`. The phrase is needed only here, so there is one
   unlock per signature.
4. Token list (optional): a scan whose `urType` is `bigner-token-list` goes
   to `verify_token_list(result.cbor)` and an import screen. The app keeps
   the bytes and passes them to `review_sign_request_public_with_tokens` and
   `sign_request_with_tokens` (the same bytes to both).

`xpub` is `account_xpub(phrase)`, computed once when the phrase is stored and
kept by the app. It is public data: the m/44'/60'/0' extended public key and
the master fingerprint, written as
`[73c5da0a/44'/60'/0']xpub6DCo...` (BIP 380 key origin plus a BIP 32 `xpub`).
`review_sign_request_public` parses it strictly:

- exactly that origin, with 8 lowercase hex digits;
- a mainnet `xpub` at depth 3, child 0';
- text that re-encodes to itself.

Anything else throws `Malformed`.

Both review functions go through one code path (`request::check_public`,
then `request::build_review_public`), so they run the same checks and return
the same `TxReview`:

- request parsing;
- chain;
- path m/44'/60'/0'/0/i;
- fingerprint and address match;
- every display rule.

With the phrase, the account key is derived from the seed first.
`sign_request` takes the phrase and the account xpub the review used, and
redoes everything from the bytes. It first requires
`AccountPub::from_seed(seed)` to equal the parsed xpub exactly (public key,
chain code, depth, parent fingerprint, child number and master fingerprint),
so a tampered cached xpub, which would change the review's "From" line,
also stops the signature (`WrongAccount`). It then runs the same public check,
derives the signing key and requires its address to equal the one the public
check derived. `tests/vectors.rs` checks
that both review functions agree, results and errors alike, on every vector,
every truncation and every single-bit mutation.

## Functions

```kotlin
fun coreVersion(): String
fun generateMnemonic(): String                                   // 24 words
fun validateMnemonic(phrase: String): String                     // normalised phrase
fun bip39EnglishWords(): List<String>                            // the 2048 BIP39 English words, for the word picker
fun deriveAddress(mnemonic: String, index: UInt): String         // EIP-55, m/44'/60'/0'/0/index
fun masterFingerprint(mnemonic: String): String                  // 8 hex chars
fun exportAccount(mnemonic: String, maxFragmentLen: UInt): UrEncoder          // ur:crypto-hdkey
fun accountXpub(mnemonic: String): String                        // "[fp/44'/60'/0']xpub...", public
fun reviewSignRequest(mnemonic: String, requestCbor: ByteArray, testnet: Boolean): TxReview
fun reviewSignRequestPublic(accountXpub: String, requestCbor: ByteArray, testnet: Boolean): TxReview
fun signRequest(mnemonic: String, accountXpub: String, requestCbor: ByteArray,
                testnet: Boolean, maxFragmentLen: UInt): UrEncoder  // ur:eth-signature
fun tokenListKeySet(): Boolean                                   // false: this build refuses every token list
fun verifyTokenList(tokenList: ByteArray): TokenListInfo         // a scanned ur:bigner-token-list
fun reviewSignRequestPublicWithTokens(accountXpub: String, requestCbor: ByteArray, testnet: Boolean,
                                      tokenList: ByteArray?): TxReview
fun signRequestWithTokens(mnemonic: String, accountXpub: String, requestCbor: ByteArray, testnet: Boolean,
                          tokenList: ByteArray?, maxFragmentLen: UInt): UrEncoder
```

The functions without `WithTokens` are the `WithTokens` ones with no list.

Every function that can fail throws a subclass of `BignerException` (Rust
`BignerError`, a flat error). `e.message` is the user-facing text:

| Variant | Meaning |
|---|---|
| `InvalidMnemonic` | wrong word, word count or checksum |
| `InvalidQr` | not a UR, wrong UR type, corrupt or mismatched frame |
| `NotSupported` | typed data (EIP-712) or personal message: not supported yet |
| `WrongChain` | request or transaction chain id isn't 56 (or 97 when `testnet`) |
| `WrongAccount` | other path, other wallet fingerprint, address mismatch, or (signing) an account xpub that is not this seed's |
| `CannotDisplay` | contract call/creation, access list or other content Bigner can't show |
| `Malformed` | bad CBOR/RLP, trailing bytes, oversize, data-type mismatch, malformed account xpub |
| `Internal` | randomness or derivation failure |
| `InvalidTokenList` | token list with a bad signature, format or chain, or a build without a token list key |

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

`UrDecoder` accepts only `eth-sign-request` and `bigner-token-list`, and is
case-insensitive. Repeated
reads of the same frame are ignored, so it is fine to feed every camera
result. It caps frames at 4096 chars, and messages at 1024 fragments and 96 KiB
(sign requests) or 2048 fragments and 512 KiB (token lists),
and stops accepting frames after 4x the fragment count plus 64 distinct ones. Frames from a different
code are refused; call `reset()` to scan again.

Each multi-part frame's fountain header is checked before the `ur` crate
sees it: the sequence number inside the part must equal the one in the UR
text and be non-zero, and the part count, message length and message
checksum must stay the same for the whole scan. The `ur` crate does not
check the message checksum, so the decoder verifies the CRC-32 of the
reassembled message itself; on a mismatch it throws and starts over.

## Records

```kotlin
data class DecodeProgress(complete: Boolean, urType: String, framesReceived: UInt, totalParts: UInt)
data class ScannedUr(urType: String, cbor: ByteArray)   // urType: "eth-sign-request" | "bigner-token-list"
data class TokenListInfo(sequence: ULong, issuedAt: ULong, count: UInt, chainId: ULong,
                         ignored: List<String>)          // entries that contradict built-in tokens
data class TxReview(
    title: String,            // "Send BNB", "Send token", "Approve token spending", "Revoke token approval",
                              // or an ERC-7730 descriptor's intent ("Swap", "Mint GM Token", ...)
    chainName: String, chainId: ULong,
    fromAddress: String, accountIndex: UInt,
    txType: String,           // "Legacy (EIP-155)" | "EIP-1559"
    fields: List<ReviewField>,
    details: List<ReviewField>, // "More details": call arguments `fields` does not show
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

Warnings the core adds on its own (all in `warnings`):

- ERC-20 `transfer`/`approve` on a contract that is not in the token list:
  "Unknown contract: this may not be a token (it could be an NFT approval or
  another contract). Only approve if you trust it." ERC-721
  `approve(address,uint256)` has the same selector, so this comes first.
- Approvals of at least 2^255 show "Unlimited"; approvals of at least 2^128
  base units, or 10^15 whole tokens of a listed token, are shown with a
  near-unlimited warning.
- A maximum network fee above 0.05 BNB, and a maximum fee above the BNB sent
  when some is sent.
- A token whose signed-list entry was ignored because it contradicts a
  built-in token (see [Signed token list](#signed-token-list)), once per
  entry the transaction touches.

## What is refused

- Chain id other than 56 (97 with `testnet = true`) in the request or the
  transaction. A missing request chain id is also refused.
- Derivation paths other than `m/44'/60'/0'/0/i`, a source fingerprint that
  isn't this seed's, or an `address` that isn't the derived one.
- Data types 2 and 3 (not supported yet). Typed transactions other than 0x02.
  Pre-EIP-155 legacy transactions. Non-empty access lists.
- Non-canonical RLP, trailing bytes, unknown CBOR keys, oversize inputs.
- Calldata other than strictly encoded ERC-20 `transfer` and `approve`, or a
  function of a vendored ERC-7730 descriptor that Bigner fully supports (see
  below). Contract creation is refused too.

Calldata goes through `display::HANDLERS`. Each handler says whether it knows
`(chain, to, selector)` and renders a title plus fields. The ERC-20 handler is
first, the ERC-7730 handler (`erc7730.rs`) second. Token symbols and decimals
come only from `display::Tokens`, carried on each `Call`.

## ERC-7730 clear signing

Descriptors from the clear-signing registry
(github.com/ethereum/clear-signing-erc7730-registry, CC0) are vendored in
`erc7730/descriptors/`, cut down to their chain 56 deployments.
`erc7730/update.sh` regenerates them from the pinned registry commit
(`7010e0b2ffb31d5f1b1f718e1bb61ccc4fdda1a5`); NOTICE records the source.
They are compiled in and parsed once. The registry's descriptors use schema
line 2 (line 1 is deprecated), and Bigner reads line 2 only.

A call is matched by chain id 56, a deployment address, and a selector that
Bigner computes itself as keccak256 of the type-only signature taken from the
`display.formats` key. The descriptor's own selector strings are ignored. The
arguments are decoded strictly by `abi.rs`, which re-encodes them and requires
the same bytes. The title is the descriptor's `intent`. The fields are
"Protocol" (descriptor owner, e.g. "Ondo Finance"), "Contract" (contract name
and address), then the descriptor's fields in order.

| Descriptor | Functions shown |
|---|---|
| Ondo GMTokenLimitOrder `0x96b5…5D48` | createBuy/SellOrderExactIn/Out, cancelOrder |
| Ondo GMTokenManager `0x91f8…B299` | mintWithAttestation, redeemWithAttestation |
| 1inch AggregationRouterV4 / V5 | swap |
| 1inch AggregationRouterV6 | swap, cancelOrder, increaseEpoch |
| KyberSwap MetaAggregationRouterV2 | swap |
| Velora (ParaSwap) AugustusSwapper v5 | simpleSwap, simpleBuy, multiSwap, megaSwap, directUniV3Swap, swapOnUniswap(Fork), buyOnUniswap(Fork), swapOnZeroXv2/v4(WithPermit) |
| Velora AugustusSwapper v6.2 | swapExactAmountIn/Out(Pro), …OnUniswapV2/V3, …InOnCurveV1/V2 |
| Uniswap Permit2 | approve |

The other functions in those files are refused. The unit test
`erc7730::tests::support_matches_snapshot` pins this list.

Supported:

- **Paths:** calldata parameters (bare or `#.`), tuple members by name, array
  elements by index (`.[i]`, negative counts from the end), and `@.value`,
  `@.to`, `@.from`.
- **Field groups:** a group with only a `path` is flattened.
- **References:** `$ref` to `$.display.definitions.*`, plus
  `$.metadata.constants.*` in address parameters.
- **Formats:**
  - `raw`.
  - `addressName`: shows the full address. With `types: ["token"]`, a known
    token's symbol is shown in front. An address listed in `senderAddress` is
    shown as this account; any other zero address is shown with
    "(zero address)".
  - `tokenAmount`:
    - Token from `tokenPath` or `token`. An address listed in
      `nativeCurrencyAddress` is shown in BNB.
    - `threshold`/`message` are honoured, and an amount at or above the
      threshold adds a warning.
    - Below the threshold, an amount of at least 2^128 base units (or 10^15
      whole tokens of a listed token or BNB) adds a near-unlimited warning.
    - An unknown token shows the raw integer and the token contract address,
      with a warning, never a symbol.
  - `amount`: BNB, with `threshold`/`message` (and the threshold warning).
  - `date` with `encoding: timestamp`, shown as UTC. The all-ones value of a
    type too wide to be a date (Permit2's uint48 2^48 - 1, uint64, uint256)
    is shown as "never expires"; uint32's maximum is a real date (2106).
  - `duration`: HH:MM:SS.
  - `unit`: `base` and `decimals`.
  - `enum`: from `$.metadata.enums`. A value outside the list is refused.
- **Visibility:** `visible` absent, `always` and `optional` fields are shown.
  `never` fields are not shown as fields, but their path must still resolve
  against the decoded call, and their values appear in the details.
- **Every argument is on the review.** Each leaf of the decoded arguments
  (array elements by index, an empty array as one entry) is either shown by a
  field (its `path`, or the `tokenPath` of a shown `tokenAmount`, whose token
  the amount names) or listed in `details` with its ABI name, e.g.
  `data.partner` or `execution.desc.feeReceivers[0]` ("argument N" for an
  unnamed one), and a raw value: full EIP-55 addresses, decimal integers, hex
  bytes (a `bytes` value states its length and is cut after 128 bytes).
  `erc7730::tests::every_argument_is_on_the_review` checks this for every
  supported function.
- **Fees:** a leaf whose nearest name is in `erc7730::FEE_NAMES` (`partner`,
  `feePercent`, `partnerAndFee`, `feeReceivers`, `feeAmounts`, `networkFee`,
  `totalNetworkFee`) adds a warning when it is non-zero or non-empty, shown
  or not, e.g. "This transaction may pay a fee to 0x... (data.partner)".
  `partnerAndFee` is shown raw; Bigner does not unpack it.

Refused, for the whole transaction (never a partial view):

- **Formats:** `calldata` (nested calls), `nftName`, `tokenTicker`, `chainId`,
  `interoperableAddressName`, and any other format.
- **Parameters:** unknown parameters, `chainId`/`chainIdPath` on
  `tokenAmount`, `date` with `blockheight`, and `unit` with an SI `prefix`.
- **Paths:** slices (`[a:b]`, `[-20:]`), iteration (`[]`), `$.`/`@.chainId`
  roots, and paths that don't fit the signature.
- **Field and group shapes:**
  - A `tokenAmount` without a token address.
  - `addressName` on a non-address.
  - A shown field without a label or format.
  - Constant `value` fields, `separator`, `encryption`, and rule-object
    `visible`.
  - Groups with a label or `iteration`.
- **Signature types:** `int`, `string`, `fixed` and any type outside
  address/bool/uintN/bytesN/bytes, tuples and arrays.
- **Descriptors:** duplicate selectors in one descriptor, and a deployment
  bound by two descriptors.
- **Calldata:** anything that is not the canonical encoding, including
  trailing bytes. 1inch API swaps carry a 4-byte tracking suffix after the
  arguments, so they are refused.

Not covered: the registry has no chain 56 deployment for WETH/WBNB
wrap/unwrap, CoW Protocol, the Uniswap routers or PancakeSwap. The OKX DEX
router descriptors were left out because every function in them reads
addresses through byte slices. EIP-712 descriptors (e.g. `permit`) are not
used, because typed data is not supported yet.

## Tokens

`display::Tokens` is the only source of symbols and decimals: the built-in
table `BSC_TOKENS` first, then the signed token list, if the app passed one.
Every entry in `BSC_TOKENS` names its source:

- BSC-USD (USDT), USDC, WBNB, BTCB and ETH.
- Ondo Global Markets: USDon, AAPLon, ALBon, AMDon, COINon, ENLVon, GOOGLon,
  MSFTon, NVDAon, QQQon, SLVon, SPYon and TSLAon. Source: Ondo's address page
  and its linked token CSV.
- xStocks: AAPLx, NVDAx and TSLAx. Source: the issuer's public API.

Symbol and decimals were read from each contract on chain 56. Binance bStocks
are not listed, because no issuer source for their addresses was found.

## Signed token list

Tokens beyond `BSC_TOKENS` come from a list the maintainer signs offline. The
phone scans it as `ur:bigner-token-list` and verifies it against a public key
compiled into the app. Without that key nobody can add or relabel a token.

### Format (`tokenlist.rs`)

```text
envelope = [ body: bstr, signature: bstr .size 64 ]
body     = { 1: 1            ; format version
             2: chain id     ; 56, or 97 for testnet
             3: sequence     ; 1 ..= 2^63 - 1; every new list uses a higher one
             4: issued at    ; unix seconds, shown only
             5: [* entry] }  ; sorted by address, strictly ascending
entry    = [ address: bstr .size 20, symbol: tstr, decimals: uint,
             name: tstr, issuer: tstr ]
```

- **Signature:** Ed25519 over `"bigner-token-list-v1" || body`, checked with
  `ed25519-dalek`'s `verify_strict` before the body is parsed.
- **Encoding:** canonical CBOR only. Definite lengths, shortest-form
  integers and lengths, and map keys 1 to 5 in order. Both the envelope and
  the body must re-encode to the exact input bytes.
- **Limits:** 5000 entries and 512 KiB.
- **Symbols:** 1 to 16 characters from `A-Z a-z 0-9 . - _ + $`, with at least
  one letter. "BNB" in any letter case is refused. No two symbols in a list
  may be equal, letter case ignored.
- **Names and issuers:** 1 to 64 printable ASCII characters, single spaces,
  none at the ends.
- **Other fields:** decimals at most 36, and no zero address.

The list is refused as a whole if any of these rules fails.

### Use in reviews

The core keeps no list state. `review_sign_request_public_with_tokens` and
`sign_request_with_tokens` both verify the bytes they are given on every
call. They share one lookup (`display::Tokens`), so for the same inputs the
review and the signing path build the same `TxReview`. A unit test checks
this.

- **Lookup order:** the built-in table first, then the list.
- **Ignored entries:** a list entry is ignored if its address is in the
  built-in table with another symbol or decimals, or if it uses a built-in
  token's symbol (letter case ignored) at another address. A review that
  touches an ignored entry gets a warning. Amounts are shown by symbol alone,
  so a second "USDT" would read as the real one. `TokenListInfo.ignored`
  lists these entries for the import screen, and the tool refuses to build a
  list that has any.
- **Labels:** a token from the list is shown as `2.5 FOO (token list #7)`.
  Its token field reads `FOO 0x... (Foo Corp, issuer Example; token list #7)`.
- **Chain:** a list for chain 56 is used only with testnet off, and a list for
  chain 97 only with testnet on. Otherwise it is ignored.
- **Failures:** a list that fails verification is an `InvalidTokenList` error
  for both review and signing, never silently dropped.

Rollback protection lives in the app. It stores the highest sequence it has
accepted for each chain and refuses a lower one. Removing the list keeps
that number, and only Wipe resets it.

### Setting the key

`TOKEN_LIST_PUBLIC_KEY` in `src/tokenlist.rs` ships as 32 zero bytes. With a
zero key every list is refused with "Token list signing key not set in this
build", and the zero key is never handed to the curve code. To enable lists,
generate a key and replace that one constant with the line `keygen` prints:

```rust
pub const TOKEN_LIST_PUBLIC_KEY: [u8; 32] = [ /* 32 bytes from keygen */ ];
```

Tests sign with their own key, passed as a parameter to the internal
`review_public_with_key` / `sign_with_key`. Neither is exported over the FFI,
and there is no runtime setter.

### Maintainer tool

```sh
cd rust
# Once, on an offline machine. Writes the secret key (mode 0600, never
# overwrites) and prints the public key and the constant to paste.
cargo run --features tools --bin bigner-tokenlist -- keygen --out tokenlist.key

# For each release of the list: a JSON array of
# {"address": "0x...", "symbol": "...", "decimals": 18, "name": "...", "issuer": "..."}.
cargo run --features tools --bin bigner-tokenlist -- build \
    --entries tokens.json --sequence 8 --key tokenlist.key --out list.bin
#   [--chain 97] [--issued-at <unix>] [--frames list.ur.txt] [--fragment 400]

# Check a list against a public key.
cargo run --features tools --bin bigner-tokenlist -- inspect --pubkey <hex> list.bin
```

`build` sorts the entries by address and checks mixed-case addresses as
EIP-55. It refuses a fragment size that would give more QR parts than the
app accepts (2048). It refuses entries that the app would refuse or ignore. It then reads
the signed list back under the matching public key, and writes `list.bin`
plus `list.bin.ur.txt`: the UR frames, one per line. For a multi-part list
these are the pure fragments followed by as many fountain frames. Show them as
an animated QR in a loop, for example by rendering each line with `qrencode`.

Size guide: 700 entries with 40-character names come to about 63 KB. At the
default 400-byte fragment that is 158 parts (316 frames in the file).
`tests/tokenlist_tool.rs` (run with `--features tools`) runs keygen, build and
inspect, then feeds the frames to `UrDecoder`.

## Dependencies and advisories

- RUSTSEC-2026-0387 (crypto-bigint, timing variability in operations meant
  to be constant-time; patched in crypto-bigint 0.7.6): k256 0.13 pulls in
  crypto-bigint 0.5.5, for which there is no patched release. Bigner uses
  k256 0.14 and bip32 0.6, which resolve to crypto-bigint 0.7.11. The
  signature and xpub vectors in `tests/vectors.rs` (eth_account and the JS
  `hdkey`) pass unchanged on the new versions.
- RUSTSEC-2026-0374 (`basic-toml` unmaintained) comes from `uniffi_bindgen`,
  which only runs on the build host to generate the Kotlin bindings.
- Run `cargo audit` in `rust/` to check again.

## Secrets

Inside the core, the phrase, seed and entropy are held in `Zeroizing`
buffers. Strings crossing the FFI (the phrase passed in, the generated
phrase returned) are JVM strings and cannot be wiped by Rust.

## Test vectors

`tests/vectors.rs` holds sign requests built the way MetaMask builds them
(ethereumjs + Keystone's JS UR registry) and signatures from Python
eth_account. `tests/xcheck/run.sh` regenerates them and checks Bigner's
output with the JS libraries.

`tests/erc7730.rs` renders `tests/erc7730_vectors.txt`. Its calldata comes from
two sources outside this crate's encoder. Some are real transactions from the
registry's own test files: Ondo's BSC mints, redeems and limit orders, plus
1inch, KyberSwap, Velora and Permit2 calls replayed at the BSC address. The
rest were encoded with Foundry's `cast calldata`. It also covers the
refusals: wrong chain, wrong contract, unknown selector, unsupported format
or path, a malformed tuple, and trailing calldata.
