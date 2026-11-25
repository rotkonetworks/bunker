package net.rotko.bigner

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.KeyGenerator
import javax.crypto.Mac
import javax.crypto.SecretKey

/**
 * HMAC-SHA256 over the public-data cache, under its own Android Keystore key.
 *
 * The key needs no user authentication (the cache is read at start-up, before
 * any unlock) and is separate from the seed key. It is created only when the
 * cache is written, which always follows an unlock of the phrase; a missing
 * key at load time means the cache is refused, never re-keyed and accepted.
 */
class CacheMac {
    /** The MAC function for an existing key, or null when there is none. */
    fun existing(): ((ByteArray) -> ByteArray)? = loadKey()?.let(::macOf)

    /** The MAC function, creating the key if needed. Call only when writing the cache. */
    fun forWriting(): (ByteArray) -> ByteArray = macOf(loadKey() ?: generateKey())

    fun delete() {
        runCatching { keyStore().deleteEntry(KEY_ALIAS) }
    }

    private fun macOf(key: SecretKey): (ByteArray) -> ByteArray = { data ->
        Mac.getInstance(ALGORITHM).run {
            init(key)
            doFinal(data)
        }
    }

    private fun keyStore(): KeyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }

    private fun loadKey(): SecretKey? = runCatching { keyStore().getKey(KEY_ALIAS, null) as? SecretKey }.getOrNull()

    private fun generateKey(): SecretKey = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_HMAC_SHA256, KEYSTORE).run {
        init(
            KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_VERIFY)
                .setDigests(KeyProperties.DIGEST_SHA256)
                .build(),
        )
        generateKey()
    }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val KEY_ALIAS = "bigner.cache-mac.v1"
        const val ALGORITHM = "HmacSHA256"
    }
}
