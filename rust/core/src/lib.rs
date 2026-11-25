//! Bigner core: everything that touches keys, transactions or QR payloads.
//! The Android app is a thin UI over these functions.

uniffi::setup_scaffolding!();

/// Version of the core library, shown in the app's about screen.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
