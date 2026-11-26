package net.rotko.bunker

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import androidx.core.util.AtomicFile
import java.io.File
import java.security.KeyStore
import java.security.ProviderException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec

/** Why the vault could not be used. Messages are user-facing. */
sealed class VaultException(message: String, cause: Throwable? = null) : Exception(message, cause) {
    class NoScreenLock(cause: Throwable?) : VaultException(
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            "Set a screen lock (PIN, pattern or password) in Android settings first."
        } else {
            "Set a screen lock and enrol a fingerprint in Android settings first."
        },
        cause,
    )

    class KeyInvalidated(cause: Throwable?) : VaultException(
        "The key protecting this key set is no longer usable (for example the screen lock " +
            "was removed or the biometrics changed). Delete the key set and import it again from your backup.",
        cause,
    )

    class Corrupt : VaultException("This key set's stored wallet is unreadable. Delete the key set and import it again.")
}

/**
 * The seed of one key set, encrypted with AES-256-GCM under a key that
 * never leaves the Android Keystore (StrongBox when the device has it,
 * otherwise the TEE).
 *
 * The key needs a fresh user authentication for every single use (timeout 0),
 * so every encrypt and decrypt goes through a BiometricPrompt bound to the
 * [Cipher]: [encryptCipher] / [openForDecrypt] return an initialised cipher
 * that only works after the prompt succeeds.
 *
 * The ciphertext lives in noBackupFilesDir ([KeySetFiles.seedFile]); the
 * app also disables backup. Each key set has its own [keyAlias]
 * ([KeySetFiles.aliases]); the format and key parameters are the same for all.
 */
class SeedVault(seedFile: File, private val keyAlias: String) {
    private val file = AtomicFile(seedFile)

    fun hasSeed(): Boolean = file.baseFile.exists()

    /** A fresh key (any old one is deleted) and a cipher ready to encrypt after authentication. */
    fun encryptCipher(): Cipher {
        deleteKey()
        val key = generateKey()
        return try {
            Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key) }
        } catch (e: KeyPermanentlyInvalidatedException) {
            throw VaultException.KeyInvalidated(e)
        }
    }

    /** Encrypts [phrase] with an authenticated cipher and writes it atomically. Does not wipe [phrase]. */
    fun store(authenticated: Cipher, phrase: ByteArray) {
        authenticated.updateAAD(SeedBlob.AAD)
        val blob = SeedBlob(authenticated.iv, authenticated.doFinal(phrase))
        val out = file.startWrite()
        try {
            out.write(blob.encode())
            file.finishWrite(out)
        } catch (e: Exception) {
            file.failWrite(out)
            throw e
        }
    }

    /** Reads the ciphertext and prepares a decrypting cipher for the prompt. */
    fun openForDecrypt(): Sealed {
        val blob = runCatching { file.readFully() }.getOrNull()?.let(SeedBlob::decode) ?: throw VaultException.Corrupt()
        val key = loadKey() ?: throw VaultException.KeyInvalidated(null)
        val cipher = try {
            Cipher.getInstance(TRANSFORMATION).apply {
                init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(SeedBlob.GCM_TAG_BITS, blob.iv))
            }
        } catch (e: KeyPermanentlyInvalidatedException) {
            throw VaultException.KeyInvalidated(e)
        }
        return Sealed(cipher, blob)
    }

    class Sealed internal constructor(val cipher: Cipher, private val blob: SeedBlob) {
        /** The phrase as UTF-8 bytes. The caller must wipe the array. */
        fun decrypt(authenticated: Cipher): ByteArray {
            authenticated.updateAAD(SeedBlob.AAD)
            return try {
                authenticated.doFinal(blob.ciphertext)
            } catch (e: javax.crypto.AEADBadTagException) {
                throw VaultException.Corrupt()
            }
        }
    }

    /** Deletes the ciphertext and the key. */
    fun wipe() {
        file.delete()
        deleteKey()
    }

    /** Whether a Keystore key exists under this vault's alias. */
    fun hasKey(): Boolean = runCatching { loadKey() != null }.getOrDefault(false)

    /** "StrongBox", "TEE", "software" or null when there is no key. For Settings only. */
    fun keyStorage(): String? {
        val key = loadKey() ?: return null
        return runCatching {
            val info = SecretKeyFactory.getInstance(key.algorithm, KEYSTORE).getKeySpec(key, KeyInfo::class.java) as KeyInfo
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                when (info.securityLevel) {
                    KeyProperties.SECURITY_LEVEL_STRONGBOX -> "StrongBox"
                    KeyProperties.SECURITY_LEVEL_TRUSTED_ENVIRONMENT -> "TEE"
                    KeyProperties.SECURITY_LEVEL_SOFTWARE -> "software"
                    else -> "unknown"
                }
            } else {
                @Suppress("DEPRECATION")
                if (info.isInsideSecureHardware) "secure hardware" else "software"
            }
        }.getOrNull()
    }

    private fun keyStore(): KeyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }

    private fun loadKey(): SecretKey? = keyStore().getKey(keyAlias, null) as? SecretKey

    /** Deletes the Keystore key only (a store that never finished). */
    fun deleteKey() {
        runCatching { keyStore().deleteEntry(keyAlias) }
    }

    private fun generateKey(): SecretKey {
        val sdk = Build.VERSION.SDK_INT
        if (sdk >= Build.VERSION_CODES.P) {
            try {
                return generateKey(strongBox = true)
            } catch (_: ProviderException) {
                // StrongBoxUnavailableException, or a StrongBox that rejects
                // this spec: fall back to the TEE.
                deleteKey()
            }
        }
        return generateKey(strongBox = false)
    }

    private fun generateKey(strongBox: Boolean): SecretKey {
        val builder = KeyGenParameterSpec.Builder(keyAlias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setRandomizedEncryptionRequired(true)
            .setUserAuthenticationRequired(true)
            .setInvalidatedByBiometricEnrollment(true)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // Timeout 0: every use needs its own authentication, by strong
            // biometric or by the device PIN/pattern/password. Note: with
            // both types allowed, AOSP binds the key to the lock-screen SID,
            // so setInvalidatedByBiometricEnrollment may have no effect here
            // (unverified on devices); removing the screen lock still
            // invalidates the key.
            builder.setUserAuthenticationParameters(
                0,
                KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL,
            )
        } else {
            // Before API 30, per-use keys can only be unlocked by a biometric.
            @Suppress("DEPRECATION")
            builder.setUserAuthenticationValidityDurationSeconds(-1)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            builder.setUnlockedDeviceRequired(true)
            if (strongBox) builder.setIsStrongBoxBacked(true)
        }
        return try {
            KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).run {
                init(builder.build())
                generateKey()
            }
        } catch (e: java.security.InvalidAlgorithmParameterException) {
            // "Secure lock screen must be enabled" / "At least one biometric must be enrolled".
            throw VaultException.NoScreenLock(e)
        } catch (e: IllegalStateException) {
            throw VaultException.NoScreenLock(e)
        }
    }

    companion object {
        /** Deletes any Android Keystore entry by alias; for [KeySetFiles]. */
        fun deleteKeystoreAlias(alias: String) {
            runCatching { KeyStore.getInstance(KEYSTORE).apply { load(null) }.deleteEntry(alias) }
        }

        private const val KEYSTORE = "AndroidKeyStore"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
    }
}
