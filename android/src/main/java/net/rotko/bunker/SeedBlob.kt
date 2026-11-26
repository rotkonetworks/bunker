package net.rotko.bunker

/**
 * On-disk layout of the encrypted phrase:
 * `version(1) | ivLen(1) | iv | AES-GCM ciphertext with 16-byte tag`.
 * Pure Kotlin; the crypto itself lives in [SeedVault].
 */
class SeedBlob(val iv: ByteArray, val ciphertext: ByteArray) {
    fun encode(): ByteArray = byteArrayOf(VERSION, iv.size.toByte()) + iv + ciphertext

    companion object {
        const val VERSION: Byte = 1
        const val GCM_TAG_BITS = 128

        /** Additional authenticated data: binds the ciphertext to its purpose and format. */
        val AAD: ByteArray = "bunker-seed-v1".toByteArray(Charsets.US_ASCII)

        fun decode(bytes: ByteArray): SeedBlob? {
            if (bytes.size < 2 || bytes[0] != VERSION) return null
            val ivLen = bytes[1].toInt() and 0xff
            if (ivLen !in 12..16) return null
            val ctStart = 2 + ivLen
            // At least the GCM tag plus one byte of plaintext.
            if (bytes.size < ctStart + GCM_TAG_BITS / 8 + 1) return null
            return SeedBlob(bytes.copyOfRange(2, ctStart), bytes.copyOfRange(ctStart, bytes.size))
        }
    }
}
