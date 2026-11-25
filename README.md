# Bigner

Bigner is an air-gapped cold signer for BNB Smart Chain. It runs on an
offline Android phone that holds your seed. Transactions come in through the
camera as QR codes, the phone decodes and shows what they do, and the
signature goes back out as a QR code. The phone never needs a network
connection, and the app does not request the INTERNET permission.

Bigner is an independent project. It is not affiliated with BNB Chain.

## Status

Early skeleton. The app shell, theme and Rust core bridge are in place;
accounts, scanning and signing are not built yet.

## Pairing with MetaMask and Rabby (coming)

Bigner will pair with MetaMask and Rabby over QR codes using the
ERC-4527 QR-hardware-wallet flow: export the account to the hot wallet once,
then scan each unsigned transaction with Bigner and scan the signed result
back.

## Layout

- `rust/core` - `bigner_core`: parsing, hashing and signing, exposed to
  Kotlin through uniffi.
- `android/` - the Kotlin + Jetpack Compose app (`net.rotko.bigner`).

## Building

Requirements: JDK 17, the Android SDK with NDK 28.2.13676358, Rust with the
`aarch64-linux-android`, `armv7-linux-androideabi` and `x86_64-linux-android`
targets, and [cargo-ndk](https://github.com/bbqsrc/cargo-ndk).

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
echo "sdk.dir=$ANDROID_HOME" > local.properties

./gradlew :android:assembleDebug     # android/build/outputs/apk/debug/android-debug.apk
./gradlew :android:assembleRelease   # android/build/outputs/apk/release/android-release-unsigned.apk
```

The Gradle build compiles `rust/core` with cargo-ndk and generates the
Kotlin bindings itself; no separate Rust step is needed. A release build is
signed only when a `keystore.properties` file (with `storeFile`,
`storePassword`, `keyAlias`, `keyPassword`) exists in the repository root.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
