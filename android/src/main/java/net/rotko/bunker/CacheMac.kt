package net.rotko.bunker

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
 *
 * [keyAlias] names the key: the token list state ([TokenListState]) uses a
 * key of its own, and so does the blind signature record ([BlindRecord]).
 */
class CacheMac(private val keyAlias: String = KEY_ALIAS) {
    /** Whether the key exists. */
    fun exists(): Boolean = loadKey() != null

    /** The MAC function for an existing key, or null when there is none. */
    fun existing(): ((ByteArray) -> ByteArray)? = loadKey()?.let(::macOf)

    /** The MAC function, creating the key if needed. Call only when writing the cache. */
    fun forWriting(): (ByteArray) -> ByteArray = macOf(loadKey() ?: generateKey())

    fun delete() {
        runCatching { keyStore().deleteEntry(keyAlias) }
    }

    private fun macOf(key: SecretKey): (ByteArray) -> ByteArray = { data ->
        Mac.getInstance(ALGORITHM).run {
            init(key)
            doFinal(data)
        }
    }

    private fun keyStore(): KeyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }

    private fun loadKey(): SecretKey? = runCatching { keyStore().getKey(keyAlias, null) as? SecretKey }.getOrNull()

    private fun generateKey(): SecretKey = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_HMAC_SHA256, KEYSTORE).run {
        init(
            KeyGenParameterSpec.Builder(keyAlias, KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_VERIFY)
                .setDigests(KeyProperties.DIGEST_SHA256)
                .build(),
        )
        generateKey()
    }

    companion object {
        private const val KEYSTORE = "AndroidKeyStore"
        private const val KEY_ALIAS = "bunker.cache-mac.v1"
        const val TOKEN_LIST_KEY_ALIAS = "bunker.tokenlist-mac.v1"
        const val BLIND_RECORD_KEY_ALIAS = "bunker.blind-mac.v1"
        private const val ALGORITHM = "HmacSHA256"
    }
}
