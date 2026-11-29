# bunker_core

Rust core of Bunker: seeds, keys, ERC-4527 QR messages, transaction decoding,
review and signing. Exposed to Kotlin through uniffi 0.29 proc-macros
(package `uniffi.bunker_core`, library `libbunker_core.so`). All exports are
synchronous.

The `uniffi-bindgen` binary is behind the `cli` feature (host only):

    cargo run -p bunker_core --features cli --bin uniffi-bindgen -- \
        generate --library target/debug/libbunker_core.so --language kotlin --out-dir <dir>

The `bunker-tokenlist` maintainer tool is behind the `tools` feature (host
only, see [Signed token list](#signed-token-list)). Neither feature is enabled
for the Android library.

## Flow

The app stores a **wallet secret**: opaque bytes made by the core (see
[Wallet secrets](#wallet-secrets)) and passed to the `wallet_*` functions,
which behave exactly like the phrase functions below. The phrase functions
are unchanged and stay for tests and tools.

1. Setup: `generate_mnemonic()` then `bip39_wallet_secret(phrase)`, or
   `slip39_create(...)`, or a restore (`Slip39Restore`, `BananaRestore`);
   store the returned secret (Android Keystore-encrypted, app side).
2. Pairing: `export_account(phrase, 200)` and loop `next_part()` on screen.
   In MetaMask choose "Add hardware wallet" and then "QR-based"; Rabby works the same way.
3. Signing: feed every camera string to a `UrDecoder` until `complete`, then
   (with several stored wallets) `sign_request_fingerprint(result.cbor)` to
   pick the wallet whose master fingerprint the request names (8 lowercase
   hex digits, or null when the request names none), then
   `review_sign_request_public(xpub, result.cbor, testnet)` (or
   `review_sign_request(phrase, ...)`) and show the `TxReview`. On approval
   unlock the phrase and call
   `sign_request(phrase, xpub, result.cbor, testnet, 200)` with the same
   `xpub` string and the same bytes the review used. Then loop the returned
   encoder's `next_part()`. The phrase is needed only here, so there is one
   unlock per signature.
4. Token list (optional): a scan whose `urType` is `bunker-token-list` goes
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

## Wallet secrets

`wallet.rs`. Versioned, parsed strictly (anything else is `Malformed`):

```text
0x01 0x01 origin(1) phrase                       BIP39: normalised English phrase, UTF-8;
                                                 origin 0 = typed/created, 1 = Banana Split
0x01 0x02 id(2) ext(1) e(1) GT(1) G(1) T(1) N(1) len(1) master_secret(len)
                                                 SLIP-39: identifier (15 bits, BE), extendable
                                                 flag, iteration exponent, group threshold and
                                                 count, member threshold (0 if G > 1), member
                                                 count (0 = unknown, i.e. restored); len 16/32/64
```

The BIP32 seed is the BIP39 seed (empty passphrase) for `Bip39`, and the
decrypted SLIP-39 master secret for `Slip39` (SLIP-0039, "BIP-32 wallets").
The SLIP-39 passphrase is applied when the shares are combined and is not
stored. `bip32` accepts 16-, 32- and 64-byte seeds only, so other SLIP-39
lengths are refused. Every `wallet_*` function takes the secret by value
and wipes it (`Zeroizing`) after use.

Signing for both kinds goes through one path, `sign_with_seed` (the phrase
exports parse the phrase and call it), so the account-xpub check and the
rebuilt review are the same.

```kotlin
fun bip39WalletSecret(phrase: String): ByteArray                  // validated, normalised
fun walletInfo(secret: ByteArray): WalletInfo                      // kind, backup text, words, SLIP-39 params
fun walletRecoveryPhrase(secret: ByteArray): List<String>          // BIP39 only; NotSupported for SLIP-39
fun walletCheckWords(secret: ByteArray, positions: List<UInt>, answers: List<String>): List<UInt>  // wrong positions
fun walletDeriveAddress(secret: ByteArray, index: UInt): String
fun walletMasterFingerprint(secret: ByteArray): String
fun walletExportAccount(secret: ByteArray, maxFragmentLen: UInt): UrEncoder
fun walletAccountXpub(secret: ByteArray): String
fun walletReviewSignRequest(secret: ByteArray, requestCbor: ByteArray, testnet: Boolean): TxReview
fun walletSignRequest(secret: ByteArray, accountXpub: String, requestCbor: ByteArray, testnet: Boolean,
                      maxFragmentLen: UInt): UrEncoder
fun walletSignRequestWithTokens(secret: ByteArray, accountXpub: String, requestCbor: ByteArray, testnet: Boolean,
                                tokenList: ByteArray?, maxFragmentLen: UInt): UrEncoder
```

## SLIP-39

`slip39.rs` implements SLIP-0039 from the specification: RS1024 checksum
("shamir" / "shamir_extendable"), GF(256) Shamir sharing with the 4-byte
HMAC digest at index 254 and the secret at 255, the four-round
PBKDF2-HMAC-SHA256 Feistel cipher (salt "shamir" + identifier unless
extendable), and two-level groups. Restore follows python-shamir-mnemonic's
rules on invalid input. The GF(256) arithmetic uses log/exp tables, so it is
not constant time; it runs only on the offline phone.

```kotlin
fun slip39EnglishWords(): List<String>                              // 1024 words, for the keyboard
fun slip39Create(threshold: UByte, shareCount: UByte, passphrase: String): Slip39NewWallet
class Slip39Restore() {
    fun addShare(words: String): Slip39Progress     // checks words, checksum, fit; throws InvalidMnemonic
    fun progress(): Slip39Progress
    fun reset()
    fun recover(passphrase: String): RecoveredWallet
    fun checkWallet(secret: ByteArray, passphrase: String): Slip39BackupCheck  // Check my backup
}
data class RecoveredWallet(secret: ByteArray, firstAddress: String, fingerprint: String, info: WalletInfo)
```

`slip39_create`: one group, 2 <= threshold <= share_count <= 16, a 256-bit
master secret from `getrandom`, extendable flag off (ext = 0, so firmware
from before the flag reads the shares; SLIP-0039 suggests ext = 1 for new
shares, see `NEW_EXTENDABLE`), iteration exponent 1,
passphrase printable ASCII. Before returning it re-parses every share from
its words, recombines every threshold-subset and decrypts the result.

`Slip39Restore` keeps shares apart by identifier (at most 4 backups) and
refuses a duplicate, a second share with the same member index, a share
beyond what its group needs, and a share whose identifier matches but whose
other common parameters differ. `checkWallet` compares the identifier and
the master secret (constant time); a different identifier with the same
secret is reported as another share set of the same wallet.

Tests (`tests/slip39.rs`): all 45 official vectors (`vectors.json` from
python-shamir-mnemonic, passphrase "TREZOR"): 15 valid ones give the
master secret and the BIP32 root `xprv` they list, 30 invalid ones are
refused, both by `combine_mnemonics` and by the restore collector. Shares
made by python-shamir-mnemonic (ext = 1 and ext = 0) combine in Bunker.
`dump_for_python` prints Bunker-made shares; `tests/xcheck/slip39.py`
checks with python-shamir-mnemonic that they are ext = 0 and combine for
every threshold-subset, and the sets it checked are kept as fixtures.

## Banana Split

`banana.rs`. A Banana Split QR code is JSON text:
`{"v":1,"t":title,"r":required,"d":"8"+base64(id || share),"n":base64(24-byte nonce)}`.
Combining and decryption (scrypt N=2^15 over the passphrase with the
title's SHA-512 as salt, XSalsa20-Poly1305) are done by
`banana_recovery` (paritytech/banana-recovery-rust, Apache-2.0, pinned git
commit). That crate panics on a zero share id or a nonce of the wrong
length, and release builds abort on panic, so each code is first checked
with the crate's own JSON parser: at most 2048 chars, only the keys
`v t r d n`, `v` absent or 1, `r` 2..255, a 24-byte nonce, `d` starting
with "8" (GF(2^8)), a body of 2..1024 bytes with share id 1..255, a title
of at most 256 characters.

```kotlin
class BananaRestore() {
    fun addQr(text: String): BananaProgress   // InvalidQr for anything that is not a share of this backup
    fun progress(): BananaProgress?
    fun reset()
    fun recover(passphrase: String): RecoveredWallet   // BIP39 wallet, origin Banana Split
}
data class BananaProgress(title: String, have: UInt, need: UInt, complete: Boolean)
```

A wrong passphrase, or a secret that is not an English BIP39 phrase, throws
`InvalidMnemonic`. Tests (`tests/banana.rs`): the crate's vectors, a set
made with the real Banana Split web app (run offline), a set made with the
crate's `encrypt`, hostile codes (zero id, short nonce, duplicate keys,
oversize) and every single-byte mutation of a share, none of which panics.

## Functions

```kotlin
fun coreVersion(): String
fun generateMnemonic(): String                                   // 24 words
fun validateMnemonic(phrase: String): String                     // normalised phrase
fun bip39EnglishWords(): List<String>                            // the 2048 BIP39 English words, for the word picker
fun deriveAddress(mnemonic: String, index: UInt): String         // EIP-55, m/44'/60'/0'/0/index
fun masterFingerprint(mnemonic: String): String                  // 8 hex chars
fun exportAccount(mnemonic: String, maxFragmentLen: UInt): UrEncoder          // ur:crypto-hdkey
fun exportAddress(accountXpub: String, index: UInt): String                  // ur:crypto-hdkey for one address: public key, full path, fingerprint; no chain code
fun accountXpub(mnemonic: String): String                        // "[fp/44'/60'/0']xpub...", public
fun reviewSignRequest(mnemonic: String, requestCbor: ByteArray, testnet: Boolean): TxReview
fun reviewSignRequestPublic(accountXpub: String, requestCbor: ByteArray, testnet: Boolean): TxReview
fun signRequest(mnemonic: String, accountXpub: String, requestCbor: ByteArray,
                testnet: Boolean, maxFragmentLen: UInt): UrEncoder  // ur:eth-signature
fun tokenListKeySet(): Boolean                                   // false: this build refuses every token list
fun verifyTokenList(tokenList: ByteArray): TokenListInfo         // a scanned ur:bunker-token-list
fun reviewSignRequestPublicWithTokens(accountXpub: String, requestCbor: ByteArray, testnet: Boolean,
                                      tokenList: ByteArray?): TxReview
fun signRequestWithTokens(mnemonic: String, accountXpub: String, requestCbor: ByteArray, testnet: Boolean,
                          tokenList: ByteArray?, maxFragmentLen: UInt): UrEncoder
```

The functions without `WithTokens` are the `WithTokens` ones with no list.

Every function that can fail throws a subclass of `BunkerException` (Rust
`BunkerError`, a flat error). `e.message` is the user-facing text:

| Variant | Meaning |
|---|---|
| `InvalidMnemonic` | wrong word, word count or checksum |
| `InvalidQr` | not a UR, wrong UR type, corrupt or mismatched frame |
| `NotSupported` | reserved (no longer used: typed data and personal messages are reviewed, see below) |
| `WrongChain` | request, transaction or typed-data domain chain id isn't 56 or 97, or they disagree |
| `TestnetRequest` | a valid chain 97 request with `testnet = false`: "This is a BNB Smart Chain Testnet request (chain 97). Turn on Testnet in Settings to sign it." |
| `MainnetRequest` | a valid chain 56 request with `testnet = true`: "This is a BNB Smart Chain mainnet request (chain 56), but Testnet is on. Turn off Testnet in Settings to sign it." |
| `WrongAccount` | other path, other wallet fingerprint, address mismatch, or (signing) an account xpub that is not this seed's |
| `CannotDisplay` | contract call/creation, access list, typed data or message, or other content Bunker can't show |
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

`UrDecoder` accepts only `eth-sign-request` and `bunker-token-list`, and is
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
data class ScannedUr(urType: String, cbor: ByteArray)   // urType: "eth-sign-request" | "bunker-token-list"
data class TokenListInfo(sequence: ULong, issuedAt: ULong, count: UInt, chainId: ULong,
                         ignored: List<String>)          // entries that contradict built-in tokens
data class TxReview(
    title: String,            // "Send BNB", "Send token", "Approve token spending", "Revoke token approval",
                              // "Move tokens with an allowance", "Increase/Decrease token allowance",
                              // an ERC-7730 descriptor's intent ("Swap", "Mint GM Token", ...), or the
                              // steps of a multicall or Universal Router call joined by " + ";
                              // typed data: "Permit token spending", "Permit: revoke token
                              // allowance" or a descriptor's intent; messages: "Sign message"
    chainName: String,        // "BNB Smart Chain" | "BNB Smart Chain Testnet";
                              // a message that names no chain: "Any chain (...)"
    chainId: ULong,           // 56 | 97; a message that names no chain: 0
    isTestnet: Boolean,       // chainId == 97: show the testnet banner
    fromAddress: String, accountIndex: UInt,
    txType: String,           // "Legacy (EIP-155)" | "EIP-1559" | "EIP-712 typed data" |
                              // "Personal message (EIP-191)"
    fields: List<ReviewField>,
    details: List<ReviewField>, // "More details": call arguments (or typed-data members) `fields` does not show
    warnings: List<String>,
    signingHash: String,      // 0x keccak256 of the signed payload (typed data: the EIP-712 digest;
                              // messages: the EIP-191 personal-message hash)
    requestId: String?,       // UUID
    kind: ReviewKind,         // TRANSACTION, TYPED_DATA or MESSAGE
    notice: String?)          // typed data and messages: the off-chain notice, shown first
data class ReviewField(label: String, value: String, kind: FieldKind)
enum class FieldKind { ADDRESS, AMOUNT, TOKEN_AMOUNT, RAW }
enum class ReviewKind { TRANSACTION, TYPED_DATA, MESSAGE }
```

`fields` lists the action's fields first (e.g. To, Amount, or Token, Spender,
Allowance). For contract calls, "BNB sent with call" comes next. Then come
Max network fee, Gas limit, Gas price (or Max fee per gas and Max priority
fee) and Nonce. Show them in order. Amounts are exact decimals.

Warnings the core adds on its own (all in `warnings`):

- ERC-20 `transfer`/`approve`/`transferFrom`/`increaseAllowance`/
  `decreaseAllowance` on a contract that is not in the token list: "Unknown
  contract: this may not be a token (it could be an NFT approval or another
  contract). Only approve if you trust it." ERC-721 `approve(address,uint256)`
  and `transferFrom(address,address,uint256)` have the same selectors, so this
  comes first.
- `transferFrom` whose `from` is not the signing account (it spends an
  allowance someone gave this account); `increaseAllowance` always says the
  resulting total is not shown, plus the near-unlimited warning when it
  applies.
- Approvals of at least 2^255 show "Unlimited"; approvals of at least 2^128
  base units, or 10^15 whole tokens of a listed token, are shown with a
  near-unlimited warning.
- A maximum network fee above 0.05 BNB, and a maximum fee above the BNB sent
  when some is sent.
- A token whose signed-list entry was ignored because it contradicts a
  built-in token (see [Signed token list](#signed-token-list)), once per
  entry the transaction touches.

## What is refused

- Chain id other than 56 or 97 in the request, the transaction or the
  typed-data domain, or a request chain id that differs from the
  transaction's or the domain's (`WrongChain`). A missing request chain id is
  also refused for transactions.
- A request for the BSC chain the `testnet` setting doesn't select. A valid
  chain 97 request with `testnet = false` is `TestnetRequest`, and a valid
  chain 56 request with `testnet = true` is `MainnetRequest`. The app offers
  to flip the setting and review the same bytes again. Both are decided once
  the request and its payload decode (including the typed-data and message
  text rules) and the chain checks above pass, and before the account and
  path checks and the review. Undecodable bytes are `Malformed`, never a
  testnet request.
- Derivation paths other than `m/44'/60'/0'/0/i`, a source fingerprint that
  isn't this seed's, or an `address` that isn't the derived one.
- Typed data (data type 2) and personal messages (data type 3) that fail the
  rules in [Typed data](#typed-data-eip-712) and
  [Personal messages](#personal-messages). Typed transactions other than 0x02.
  Pre-EIP-155 legacy transactions. Non-empty access lists.
- Non-canonical RLP, trailing bytes, unknown CBOR keys, oversize inputs.
- Calldata other than strictly encoded ERC-20 `transfer`, `approve`,
  `transferFrom`, `increaseAllowance` and `decreaseAllowance`, a function of
  an ERC-7730 descriptor that Bunker fully supports (see below), a supported
  multicall of one, or a PancakeSwap Universal Router `execute` whose every
  command Bunker decodes (see [Universal Router](#pancakeswap-universal-router)).
  Contract creation is refused too.

Calldata goes through `display::HANDLERS`, in this order: the ERC-20 handler
(`display.rs`), the Universal Router handler (`universal_router.rs`), the
multicall handler and the ERC-7730 handler (both `erc7730.rs`). Each handler
says whether it knows `(chain, to, selector)` and renders a title plus fields.
Token symbols and decimals come only from `display::Tokens`, carried on each
`Call`.

## ERC-7730 clear signing

Two sets of descriptors are compiled in:

- Vendored from the registry, in `erc7730/descriptors/` (below).
- Bunker's own, in `erc7730/local/`, dedicated to the public domain under
  CC0 1.0 (`erc7730/local/LICENSE`) so they can be submitted to the registry.
  They use only standard ERC-7730 v2 syntax. `update.sh` never touches them.

Descriptors from the clear-signing registry
(github.com/ethereum/clear-signing-erc7730-registry, CC0) are vendored in
`erc7730/descriptors/`, cut down to their chain 56 deployments.
`erc7730/update.sh` regenerates them from the pinned registry commit
(`7010e0b2ffb31d5f1b1f718e1bb61ccc4fdda1a5`); NOTICE records the source.
They are compiled in and parsed once. The registry's descriptors use schema
line 2 (line 1 is deprecated), and Bunker reads line 2 only.

A call is matched by a chain id (56; 97 for Bunker's own descriptors, see
below), a deployment address on that chain, and a selector that
Bunker computes itself as keccak256 of the type-only signature taken from the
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

Bunker's own descriptors (`erc7730/local/`):

| Descriptor | Deployment (chain 56; chain 97) | Functions shown |
|---|---|---|
| PancakeSwap v2 Router | `0x10ED…024E`; `0xD99D…50D1` | swapExactTokensForTokens, swapTokensForExactTokens, swapExactETHForTokens, swapTokensForExactETH, swapExactTokensForETH, swapETHForExactTokens, the three ...SupportingFeeOnTransferTokens swaps, addLiquidity, addLiquidityETH, removeLiquidity, removeLiquidityETH, removeLiquidityETHSupportingFeeOnTransferTokens, removeLiquidityWithPermit, removeLiquidityETHWithPermit, removeLiquidityETHWithPermitSupportingFeeOnTransferTokens |
| PancakeSwap v3 SwapRouter | `0x1b81…eB14`; the same | exactInputSingle, exactInput, exactOutputSingle, exactOutput (with deadline), unwrapWETH9, refundETH, sweepToken; `multicall(bytes[])` |
| PancakeSwap Smart Router | `0x13f4…8Dd4`; `0x9a48…3796` | exactInputSingle, exactInput, exactOutputSingle, exactOutput (no deadline), swapExactTokensForTokens, swapTokensForExactTokens (V2 style, no deadline), unwrapWETH9, refundETH, sweepToken, wrapETH; `multicall(bytes[])`, `multicall(uint256 deadline, bytes[])` |
| WBNB | `0xbb4C…095c`; `0xae13…a7cd` | deposit, withdraw |

Address sources: PancakeSwap's developer docs,
https://developer.pancakeswap.finance/contracts/v2/addresses ("Periphery",
BSC) and https://developer.pancakeswap.finance/contracts/v3/addresses
("SwapRouter (v3)" and "Smart Router", BSC), fetched 2026-11-26; WBNB is the
built-in token table's entry, and `WETH()`/`WETH9()` of all three routers
return it. Each address has code on chain 56 (`eth_getCode`), and each
selector above appears in its deployed bytecode. The comment on each entry
of `FILES` in `erc7730.rs` repeats the source.

Chain 97 (BSC Testnet) addresses come from the "BSC Testnet" rows of the same
pages, fetched 2026-11-27 (developer.pancakeswap.finance now redirects to
developer.pancake.xyz, which served them): v2 Router
`0xD99D1c33F9fC3444f8101754aBC46c52416550D1`, v3 SwapRouter
`0x1b81D678ffb9C0263b24A97847620C99d213eB14` (the mainnet address) and Smart
Router `0x9a489505a00cE272eAa5e07Dba6491314CaE3796`. The testnet WBNB,
`0xae13d989daC2f0dEbFf460aC112a837C89BAa7cd`, is what `WETH()` of the
testnet v2 Router and `WETH9()` of the testnet SwapRouter and Smart Router
return; its `symbol()` is "WBNB" and `decimals()` 18. Each has code on chain 97
(`eth_getCode`, 2026-11-27, https://bsc-testnet-rpc.publicnode.com). The
testnet SwapRouter and Smart Router bytecode is the mainnet bytecode apart
from immutables (WBNB, factory and position-manager addresses) and, for the
Smart Router, the compiler metadata. The testnet v2 Router is a different
build (shorter bytecode); every v2 selector above appears in it. The v2
Router descriptor's `nativeCurrencyAddress` names both WBNBs; `erc7730.rs`
(`WRAPPED_NATIVE`) shows each as BNB only on its own chain, and as an
(unknown) token on the other. The v3 SwapRouter and PancakeSwap's
Permit2 have the same address on both chains, so for them only the chain id
and the Testnet setting tell the chains apart.

Written but not registered: Meguri (liquid staking; `MeguriPool`, which is
also the mBNB token, `ValidatorLock` and `MeguAuction`).
`erc7730/local/meguri--calldata-MeguriPool.json`, `...-ValidatorLock.json`
and `...-MeguAuction.json` have an empty `deployments` list and are not in
`FILES`, so nothing of them is compiled into the library and Bunker refuses
every Meguri call (an mBNB or MEGU `transfer`/`approve` is the ERC-20
handler's, as for any token). The contracts are not on chain 56 or 97 yet.
They exist only on a local fork, deployed from a well-known test key: on the
real chains anyone could put another contract at those addresses, and Bunker
would label it Meguri. Once Meguri is deployed, `erc7730/meguri-deploy.sh
<chain id> <pool> <lock> <auction> <megu>` writes the addresses into the
three files (and the MEGU address into the lock's `metadata.constants`, which
its `tokenAmount` fields name with `token`) and prints the remaining steps:
the `eth_getCode` and cross-reference checks, the `FILES`, `LOCAL_FILES` and
`SUPPORTED` entries, mBNB and MEGU for the built-in token table, and this
table's rows.

| Descriptor (not registered) | Functions it will show |
|---|---|
| Meguri Pool (mBNB) | submit, requestUnlock, cancelUnlockRequest, redeem, instantRedeem, unstakeForExits, claimUnbonded, addRewards, setAllocator, setMintingPaused, setInstantRedeemFee, setBufferBps, transferOwnership, acceptOwnership |
| Meguri Validator Lock | lock, lockFor, requestUnlock (the uint256 maximum reads "All locked MEGU"), withdraw, sync, recycle |
| Meguri MEGU Auction | bid, claim, claimAndLock, recycle, sweep |

Their function signatures and parameter names are those of `forge inspect
<Contract> abi` in the Meguri repository; `erc7730::tests::meguri_*` bind the
files to made-up addresses (on chain 31337, which Bunker never signs for)
and check the selectors against forge's,
the whole review of every function (calldata from `cast calldata` and from
the Meguri site's viem encoder, `tests/meguri_vectors.txt`), and the
refusals. Left out on purpose: the pool's ERC-20 functions (the ERC-20
handler shows them) and `executeRound` (signed by the allocator's threshold
key, and its `moves[]` would need iteration). A function without arguments
or BNB (`unstakeForExits`, `sweep`, `acceptOwnership`) shows the caller,
`@.from`, because a descriptor function must show at least one field.

- **Routes:** a V2 `address[] path` shows its first and last token as the
  amounts' tokens, and every element (`path[0]`, `path[1]`, ...) in the
  details. A v3 `bytes path` is `token (20 bytes) || fee (3 bytes) || token`
  ...; the descriptors name its ends with the standard slices `path.[0:20]`
  and `path.[-20:]`. Slices are accepted only on the parameters listed in
  `erc7730::PACKED_PATHS`, where the route is decoded strictly: 20 + 23n
  bytes with 1 <= n <= 8 pools, else the call is refused. The details show
  the route in trading order, e.g. `USDT 0x55d3... -> 0.05% pool -> WBNB
  0xbb4C...`. exactOutput routes are encoded output token first (checked on
  chain: tx 0x77b5b29b... received the first token and paid the last), so the
  descriptors take the received token from `[0:20]` and the paid one from
  `[-20:]`, and the details say "encoded output token first".
- **Recipients:** any `addressName` equal to the signing account reads
  "(this account)", and a router's own address reads "(router)". The
  routers' placeholder recipients are labelled only for the functions where
  a chain-56 receipt showed where the output went; elsewhere (unwrapWETH9,
  sweepToken, ...) they stay raw addresses:
  - Smart Router 0x...01 is the sender in exactInputSingle (`senderAddress`
    in the descriptor; tx 0xe60f87ad...).
  - Smart Router 0x...02 is the router in exactInputSingle (tx
    0xb3f12a4d...), exactInput (0x718981ce...), exactOutputSingle
    (0x7ad10cf0...) and swapExactTokensForTokens (0x7703a541...).
  - v3 SwapRouter zero address is the router in exactInput (tx
    0x872c3bd1..., followed by unwrapWETH9).
  These are `erc7730::ROUTER_SELF`.
- **Router balance:** on the Smart Router an `amountIn` of 0 in
  exactInputSingle, exactInput and swapExactTokensForTokens swaps what the
  router holds (receipts of tx 0xe7fe713c... and 0x5ced6275...); it reads
  "everything the router holds of WBNB (amount 0)" (`erc7730::ROUTER_BALANCE_IF_ZERO`).
- **Multicall:** `multicall(bytes[])` and `multicall(uint256 deadline,
  bytes[])` on the two v3 routers (`erc7730::MULTICALLS`) are shown only if
  there are 1 to 8 inner calls and each one is a function of the same
  descriptor that Bunker fully shows. Nested multicalls, other functions
  (e.g. selfPermit, sweepTokenWithFee) and `multicall(bytes32, bytes[])` are
  refused. Each inner call is a numbered step: a "Step N of M" field with the
  intent, then its fields labelled "N. ...", its details labelled
  "Step N: ...", and its warnings prefixed "Step N:". The deadline, if any,
  is shown once.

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
  the amount names, unless that token is an array element such as
  `path.[0]`, which stays in the details with the rest of the route) or
  listed in `details` with its ABI name, e.g.
  `data.partner` or `execution.desc.feeReceivers[0]` ("argument N" for an
  unnamed one), and a raw value: full EIP-55 addresses, decimal integers, hex
  bytes (a `bytes` value states its length and is cut after 128 bytes).
  `erc7730::tests::every_argument_is_on_the_review` checks this for every
  supported function.
- **Fees:** a leaf whose nearest name is in `erc7730::FEE_NAMES` (`partner`,
  `feePercent`, `partnerAndFee`, `feeReceivers`, `feeAmounts`, `networkFee`,
  `totalNetworkFee`) adds a warning when it is non-zero or non-empty, shown
  or not, e.g. "This transaction may pay a fee to 0x... (data.partner)".
  `partnerAndFee` is shown raw; Bunker does not unpack it.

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
  trailing bytes, with one exception. Calldata from the 1inch Swap API ends
  with 4 bytes after the ABI-encoded arguments. 1inch does not document them
  (its docs and the router source were searched); the V6 router never reads
  past its arguments, and real chain-56 swaps carry values such as
  `4e5bdafc`, `2a6f45f2` and `854edd14`, repeated across transactions, so it
  is a tag, not a timestamp or a length-prefixed field. On the vendored
  1inch router deployments (V4, V5, V6; chain 56 only; tagged samples were
found for V5 and V6, none for V4), when the arguments
  are followed by exactly 4 bytes (an ABI encoding is whole 32-byte words,
  so the split is unambiguous), those bytes are accepted and listed in the
  details as "Extra data (1inch tracking)" in hex. Any other trailing data,
  on 1inch or any other contract, is refused.

Not covered: the registry has no chain 56 deployment for CoW Protocol or the
Uniswap routers (WBNB and PancakeSwap are covered by Bunker's own
descriptors). The OKX DEX
router descriptors were left out because every function in them reads
addresses through byte slices. The registry's `eip712` descriptors are used
for typed data, see [Typed data](#typed-data-eip-712).

## PancakeSwap Universal Router

`universal_router.rs` shows `execute(bytes commands, bytes[] inputs, uint256
deadline)` (0x3593564c) and `execute(bytes commands, bytes[] inputs)`
(0x24856bc3) on two deployments, both from
https://developer.pancakeswap.finance/contracts/universal-router/addresses
(fetched 2026-11-26) and with code on chain 56:

- `0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB`, PancakeSwap Infinity Universal
  Router (BSC row of "PancakeSwap Infinity Universal Router Addresses";
  also listed on .../contracts/infinity/resources/addresses);
- `0x1A0A18AC4BECDDbd6389559687d1A73d8927E416`, PancakeSwap v3 Universal
  Router (BSC row of "PancakeSwap v3 Universal Router Addresses").

On chain 97 (BSC Testnet), the "BSC testnet" rows of the same tables (fetched
2026-11-27), each with code on chain 97:

- `0x87FD5305E6a40F378da124864B2D479c2028BD86`, Infinity Universal Router;
- `0x9A082015c919AD0E47861e5Db9A1c7070E81A2C7`, v3 Universal Router.

Each one's bytecode has the length of its chain-56 counterpart's and differs
from it only in immutable addresses (WBNB, the factories, position
managers), so each accepts the commands of its chain-56 counterpart below.

Each command byte is an allow-revert flag (0x80) and a 7-bit command.
PancakeSwap's guide
(https://developer.pancakeswap.finance/contracts/infinity/guides/perform-a-swap)
documents the command names and every input struct below, but publishes
byte values only for PERMIT2_PERMIT (0x0a) and V3_SWAP_EXACT_IN (0x00). The
others are the values in Uniswap's command table
(https://developers.uniswap.org/docs/protocols/universal-router/concepts/commands),
of which PancakeSwap's router is a fork; that mapping is not published by
PancakeSwap. Bunker accepts a byte on a deployment only where real chain-56
`execute` calls to that deployment use it, decode strictly as the documented
struct, and (on the Infinity router) the evidence transaction's receipt logs
or balances show the documented effect:

| Byte | Command | Input | Shown as | Evidence (Infinity router) | v3 router |
|---|---|---|---|---|---|
| 0x00 | V3_SWAP_EXACT_IN | recipient, amountIn, amountOutMin, bytes path, payerIsUser | Pay, Receive at least, Recipient, Paid from, Pools; route in details | 0x50c50845... | seen |
| 0x01 | V3_SWAP_EXACT_OUT | recipient, amountOut, amountInMax, bytes path, payerIsUser | Pay at most, Receive, ...; route encoded output first | 0x4f86a46a... (received the first token) | refused |
| 0x02 | PERMIT2_TRANSFER_FROM | token, recipient, uint160 amount | Amount, From (this account, through Permit2), To | 0xc27200b8... | refused |
| 0x04 | SWEEP | token, recipient, uint160 amountMin | Token (all the router holds), At least, Recipient | 0x4371ea63... (USDT) | refused |
| 0x05 | TRANSFER | token, recipient, value | Amount, From (the router), Recipient | 0x514ec1c5... (BNB; no ERC-20 TRANSFER with a logged effect was found) | refused |
| 0x06 | PAY_PORTION | token, recipient, bips | Share (bips / 100 %), Recipient; over 10000 refused | 0xc27200b8... (30 bips paid 0.3%) | refused |
| 0x08 | V2_SWAP_EXACT_IN | recipient, amountIn, amountOutMin, address[] path, payerIsUser | as 0x00; path of 2 to 9 tokens | 0x19f6c7d7... | seen |
| 0x09 | V2_SWAP_EXACT_OUT | recipient, amountOut, amountInMax, address[] path, payerIsUser | as 0x01; `path[0]` is paid | 0x94539f54... | refused |
| 0x0a | PERMIT2_PERMIT | ((token, uint160 amount, uint48 expiration, uint48 nonce), spender, sigDeadline), signature | Token, Allowance, Spender, Allowance expires, Signature valid until; nonce and signature in details | 0xe493d890... (Permit event from PancakeSwap's Permit2) | seen |
| 0x0b | WRAP_ETH | recipient, amount | Amount, WBNB to | 0x3d5b6b3e... (v3 router) | seen |
| 0x0c | UNWRAP_WETH | recipient, amountMin | Amount (all the router holds), At least, BNB to | 0x19f6c7d7... | seen |

`universal_router::Command::evidence` lists the full hashes.

Placeholders, each confirmed on chain 56:

- Recipient 0x...01 is the sender, shown as the account with "(this
  account)"; 0x...02 is the router, "(router)" (tx 0x50c50845...: a V2 swap
  to 0x...02 paid the router, a V3 swap to 0x...01 paid the sender; tx
  0x3d5b6b3e...: WRAP_ETH to 0x...02 deposited for the router; tx
  0xf3db6cce...: UNWRAP_WETH to 0x...01 raised the sender's BNB balance by
  more than amountMin net of gas, from balances at blocks N-1 and N).
- Amount 2^255 in WRAP_ETH, and in a swap paid by the router, is the
  router's whole balance (tx 0x50c50845...: a V3 swap with it paid exactly
  what the previous step left): "everything the router holds of USDT".
- Token address 0 in SWEEP, TRANSFER and PAY_PORTION is BNB (tx
  0x514ec1c5...: a TRANSFER of token 0 and 10^14 raised the recipient's BNB
  balance by exactly 10^14). Shown for SWEEP and PAY_PORTION by the same
  rule; no receipt was checked for those two with token 0.

Each command is a numbered step ("Step N of M", fields "N. ...", details
"Step N: ..."). A step with the allow-revert flag reads "(allowed to fail)"
and adds a warning. Warnings also cover: a recipient that is neither this
account nor the router; PAY_PORTION to anyone but this account ("This may be
a fee"); every PERMIT2_PERMIT (token, amount, spender and expiry of the
allowance it sets), plus an unlimited allowance (2^160 - 1) and a spender
other than this router; unknown tokens and near-unlimited amounts; and the
two-argument `execute`, which has no deadline. Every leaf of every input is a
field or a detail; `universal_router::tests::every_argument_is_on_the_review`
checks each command.

Refused: any command byte not accepted on that deployment (see the table),
including INFI_SWAP (0x10; its Infinity
action encoding is not published in a form Bunker may use), the stable-swap
commands, BALANCE_CHECK_ERC20, batch permits and transfers, position-manager
calls and sub-plans; more than 8 commands; command and input counts that
differ; inputs that are not the canonical encoding of the documented struct
(truncated, padded, dirty); malformed routes; and any chain but 56. In a
sample of chain-56 traffic on 2026-11-26, INFI_SWAP was in about 40% of
`execute` calls to the Infinity router, so those are refused.

## Typed data (EIP-712)

`eth-sign-request` data type 2 ("eth-typed-data = 2; EIP-712 typed signing
data" in ERC-4527, whose `sign-data` for typed data is "the bytes of json
string"). MetaMask's QR keyring sends the UTF-8 text of
`JSON.stringify(typedData)` (the `eth_signTypedData_v4` document: `types`,
`primaryType`, `domain`, `message`), the account `address`, and no chain id
(Keystone's `@keystonehq/base-eth-keyring` 0.15.1, MIT, `signTypedData`;
`@metamask/eth-qr-keyring` 3.0.2 does the same). `eip712.rs` parses and hashes
it on the device; `typed_review.rs` decides what the review shows.

**Chain.** The domain's `chainId` (a JSON integer, a decimal string or a `0x`
string) must be 56 or 97, and match the `testnet` setting (otherwise
`TestnetRequest` / `MainnetRequest`). A domain without `chainId`, or with
another chain, is `WrongChain`. A request chain id is optional here; when it is
present it must be the same chain. (ERC-4527's CDDL gives `chain-id` a
default of 1; MetaMask and Keystone's keyrings omit it for typed data and
messages, so for data types 2 and 3 Bunker treats a missing request chain id
as absent rather than as chain 1, and takes the chain from the domain.)

**Parsing** (`Malformed` otherwise):

- At most 32 KiB, JSON nesting 16, 4096 JSON values, 24 types, 48 members per
  type, 64 elements per array (and as a fixed array length), 4 array
  dimensions, 512 leaves in domain and message together, names of 64
  characters (`[A-Za-z_$][A-Za-z0-9_$]*`).
- Strict JSON (`json.rs`): UTF-8 only, no byte order mark, nothing after the
  document, no duplicate member names, no raw control characters or unpaired
  surrogates in strings.
- Exactly the top-level members `types`, `primaryType`, `domain`, `message`.
- Types: each a non-empty list of `{"name", "type"}` objects; member types
  are `address`, `bool`, `string`, `bytes`, `bytes1`..`bytes32`,
  `uint8`..`uint256` and `int8`..`int256` in steps of 8, a defined struct, or
  arrays of those (`T[]`, `T[n]`), written canonically. Refused: undefined
  types, malformed types, a struct that refers to itself directly or not,
  a struct that no path from the primary type uses, a struct name that reads
  like an atomic type, `EIP712Domain` as the primary type or referenced by
  another type.
- `EIP712Domain` members only from `name` (string), `version` (string),
  `chainId` (uint256), `verifyingContract` (address), `salt` (bytes32).
- Values: the domain and every struct value have exactly their type's
  members (none missing, none extra, no `null`). Integers are JSON integers
  (no fraction or exponent), canonical decimal strings, or `0x` hex strings,
  and must fit their type (`uintN` below 2^N, `intN` in its signed range).
  Addresses are 20 bytes of hex, lower case, upper case or a valid EIP-55
  checksum. `bytesN` has exactly N bytes; `bytes` is whole bytes of `0x` hex.
  Strings must pass the printable rule (`text.rs`: no control characters
  other than line feed and tab, no direction overrides, no zero-width or other
  invisible characters, no private-use characters or noncharacters).

**Hashing**: `encodeType` (the primary type, then every referenced struct
sorted by name), `hashStruct`, `encodeData` with atomic values padded to 32
bytes (negative integers in two's complement), `bytes` and `string` hashed,
structs as their `hashStruct`, arrays as the keccak256 of their elements'
encodings; the digest is `keccak256(0x19 0x01 || domainSeparator ||
hashStruct(message))`. Checked against the EIP-712 Mail example and against
MetaMask's eth-sig-util, ethers and eth_account (see
[Test vectors](#test-vectors)).

**Display.** All or nothing, as for contract calls. In order:

1. Built-in EIP-2612 permit: the primary type's `encodeType` is exactly
   `Permit(address owner,address spender,uint256 value,uint256 nonce,uint256
   deadline)`, on any token: the domain's `verifyingContract`, which must be
   present. Title "Permit token spending" ("Permit: revoke token allowance"
   for a value of 0). Fields: Token (from `display::Tokens`, else "Unknown
   token 0x..."), Owner, Spender, Allowance ("Unlimited" at 2^255 or more),
   Valid until (a date, or "never expires (N)" past the year 9999), Permit
   nonce. Warnings: the unknown-contract warning for a token outside the
   token list; unlimited and near-unlimited permits (the same 2^128 and 10^15
   whole-token rules as approvals); an owner that is not the signing account.
2. ERC-7730 `eip712` descriptors. A descriptor applies only when the
   domain's `chainId` and `verifyingContract` are one of its deployments, its
   `context.eip712.domain` values (name, version) equal the domain's (a
   difference is a refusal), and the `encodeType` of the message's primary
   type, recomputed from the message's own `types`, equals the format key.
   Each key is parsed and must re-encode to itself at load time; the
   descriptor's own text is never trusted for the schema. Descriptors with
   `domainSeparator`, `schemas` or other binding keys are refused. Fields:
   "Protocol" (owner), "Contract" (name and verifying contract), then the
   descriptor's fields. Supported: formats `raw`, `addressName`,
   `tokenAmount`, `amount` (BNB), `date` (timestamp); paths of member names,
   `[i]`, `[]` (one field per element, labelled "(1 of 2)"; a `tokenPath`
   with `[]` takes the same element), `#.`, `@.to` (the verifying contract)
   and `@.from` (the signing account); `visible` absent, `always`,
   `optional`, `never`; groups with only `path` and `fields`. Anything else
   refuses that format.
3. Anything else is `CannotDisplay`: "Bunker can't show this typed data, so
   it won't sign it." There is no raw-JSON fallback.

| Descriptor | Deployment (chain 56) | Primary types shown |
|---|---|---|
| Uniswap Permit2 (registry) | `0x0000…78BA3` | PermitSingle, PermitBatch, PermitTransferFrom |
| 1inch Limit Order Protocol v2 (registry) | `0x1e38…6362` | Order |
| 1inch Aggregation Router V6 (registry) | `0x1111…2A65` | Order |
| PancakeSwap Permit2 (`erc7730/local/`, CC0) | `0x31c2…c768` (also chain 97) | PermitSingle, PermitBatch, PermitTransferFrom |

The registry descriptors come from the same pinned commit as the calldata
ones and are regenerated by `update.sh` (deployments cut down to chain 56).
PancakeSwap's Permit2 address is the BSC row of
https://developer.pancakeswap.finance/contracts/permit2/addresses (fetched
2026-11-26); its `DOMAIN_SEPARATOR()` on chain 56 returns the hash of
`EIP712Domain{name: "Permit2", chainId: 56, verifyingContract}`
(0x024cdb51...), as Uniswap's Permit2 does at its address (0x4142cc3c...).
Its display section is the registry's Uniswap Permit2 one. On chain 97 the
"BSC testnet" row of the same page (fetched 2026-11-27) gives the same
address; its `DOMAIN_SEPARATOR()` read on chain 97 is the hash of the domain
with `chainId` 97 (0xdf608d70...). The domain's `chainId` must be the
request's chain, so a chain 56 domain is refused with Testnet on.

Not covered: the registry's UniswapX order descriptors (Dutch, Exclusive
Dutch, V2 Dutch, Limit) bind to chain 56 only through the shared Permit2
include; their order terms are enforced only by a UniswapX reactor, and none
was confirmed on BSC, so they are not vendored and such orders are refused.
The registry descriptors match on chain 56 only, so with `testnet` on only
PancakeSwap's Permit2 and the built-in permit handler apply. The registry's chain-56 permit descriptors (the 1INCH and
Polkastarter tokens) add nothing over the built-in permit handler, and no
built-in token has one; CoW Protocol and 0x have no chain-56 EIP-712
deployment in the registry, and Ondo none at all; Safe transactions (their
`data` is a nested call), Velora/ParaSwap orders, Porto and Flying Tulip
were left out. DAI-style permits (`holder`, `allowed`) and any other type
are refused.

Stricter than MetaMask (which would sign these, Bunker refuses them as
malformed): documents with types that the primary type does not use, a
message with members its type does not define, numbers with a fraction or
exponent, and text with invisible characters; the printable rule also
refuses variation selectors and zero-width joiners, so some emoji sequences
(flags of subdivisions, joined emoji) are refused.

1inch V6 orders are shown as the registry's descriptor shows them: a
`receiver` of zero (shown "(zero address)") means the maker, this account,
receives the tokens in 1inch's Limit Order Protocol v4; `makerTraits` (in the
details, a raw integer) packs the allowed taker, expiry, nonce and flags,
which Bunker does not unpack.

**Every member is on the review.** Each leaf of the message (array elements
by index, an empty array as one entry) is shown by a field (its path, or the
token of a shown `tokenAmount`) or listed in the details by path, e.g.
`details[1].nonce` or `salt`. The domain's chain is the
review's chain, its `verifyingContract` the Contract or Token field, and its
other members are details (`domain.name`, `domain.version`, `domain.salt`).
The details end with "Primary type", "Domain hash" and "Message hash", which
a hot wallet can compare. `typed_review::tests::every_member_is_on_the_review`
checks this for every format and the built-in permit.

**The review**: `kind` TYPED_DATA, `txType` "EIP-712 typed data", the domain's
chain, `signingHash` the digest, and `notice` first on the screen: "Off-chain
signature. Signing this can let 0x... take tokens from this account later,
without another approval or transaction." (naming the message's top-level
`spender`; the permit names the token too), or, without a spender, "...
Nothing is sent now, but this signature can be used later to move funds from
this account, without another approval or transaction."

## Personal messages

`eth-sign-request` data type 3: `personal_sign`. MetaMask sends the message
bytes, the address and no chain id. Bunker signs
`keccak256("\x19Ethereum Signed Message:\n" || length || message)` only if
it can show the message as text (`message.rs`); otherwise `CannotDisplay`:

- not empty, at most 8 KiB, valid UTF-8, the printable rule above, not only
  blank space;
- not exactly 32 bytes, and not hex text of 32 bytes (a hash presented as a
  message);
- not starting with 0x19 (EIP-191 signed data), not an RLP list or a typed
  transaction byte followed by one, and not hex text of any of these.

There is no hex view and no blind signing. A request chain id, if present,
must be 56 or 97 and match the `testnet` setting (otherwise
`TestnetRequest` / `MainnetRequest`). The review then names that chain
(`chainId` 56 or 97, `isTestnet` for 97), although the signature itself is
not tied to a chain. With no request chain id, as MetaMask sends, the review's
chain reads "Any chain (a message signature is not tied to one)" with
`chainId` 0 and `isTestnet` false, whatever the setting. The field "Message" holds the text, the details its length,
`kind` is MESSAGE, `txType` "Personal message (EIP-191)", and `notice`:
"Message signature. Signing this can authorize a login or an off-chain action,
such as an order or a permission, wherever this signature is accepted. Sign
only a message you expect and understand."

## Signatures for typed data and messages

`ur:eth-signature` (ERC-4527: request id, a 65-byte r || s || v signature,
origin) with low s and v = 27 + recovery id: the
`eth_signTypedData_v4` / `personal_sign` form that MetaMask's QR keyring
returns to the dapp unchanged, and what Keystone firmware produces
(`sign_typed_data_message`, `sign_personal_message`, see NOTICE). Signing goes
through the same path as transactions: `sign_request` and the wallet-secret
exports `wallet_review_sign_request`, `wallet_sign_request` and
`wallet_sign_request_with_tokens` (both seed kinds, via `sign_with_seed`)
re-parse the bytes, rebuild the review, and require the reviewed account xpub
to be the seed's. No export was added for typed data or messages.

## Tokens

`display::Tokens` is the only source of symbols and decimals: the built-in
table of the review's chain first (`BSC_TOKENS` on 56, `BSC_TESTNET_TOKENS`
on 97; an address is looked up in its own chain's table only), then the
signed token list, if the app passed one. `BSC_TESTNET_TOKENS` holds the
testnet WBNB only (source: [ERC-7730 clear signing](#erc-7730-clear-signing)).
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
phone scans it as `ur:bunker-token-list` and verifies it against a public key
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

- **Signature:** Ed25519 over `"bunker-token-list-v1" || body`, checked with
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
  built-in table of the list's chain with another symbol or decimals, or if
  it uses a symbol of that table (letter case ignored) at another address. A review that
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
cargo run --features tools --bin bunker-tokenlist -- keygen --out tokenlist.key

# For each release of the list: a JSON array of
# {"address": "0x...", "symbol": "...", "decimals": 18, "name": "...", "issuer": "..."}.
cargo run --features tools --bin bunker-tokenlist -- build \
    --entries tokens.json --sequence 8 --key tokenlist.key --out list.bin
#   [--chain 97] [--issued-at <unix>] [--frames list.ur.txt] [--fragment 400]

# Check a list against a public key.
cargo run --features tools --bin bunker-tokenlist -- inspect --pubkey <hex> list.bin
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
  crypto-bigint 0.5.5, for which there is no patched release. Bunker uses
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
eth_account. `tests/xcheck/run.sh` regenerates them and checks Bunker's
output with the JS libraries.

`tests/pancakeswap.rs` renders `tests/pancakeswap_vectors.txt`: real chain-56
transactions (each with its hash, block and sender) to the PancakeSwap
routers, WBNB, BSC-USD and the 1inch routers, plus calls encoded with
`cast calldata`. It also covers the refusals: unknown Universal Router
commands (INFI_SWAP, stable swap), truncated inputs, malformed v3 routes,
multicalls with an unknown, nested or short inner call or too many calls,
trailing bytes on every contract but the 1inch routers, other lengths of
trailing data on those, and other chains.

`tests/pancakeswap_testnet.rs` renders `tests/pancakeswap_testnet_vectors.txt`
through whole ERC-4527 requests with Testnet on: real chain-97 transactions
to the testnet v2 Router, v3 SwapRouter, Infinity Universal Router and WBNB
(found by reading chain-97 blocks from a public RPC), and `cast` calls for
what that scan did not find (WBNB deposit and withdraw, v2
swapExactETHForTokens, a v3 Universal Router execute). It also checks that
each testnet address is refused as a chain 56 request and each mainnet
address as a chain 97 one, that PancakeSwap's Permit2 domain must name the
request's chain, and that WBNB's symbol is keyed by chain.

`tests/erc7730.rs` renders `tests/erc7730_vectors.txt`. Its calldata comes from
two sources outside this crate's encoder. Some are real transactions from the
registry's own test files: Ondo's BSC mints, redeems and limit orders, plus
1inch, KyberSwap, Velora and Permit2 calls replayed at the BSC address. The
rest were encoded with Foundry's `cast calldata`. It also covers the
refusals: wrong chain, wrong contract, unknown selector, unsupported format
or path, a malformed tuple, and trailing calldata (the 1inch tag aside).

`tests/typed_data.rs` covers typed data and personal messages with
`tests/typed_vectors.txt`, made outside this crate by
`tests/xcheck/typed.js`: sign requests built the way MetaMask's QR keyring
builds them: Keystone's `EthSignRequest.constructETHRequest` called with the
arguments `@metamask/eth-qr-keyring` 3.0.2 passes (read from its source; the
keyring itself was not run): JSON text or message bytes, no chain id, the
address. For a
PancakeSwap Permit2 PermitSingle, a Uniswap Permit2 PermitBatch and
PermitTransferFrom, two EIP-2612 permits (USDT, and an unknown token with
unlimited value and deadline), a 1inch V6 order and a sign-in message, plus
three documents Bunker hashes but will not show (the EIP-712 Mail example on
chain 56, one with every member type, nested structs, negative integers and
multi-dimensional arrays, and one with empty arrays). The digests are
MetaMask's `@metamask/eth-sig-util` 8.2.0 (V4) and ethers 6.17.0, which agree;
the signatures are eth-sig-util's for the same key, and Bunker's must match
byte for byte. `tests/xcheck/typed_check.py` recomputes every digest and
signature with Python eth_account 0.13.7 (run it on Python 3.12: eth_account
fails to import on 3.14) and recovers the signer from Bunker's signatures;
`tests/xcheck/typed_verify.js` decodes Bunker's `ur:eth-signature` with
Keystone's registry and recovers it with eth-sig-util and ethers.
`tests/xcheck/typed_run.sh` runs all three. The tests also cover the renders
(Permit2, EIP-2612), the refusals (wrong, missing or mismatched chain,
unknown primary type, another contract or domain name, an extra member or
top-level member, a cyclic or unused type, an extra domain member, duplicate
keys, out-of-range values, oversize documents, non-printable, 32-byte,
0x19-prefixed and RLP messages), review/sign parity, and truncated and
bit-flipped requests.
