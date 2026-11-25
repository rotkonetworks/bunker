package net.rotko.bigner

import android.os.Build
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import kotlinx.coroutines.suspendCancellableCoroutine
import javax.crypto.Cipher
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** The user dismissed the prompt; not an error worth showing. */
class AuthCancelled : Exception("Cancelled")

/** The prompt failed for good (lockout, no hardware...). Message is user-facing. */
class AuthFailed(message: String) : Exception(message)

/**
 * Wraps BiometricPrompt around a Keystore [Cipher] (per-use key, so the
 * CryptoObject is what authorises the one operation).
 *
 * API 30+: strong biometric or device credential. API 26-29: strong biometric
 * only, because older Keystore per-use keys cannot be unlocked by a PIN.
 */
class Authenticator(private val activity: FragmentActivity) {
    private val allowed: Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) BIOMETRIC_STRONG or DEVICE_CREDENTIAL else BIOMETRIC_STRONG

    /** Null when a prompt can be shown, otherwise why not. */
    fun unavailableReason(): String? = when (BiometricManager.from(activity).canAuthenticate(allowed)) {
        BiometricManager.BIOMETRIC_SUCCESS -> null
        BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                "Set a screen lock (PIN, pattern or password) in Android settings first."
            } else {
                "Enrol a fingerprint in Android settings first."
            }
        BiometricManager.BIOMETRIC_ERROR_NO_HARDWARE, BiometricManager.BIOMETRIC_ERROR_HW_UNAVAILABLE ->
            "This phone has no usable strong biometric or screen lock for the keystore."
        BiometricManager.BIOMETRIC_ERROR_SECURITY_UPDATE_REQUIRED -> "Android needs a security update before the keystore can be used."
        else -> "The phone cannot authenticate you right now."
    }

    /** Shows the prompt and returns [cipher] once it may be used. Throws [AuthCancelled] or [AuthFailed]. */
    suspend fun authenticate(cipher: Cipher, title: String, subtitle: String): Cipher {
        unavailableReason()?.let { throw AuthFailed(it) }
        // BiometricPrompt silently does nothing once the fragment state is
        // saved (app in background); fail instead of waiting forever.
        if (!activity.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED) || activity.supportFragmentManager.isStateSaved) {
            throw AuthCancelled()
        }
        return suspendCancellableCoroutine { cont ->
            val prompt = BiometricPrompt(
                activity,
                ContextCompat.getMainExecutor(activity),
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                        val authed = result.cryptoObject?.cipher
                        if (authed == null) {
                            cont.resumeWithException(AuthFailed("The keystore did not return the unlocked key."))
                        } else {
                            cont.resume(authed)
                        }
                    }

                    override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                        if (!cont.isActive) return
                        val cancelled = errorCode == BiometricPrompt.ERROR_USER_CANCELED ||
                            errorCode == BiometricPrompt.ERROR_NEGATIVE_BUTTON ||
                            errorCode == BiometricPrompt.ERROR_CANCELED
                        cont.resumeWithException(if (cancelled) AuthCancelled() else AuthFailed(errString.toString()))
                    }
                    // onAuthenticationFailed: one bad attempt; the prompt stays open.
                },
            )
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle(title)
                .setSubtitle(subtitle)
                .setAllowedAuthenticators(allowed)
                .apply { if (allowed and DEVICE_CREDENTIAL == 0) setNegativeButtonText("Cancel") }
                .build()
            cont.invokeOnCancellation { prompt.cancelAuthentication() }
            prompt.authenticate(info, BiometricPrompt.CryptoObject(cipher))
        }
    }
}
