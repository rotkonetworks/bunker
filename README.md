# Bunker

Cold signer for BNB Smart Chain.

Bunker is an air-gapped cold signer for BNB Smart Chain. It runs on an
offline Android phone that holds your seed. Transactions come in through the
camera as QR codes, the phone decodes and shows what they do, and the
signature goes back out as a QR code. The phone never needs a network
connection, and the app does not request the INTERNET permission.

Bunker is an independent project. It is not affiliated with BNB Chain.

## Status

Early, untested on devices. The app creates or imports one recovery phrase,
stores it encrypted under an Android Keystore key, pairs with MetaMask and
Rabby, and scans, reviews and signs BNB transfers, ERC-20 transfers,
approvals and allowance changes, WBNB wrapping, PancakeSwap swaps and
liquidity (v2 Router, v3 SwapRouter, Smart Router, Universal Router) and the
aggregator calls described in `rust/core/README.md`.

## Pairing with MetaMask and Rabby

Bunker pairs over QR codes using the ERC-4527 QR-hardware-wallet flow. On the
home screen choose "Connect to MetaMask / Rabby" and scan the code from the
hot wallet (MetaMask: Add hardware wallet, then QR-based; Rabby works the same
way). Then, for each transaction, scan the hot wallet's QR code with Bunker,
check the review screen, approve, and scan the signature back.

## Token lists

Bunker knows a small built-in set of BEP-20 tokens. Any other token shows as
its contract address and a raw amount. A signed token list adds more: the
maintainer signs it offline and shows it as an animated QR code
(`ur:bunker-token-list`). Bunker checks the signature against a public key
built into the app before importing anything.

- Scan the list from the scan screen, or from Settings ("Scan a token list").
  Check the list number, issue date and token count on the confirmation
  screen, then Import.
- Tokens from the list are marked "token list #N" on the review screen. A
  list entry can never relabel a built-in token: such entries are ignored,
  with a warning.
- Bunker refuses a list older than the newest one it has accepted for that
  chain. Removing the list in Settings keeps that record; only Wipe resets
  it. The record carries an HMAC under its own Keystore key.
- Builds with no key set refuse every list. See
  [rust/core/README.md](rust/core/README.md#signed-token-list) for the
  format, the key constant and the maintainer tool.

## How the recovery phrase is stored

- AES-256-GCM, with a key generated inside the Android Keystore (StrongBox
  when available, otherwise the TEE). The key never leaves secure hardware.
- Every use needs a fresh authentication (timeout 0). On Android 11+ that is
  a strong biometric or the screen lock; on Android 8-10 only a strong
  biometric can unlock a per-use key.
- The key works only while the phone is unlocked, and is invalidated when
  the screen lock is removed. It is created with "invalidated by biometric
  enrollment" set; on Android 11+, where the screen lock can also unlock it,
  Android may not apply that flag (not yet verified on devices). If the key
  is invalidated, wipe Bunker and import the phrase again.
- The ciphertext is in the app's no-backup directory, and backup is off.
- Words are entered with Bunker's own keyboard, which only offers words from
  the BIP39 list: there is no text field, so the system keyboard, autofill
  and the clipboard never see the phrase. A newly created phrase stays
  covered until you tap to show it, and is covered again whenever Bunker
  leaves the screen.
- Addresses, the pairing code and the account xpub are cached as public
  data, so viewing them and reviewing a transaction need no unlock. Only
  Approve asks, once, to decrypt the phrase and sign.
- The cache carries an HMAC-SHA256 under a second Keystore key (no user
  authentication, created when the cache is written). A cache that fails the
  MAC is ignored and rebuilt by an unlock. Signing also checks that the
  account xpub the review used belongs to the phrase, so an altered cache
  cannot show one account and sign for another.

## Layout

- `rust/core` - `bunker_core`: parsing, hashing and signing, exposed to
  Kotlin through uniffi.
- `android/` - the Kotlin + Jetpack Compose app (`net.rotko.bunker`).

## Building

Requirements: JDK 17, the Android SDK with NDK 28.2.13676358, Rust with the
`aarch64-linux-android`, `armv7-linux-androideabi` and `x86_64-linux-android`
targets, and [cargo-ndk](https://github.com/bbqsrc/cargo-ndk).

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
echo "sdk.dir=$ANDROID_HOME" > local.properties

./gradlew :android:assembleDebug     # android/build/outputs/apk/debug/Bunker-debug.apk
./gradlew :android:assembleRelease   # android/build/outputs/apk/release/Bunker.apk (unsigned without keystore.properties)
```

The Gradle build compiles `rust/core` with cargo-ndk and generates the
Kotlin bindings itself; no separate Rust step is needed.

Supply chain:

- The Gradle wrapper pins the distribution's SHA-256
  (`distributionSha256Sum`).
- `gradle/verification-metadata.xml` pins the SHA-256 of every Maven
  artifact the build resolves, and Gradle refuses any other. After changing
  a dependency, regenerate it with all three tasks in one run, and review
  the diff:
  `./gradlew --write-verification-metadata sha256 --no-build-cache --rerun-tasks :android:assembleDebug :android:assembleRelease :android:testDebugUnitTest`
- Every cargo call in the Gradle build uses `--locked`, so Rust crates come
  from `rust/Cargo.lock` exactly. A release build is
signed only when a `keystore.properties` file (with `storeFile`,
`storePassword`, `keyAlias`, `keyPassword`) exists in the repository root.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
