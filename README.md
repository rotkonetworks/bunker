# Bunker

Made by Rotko Networks (https://rotko.net)

Cold signer for BNB Smart Chain.

Bunker is an air-gapped cold signer for BNB Smart Chain. It runs on an
offline Android phone that holds your seed. Transactions come in through the
camera as QR codes, the phone decodes and shows what they do, and the
signature goes back out as a QR code. The phone never needs a network
connection, and the app does not request the INTERNET permission.

Bunker is an independent project. It is not affiliated with BNB Chain.

## Status

Early, untested on devices. The app holds one or more named wallets ("key
sets"), each created or imported (a 24-word recovery phrase, or SLIP-39
shares; it also restores from SLIP-39 shares and Banana Split QR backups)
and stored encrypted under its own Android Keystore key. It pairs with
MetaMask and
Rabby, and scans, reviews and signs BNB transfers, ERC-20 transfers,
approvals and allowance changes, WBNB wrapping, PancakeSwap swaps and
liquidity (v2 Router, v3 SwapRouter, Smart Router, Universal Router) and the
aggregator calls described in `rust/core/README.md`.

It also signs two kinds of off-chain request, shown in full or refused:

- EIP-712 typed data (MetaMask's `eth_signTypedData_v4`) on BNB Smart Chain:
  EIP-2612 permits for any token, Permit2 approvals and transfers
  (PancakeSwap's and Uniswap's Permit2) and 1inch limit orders. Bunker parses and hashes the typed data itself and shows every
  member. The review starts with a warning that the signature sends nothing
  now but can let someone move tokens later. Typed data it cannot show is
  refused: "Bunker can't show this typed data, so it won't sign it."
- Personal messages (`personal_sign`), only when they are readable text.
  Hex blobs, hashes and transactions disguised as messages are refused.

## Pairing with MetaMask and Rabby

Bunker pairs over QR codes using the ERC-4527 QR-hardware-wallet flow. Open a
key set under Key sets, choose "Connect to MetaMask / Rabby" and scan the
code from the hot wallet (MetaMask: Add hardware wallet, then QR-based; Rabby works the same
way). Then, for each transaction, scan the hot wallet's QR code with Bunker,
check the review screen, approve, and scan the signature back.

## Key sets

The home screen lists every key set: its name, wallet kind (24 words,
SLIP-39 2-of-3, ...), master fingerprint and first address. "+" adds one
(name it, then create or import). Opening one shows addresses 0 to 4 (tap
for a QR), the pairing code, the backup type with "Show recovery phrase" and
"Check my backup", Rename, and Delete key set (type DELETE, then unlock with
that key set's own key; a key set whose key was invalidated is deleted on the
typed confirmation alone). Deleting removes that key set's files and
Keystore keys only. Settings -> Wipe everything removes all of them.

Each request names the master fingerprint of the wallet it is for (the
ERC-4527 key path's source fingerprint). Bunker picks the key set with that
fingerprint and the review says "Signing with: <name> (<fingerprint>),
account #i"; the same key set then signs. No match: "No key set on this
phone matches this request (fingerprint ...)". A request that names no
fingerprint is signed only when the phone has exactly one key set. The same
seed cannot be stored twice: an import whose fingerprint an existing key set
has is refused, so a fingerprint always names one key set. A key set whose
public cache is not loaded has no known fingerprint, so imports and requests
ask for it to be unlocked first.

Upgrading from 0.1 moves the one stored wallet into key set 1, named "Main":
the encrypted file and the cache are renamed into `keysets/1/`, and key set 1
keeps 0.1's Keystore keys, so nothing is re-encrypted and no unlock is
needed.

## BNB Smart Chain Testnet

Bunker signs for BNB Smart Chain (chain 56). To sign on BNB Smart Chain
Testnet (chain 97), turn on Testnet in Settings; a TESTNET bar then runs
across the top of every screen. One setting covers transactions, EIP-712
typed data and personal messages that name a chain. Any other chain is
refused.

- Scanning a chain 97 request with Testnet off doesn't just fail. The
  review screen says "This is a BNB Smart Chain Testnet request (chain 97).
  Turn on Testnet in Settings to sign it." and offers "Turn on Testnet". That
  button flips the setting and reviews the same request again, with no
  second scan. A chain 56 request with Testnet on gets the reverse: "Turn off
  Testnet".
- A chain 97 review starts with a banner: "TESTNET — BNB Smart Chain Testnet
  (chain 97). Not real funds." The chain line reads "BNB Smart Chain Testnet
  (97)" or "BNB Smart Chain (56)".
- PancakeSwap swaps and WBNB wrapping are shown on chain 97 too: the v2
  Router, v3 SwapRouter, Smart Router, both Universal Routers, PancakeSwap's
  Permit2 and WBNB at their BSC Testnet addresses (from PancakeSwap's
  developer docs, each checked on chain 97; see rust/core/README.md). Each
  chain's addresses work on that chain only.
- On chain 97 the only built-in token is the testnet WBNB. Any other token
  shows its contract address and a raw amount with the usual
  unknown-contract warning, unless a signed token list for chain 97 is
  imported. A mainnet token address never shows its mainnet symbol on chain
  97, nor the reverse. The other protocols' descriptors (1inch, KyberSwap,
  Velora, Ondo, Uniswap's Permit2) are for chain 56 only.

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

## Backups: recovery phrase, SLIP-39 shares, Banana Split

Each key set is one wallet of one of two kinds:

- **BIP39 recovery phrase** (12 to 24 words). "Add key set" -> "Create"
  makes 24 words; "Import" takes a phrase, or recovers one from a Banana
  Split backup.
- **SLIP-39 shares** ("Create" -> "Split into shares"). The wallet's
  256-bit secret is split into N shares of 33 words, any M of which restore
  it (one group, 2 <= M <= N <= 16; presets 2 of 3 and 3 of 5). Fewer than M
  shares reveal nothing. An optional passphrase (typed twice) encrypts the
  secret; a wrong passphrase gives a different, empty wallet without an
  error. Shares are created without the extendable flag (ext = 0) and with
  iteration exponent 1, so devices whose firmware predates that flag can
  read them; restore accepts shares with or without it.

SLIP-39 trade-offs, also shown before creation:

- A SLIP-39 wallet has no 24-word form. It can be restored in Bunker,
  Trezor or Keystone; most phone and browser wallets cannot restore it.
- An existing 24-word wallet cannot be converted: a SLIP-39 wallet has new
  addresses, and the funds have to be moved to them.
- The shares are shown once, one at a time, and then checked (two words
  from each of M shares). Bunker stores the wallet's master secret, never
  the shares or the passphrase, so it cannot show the shares again.

Restoring:

- **SLIP-39** ("Import" -> "SLIP-39 shares"): type each share with
  Bunker's keyboard (the 1024-word SLIP-39 list). Each share's checksum and
  its fit with the shares already entered are checked as it is added;
  progress is shown per backup ("1 of 2 shares entered", or groups for
  multi-group backups from other devices). Then the passphrase (empty
  allowed), and Bunker shows the first address so you can confirm it is the
  wallet you expect before storing it. 128-, 256- and 512-bit backups are
  accepted (20, 33 or 59 words).
- **Banana Split** ("Import" -> "Restore from Banana Split"): scan
  the printed QR codes (plain JSON, not UR). That screen accepts nothing
  but Banana Split shares, each at most 2048 characters. Once enough are
  scanned, type the passphrase printed with them; the recovered text must be
  an English BIP39 phrase, and is stored as a normal BIP39 wallet marked
  "restored from Banana Split". Make Banana Split backups at
  [bs.parity.io](https://bs.parity.io), ideally on a computer that is
  offline while you use it, since the phrase is typed into that page.

A key set's Backup section shows the kind and backup method ("24-word
recovery phrase", "SLIP-39 shares: any 2 of 3", "12-word recovery phrase,
restored from Banana Split"). "Check my backup" asks for four random words
of the phrase, or for enough shares and the passphrase, and compares them
with the stored wallet inside the core (after an unlock).

Passphrases are typed on Bunker's own ASCII keyboard, like the words: the
system keyboard never sees them.

## How the wallet is stored

Every key set is stored the same way, separately: its own files under
`keysets/<id>/` and its own two Keystore keys (`bunker.seed.v1.ks<id>` and
`bunker.cache-mac.v1.ks<id>`; key set 1 keeps 0.1's `bunker.seed.v1` and
`bunker.cache-mac.v1`). Ids are never reused. The name is sealed with the
key set's cache key and bound to its id.

- AES-256-GCM, with a key generated inside the Android Keystore (StrongBox
  when available, otherwise the TEE). The key never leaves secure hardware.
- Every use needs a fresh authentication (timeout 0). On Android 11+ that is
  a strong biometric or the screen lock; on Android 8-10 only a strong
  biometric can unlock a per-use key.
- The key works only while the phone is unlocked, and is invalidated when
  the screen lock is removed. It is created with "invalidated by biometric
  enrollment" set; on Android 11+, where the screen lock can also unlock it,
  Android may not apply that flag (not yet verified on devices). If the key
  is invalidated, delete that key set and import it again.
- The ciphertext is in the app's no-backup directory, and backup is off.
- What is encrypted is the core's wallet secret: a format byte, the kind,
  and either the normalised phrase (plus whether it came from Banana
  Split) or the SLIP-39 master secret with the share parameters (identifier,
  flags, thresholds; no share, no passphrase). The app passes it to the core
  as bytes and wipes its copy after each use; the core wipes its own.
- Words are entered with Bunker's own keyboard, which only offers words from
  the BIP39 (or SLIP-39) list: there is no text field, so the system keyboard, autofill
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

## Roadmap

These are ideas taken from Zigner (Parity Signer / Polkadot Vault lineage).
Only the features are taken. Zigner is GPL, so any of these would be
written from scratch here.

- **On-device event log.** A local, append-only log of what happened on the
  phone: wallet created, imported or wiped; recovery phrase or shares shown;
  backups exported; transactions and messages signed, and requests refused,
  with the signing hash; failed unlocks; token lists imported or removed. The
  log never leaves the phone except as a QR code the user asks for. Clearing
  it is itself logged.
- **Logging of online events.** Today Bunker shows the air-gap status
  (airplane mode, Wi-Fi, Bluetooth, NFC) only while the app is open. Zigner records every
  time it finds the device online as a "device was online" event and keeps
  a sticky danger flag. The flag stays set, with a warning on the home
  screen, until the user acknowledges it, and the acknowledgement is logged
  too. The same for Bunker would show whether the signer was ever online
  while it held the seed, not just whether it is offline now.
- **Signing history view.** A list of past signatures from that log, with
  the review summary for each, so the user can check what the phone has
  signed against what the hot wallet broadcast.
- **Security alert screen.** One place that lists the current exposure
  problems (radios, USB debugging, a past online event) and what to do about
  each, as Zigner's "exposed" alert does.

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

## Verify a release

Releases are built by GitHub Actions from a `v*` tag
([release.yml](.github/workflows/release.yml)). Each release has the APK
(`Bunker-v<version>.apk`), `SHA256SUMS` and `SHA256SUMS.sig`, an ssh
signature over `SHA256SUMS` by the release key.

Put this line in a file named `allowed_signers`:

```text
release@rotko.net ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIE0+JfF50nSlAguayT98Y72VbDlHpACf6m8s1gALvV5s
```

Then, in the directory with the three downloaded files:

```sh
ssh-keygen -Y verify -f allowed_signers -I release@rotko.net -n file \
  -s SHA256SUMS.sig < SHA256SUMS
sha256sum -c SHA256SUMS
```

The first command must print `Good "file" signature for release@rotko.net`,
the second `Bunker-v<version>.apk: OK`.

The APK is signed with a certificate whose SHA-256 is:

```text
d728121670177cc1760883c755a692067b455faab015e0ba13c0a5d43031c340
```

Check it with `apksigner` from the Android SDK build-tools:

```sh
apksigner verify --print-certs Bunker-v<version>.apk
```

It must print `Signer #1 certificate SHA-256 digest:` followed by that
value, and no other signer. Android keeps the certificate of an installed
app, so an update signed with any other key will not install over it.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
