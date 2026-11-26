package net.rotko.bunker

/** Thin wrapper over the Rust core, so screens never touch JNA directly. */
object Core {
    /** The core's version, or the load error if the native library is missing. */
    fun version(): Result<String> = runCatching { uniffi.bunker_core.coreVersion() }
}
