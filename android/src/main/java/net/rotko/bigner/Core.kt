package net.rotko.bigner

/** Thin wrapper over the Rust core, so screens never touch JNA directly. */
object Core {
    /** The core's version, or the load error if the native library is missing. */
    fun version(): Result<String> = runCatching { uniffi.bigner_core.coreVersion() }
}
