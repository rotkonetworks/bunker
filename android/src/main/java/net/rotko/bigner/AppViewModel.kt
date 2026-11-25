package net.rotko.bigner

import android.app.Application
import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.util.AtomicFile
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.bigner_core.BignerException
import uniffi.bigner_core.TxReview
import uniffi.bigner_core.UrEncoder
import java.io.File

enum class Screen { Home, CreateWords, CreateConfirm, Import, SetupDone, Pairing, Scan, Review, Signed, Settings, Reveal, Wipe }

/** Seed state as far as the device can tell without an unlock. */
enum class SeedState { None, Ready, Invalidated }

/**
 * All app state. Secrets (phrase words) live here only while a screen needs
 * them and are dropped when it closes; nothing secret goes through saved
 * instance state.
 */
class AppViewModel(app: Application) : AndroidViewModel(app) {
    private val vault = SeedVault(app)
    private val cacheFile = AtomicFile(File(app.noBackupFilesDir, "public.v1.txt"))
    private val prefs = app.getSharedPreferences("bigner", Context.MODE_PRIVATE)

    var screen by mutableStateOf(Screen.Home)
        private set
    var seedState by mutableStateOf(initialSeedState())
        private set
    var account by mutableStateOf(loadCache())
        private set
    var testnet by mutableStateOf(prefs.getBoolean(PREF_TESTNET, false))
        private set
    var busy by mutableStateOf(false)
        private set
    /** User-facing error for the current screen. */
    var error by mutableStateOf<String?>(null)
        private set

    // Create flow: the new phrase, held only between generation and storage.
    var newWords by mutableStateOf<List<String>>(emptyList())
        private set
    var confirmPositions by mutableStateOf<List<Int>>(emptyList())
        private set

    // Signing flow.
    private var scannedCbor: ByteArray? = null
    private var reviewTestnet = false
    var review by mutableStateOf<TxReview?>(null)
        private set
    /** The core's refusal of the scanned request; no Approve button when set. */
    var reviewRefusal by mutableStateOf<String?>(null)
        private set
    var signature by mutableStateOf<UrEncoder?>(null)
        private set

    // Settings: the phrase on screen.
    var revealedWords by mutableStateOf<List<String>>(emptyList())
        private set

    fun navigate(to: Screen) {
        error = null
        leaving(screen, to)
        screen = to
    }

    /** Clean up whatever the screen being left was holding. */
    private fun leaving(from: Screen, to: Screen) {
        if (from == to) return
        when (from) {
            Screen.Reveal -> revealedWords = emptyList()
            Screen.Review -> if (to != Screen.Signed) clearSigning()
            Screen.Signed -> clearSigning()
            else -> {}
        }
    }

    fun back() {
        when (screen) {
            Screen.Home -> {}
            Screen.CreateConfirm -> navigate(Screen.CreateWords)
            Screen.CreateWords, Screen.Import -> { dropNewPhrase(); navigate(Screen.Home) }
            Screen.Reveal, Screen.Wipe -> navigate(Screen.Settings)
            else -> navigate(Screen.Home)
        }
    }

    /** App left the foreground: hide the phrase if it is showing. */
    fun onBackground() {
        if (screen == Screen.Reveal) navigate(Screen.Settings)
    }

    fun changeTestnet(on: Boolean) {
        testnet = on
        prefs.edit().putBoolean(PREF_TESTNET, on).apply()
    }

    // ---- create / import ----

    fun startCreate() {
        error = null
        newWords = try {
            WordCheck.words(uniffi.bigner_core.generateMnemonic())
        } catch (e: BignerException) {
            error = e.message
            return
        }
        navigate(Screen.CreateWords)
    }

    fun startConfirm() {
        confirmPositions = WordCheck.pickPositions(newWords.size)
        navigate(Screen.CreateConfirm)
    }

    /** Returns the wrong positions; on success goes on to store the phrase. */
    fun confirmAndStore(answers: List<String>, auth: Authenticator): List<Int> {
        val wrong = WordCheck.wrongPositions(newWords, confirmPositions, answers)
        if (wrong.isEmpty()) store(newWords.joinToString(" "), auth)
        return wrong
    }

    fun importPhrase(typed: String, auth: Authenticator) {
        error = null
        val phrase = try {
            uniffi.bigner_core.validateMnemonic(typed)
        } catch (e: BignerException) {
            error = e.message
            return
        }
        store(phrase, auth)
    }

    private fun dropNewPhrase() {
        newWords = emptyList()
        confirmPositions = emptyList()
    }

    private fun store(phrase: String, auth: Authenticator) = runBusy {
        // One seed per install; replacing it means Wipe first.
        if (vault.hasSeed()) {
            error = "A recovery phrase is already stored. Wipe it first."
            return@runBusy
        }
        val from = screen
        val public = withContext(Dispatchers.Default) { derivePublic(phrase) }
        if (screen != from) return@runBusy // user left while deriving
        val cipher = vault.encryptCipher()
        val authed = auth.authenticate(
            cipher,
            "Encrypt recovery phrase",
            "Unlock to store the phrase in this phone's keystore",
        )
        val bytes = phrase.toByteArray(Charsets.UTF_8)
        try {
            vault.store(authed, bytes)
        } finally {
            bytes.fill(0)
        }
        saveCache(public)
        account = public
        seedState = SeedState.Ready
        dropNewPhrase()
        navigate(Screen.SetupDone)
    }

    // ---- unlocks ----

    /**
     * Decrypts the phrase behind a prompt, hands it to [use] as a String (the
     * FFI takes String) and wipes the byte copy. The String itself cannot be
     * wiped; it becomes garbage as soon as [use] returns.
     */
    private suspend fun <T> withPhrase(auth: Authenticator, title: String, subtitle: String, use: suspend (String) -> T): T {
        val sealed = vault.openForDecrypt()
        val authed = auth.authenticate(sealed.cipher, title, subtitle)
        val bytes = sealed.decrypt(authed)
        try {
            return use(String(bytes, Charsets.UTF_8))
        } finally {
            bytes.fill(0)
        }
    }

    /** Cache missing or unreadable: re-derive the public data once. */
    fun rebuildAccount(auth: Authenticator) = runBusy {
        val public = withPhrase(auth, "Unlock account", "Derive your addresses and pairing code") { phrase ->
            withContext(Dispatchers.Default) { derivePublic(phrase) }
        }
        saveCache(public)
        account = public
    }

    fun revealPhrase(auth: Authenticator) = runBusy {
        val words = withPhrase(auth, "Show recovery phrase", "Make sure no one can see your screen") { WordCheck.words(it) }
        if (screen != Screen.Settings) return@runBusy
        revealedWords = words
        navigate(Screen.Reveal)
    }

    // ---- signing ----

    /** A complete ur:eth-sign-request came off the camera. */
    fun onScanned(cbor: ByteArray) {
        clearSigning()
        scannedCbor = cbor
        reviewTestnet = testnet
        navigate(Screen.Review)
    }

    /**
     * Checks and reviews the scanned request from the cached account xpub, no
     * unlock. Without a valid cached xpub there is no review at all: the
     * account must be rebuilt through the Unlock on the home screen first.
     */
    fun loadReview() {
        val cbor = scannedCbor ?: return
        val xpub = account?.accountXpub
        if (xpub == null) {
            reviewRefusal = "Your account is not loaded. Go back, unlock it on the home screen, then scan again."
            return
        }
        val net = reviewTestnet
        runBusy {
            try {
                val r = withContext(Dispatchers.Default) { uniffi.bigner_core.reviewSignRequestPublic(xpub, cbor, net) }
                if (stillReviewing(cbor)) review = r
            } catch (e: BignerException) {
                if (stillReviewing(cbor)) reviewRefusal = e.message ?: "Bigner refused this request."
            }
        }
    }

    fun approve(auth: Authenticator) {
        val cbor = scannedCbor ?: return
        if (review == null) return
        val net = reviewTestnet
        runBusy {
            val encoder = withPhrase(auth, "Approve and sign", "Sign the transaction you just reviewed") { phrase ->
                withContext(Dispatchers.Default) { uniffi.bigner_core.signRequest(phrase, cbor, net, MAX_FRAGMENT_LEN) }
            }
            // Rejected or backed out while the prompt or signing ran: drop it.
            if (!stillReviewing(cbor)) {
                encoder.close()
                return@runBusy
            }
            signature = encoder
            navigate(Screen.Signed)
        }
    }

    private fun stillReviewing(cbor: ByteArray): Boolean = screen == Screen.Review && scannedCbor === cbor

    fun reject() {
        clearSigning()
        navigate(Screen.Home)
    }

    private fun clearSigning() {
        scannedCbor = null
        review = null
        reviewRefusal = null
        signature?.close()
        signature = null
    }

    // ---- wipe ----

    fun wipe() {
        vault.wipe()
        cacheFile.delete()
        account = null
        seedState = SeedState.None
        clearSigning()
        revealedWords = emptyList()
        dropNewPhrase()
        navigate(Screen.Home)
    }

    fun keyStorage(): String? = vault.keyStorage()

    // ---- helpers ----

    /**
     * Initialising a cipher needs no authentication, but fails at once when
     * the key was invalidated (new biometric enrolled, lock screen removed),
     * so the home screen can say so before the user tries to sign.
     */
    private fun initialSeedState(): SeedState {
        if (!vault.hasSeed()) return SeedState.None
        return try {
            vault.openForDecrypt()
            SeedState.Ready
        } catch (_: VaultException.KeyInvalidated) {
            SeedState.Invalidated
        } catch (_: Exception) {
            // Corrupt file or keystore hiccup: the unlock will report it.
            SeedState.Ready
        }
    }

    private fun derivePublic(phrase: String): PublicAccount {
        val addresses = List(PublicAccount.ADDRESS_COUNT) { uniffi.bigner_core.deriveAddress(phrase, it.toUInt()) }
        val fingerprint = uniffi.bigner_core.masterFingerprint(phrase).lowercase()
        val parts = uniffi.bigner_core.exportAccount(phrase, MAX_FRAGMENT_LEN).use { enc ->
            val n = enc.partCount().toInt()
            // Single part: one static QR. Multi-part: the n pure fragments
            // plus as many fountain parts, cycled on screen.
            List(if (n <= 1) 1 else 2 * n) { enc.nextPart() }
        }
        val xpub = uniffi.bigner_core.accountXpub(phrase)
        return PublicAccount(fingerprint, addresses, parts, xpub)
    }

    private fun loadCache(): PublicAccount? =
        runCatching { cacheFile.readFully().toString(Charsets.UTF_8) }.getOrNull()?.let(PublicAccount::decode)

    private fun saveCache(public: PublicAccount) {
        val out = cacheFile.startWrite()
        try {
            out.write(PublicAccount.encode(public).toByteArray(Charsets.UTF_8))
            cacheFile.finishWrite(out)
        } catch (e: Exception) {
            cacheFile.failWrite(out)
            throw e
        }
    }

    /** Runs [block] with the busy flag, turning known failures into [error]. */
    private fun runBusy(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        viewModelScope.launch {
            try {
                block()
            } catch (_: AuthCancelled) {
                // Dismissed: stay where we are, no message.
            } catch (e: AuthFailed) {
                error = e.message
            } catch (e: VaultException.KeyInvalidated) {
                if (vault.hasSeed()) seedState = SeedState.Invalidated
                error = e.message
            } catch (e: VaultException) {
                error = e.message
            } catch (e: BignerException) {
                error = e.message
            } catch (e: java.security.GeneralSecurityException) {
                error = "Keystore error: ${e.javaClass.simpleName}"
            } catch (e: java.security.ProviderException) {
                error = "Keystore error: ${e.javaClass.simpleName}"
            } catch (e: java.io.IOException) {
                error = "Storage error: ${e.javaClass.simpleName}"
            } finally {
                busy = false
            }
        }
    }

    override fun onCleared() {
        clearSigning()
        revealedWords = emptyList()
        dropNewPhrase()
    }

    companion object {
        const val MAX_FRAGMENT_LEN = 200u
        private const val PREF_TESTNET = "testnet"
    }
}
