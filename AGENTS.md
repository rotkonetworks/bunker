# AGENTS.md - Bunker

Bunker is an air-gapped cold signer for BNB Smart Chain: an offline Android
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
  BNB Chain logo, no "official" wording. The UI follows bunker.rotko.net:
  `docs/design.md`, with tokens in `ui/Tokens.kt` (paper #F3EFE4 for text,
  square corners, bundled OFL fonts).
- The phone blocks screenshots (FLAG_SECURE). To see the UI, render it on the
  JVM: `./gradlew :android:testDebugUnitTest --tests '*ScreenshotTest*'
  -Proborazzi.record=true`. The PNGs go to `android/build/outputs/roborazzi/`.

## Layout

- `rust/core` - `bunker_core`, uniffi 0.29 proc-macro FFI.
- `android/` - Kotlin + Jetpack Compose app, `net.rotko.bunker`.

## Releasing

The version is set in one place: `appVersionName` in
`android/build.gradle.kts` (versionCode follows from it).

0. No plain version tag without `docs/release-checklist.md` run by hand on a
   real phone, on a release candidate (`vX.Y.Z-rc1`) of the same commit. CI
   draws fake cameras and cannot see what a finger finds.
1. Bump `appVersionName` (e.g. `0.2.0`), commit, push `master`, wait for CI.
2. Tag and push the tag: `git tag -a v0.2.0 -m "Bunker 0.2.0"` then
   `git push origin v0.2.0`. A pre-release tag carries a suffix
   (`v0.2.0-rc1`); the part before `-` must still equal `appVersionName`.
3. `.github/workflows/release.yml` checks the tag against `appVersionName`,
   builds the release APK unsigned, signs it with apksigner
   (`BUNKER_KEYSTORE_BASE64`, `BUNKER_KEY_ALIAS`, `BUNKER_KEYSTORE_PASSWORD`),
   fails unless the certificate SHA-256 is the pinned one, writes
   `SHA256SUMS` signed with `BUNKER_RELEASE_SSH_KEY` (`ssh-keygen -Y sign
   -n file`, identity release@rotko.net) and publishes a GitHub Release
   (pre-release when the tag contains `-`).
4. F-Droid (foss.rotko.net) is updated by hand from the release APK, after
   checking it as in README.md "Verify a release".

CI (`.github/workflows/ci.yml`) runs rustfmt, clippy `-D warnings`
(default, `cli`, `tools`), `cargo test` and the debug build with unit tests
on Rust 1.100.0. Actions are pinned by commit SHA.
