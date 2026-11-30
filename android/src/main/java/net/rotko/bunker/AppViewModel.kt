package net.rotko.bunker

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
import uniffi.bunker_core.BananaProgress
import uniffi.bunker_core.BananaRestore
import uniffi.bunker_core.BunkerException
import uniffi.bunker_core.RecoveredWallet
import uniffi.bunker_core.Slip39Progress
import uniffi.bunker_core.Slip39Restore
import uniffi.bunker_core.TokenListInfo
import uniffi.bunker_core.TxReview
import uniffi.bunker_core.UrEncoder
import uniffi.bunker_core.WalletKind
import java.io.File

enum class Screen {
    KeySets, KeySetDetail, AddKeySet, DeleteKeySet, CreateChoice, CreateWords, CreateConfirm, Slip39Setup, Slip39Shares, Slip39Confirm,
    ImportChoice, Import, Slip39Restore, BananaRestore, RestoreConfirm, SetupDone,
    Pairing, Scan, Review, Signed, Settings, Reveal, CheckBackup, Wipe, TokenListImport, Log, Guide,
}

/** Where a recovered wallet came from, for the confirm screen's Back. */
enum class RestoreSource { Slip39, Banana }

/** Result of "Check my backup". */
class BackupCheckResult(val ok: Boolean, val message: String)

/** A stored token list that verified at load time. */
class StoredTokenList(val bytes: ByteArray, val info: TokenListInfo)

/** A scanned token list on the import screen. */
class PendingTokenList(val bytes: ByteArray, val info: TokenListInfo, val decision: ImportDecision)

/** A key set's seed state as far as the device can tell without an unlock. */
enum class SeedState { Ready, Invalidated }

/**
 * One stored wallet ("key set") as known without an unlock: its name, its
 * verified public cache (null when missing or failing its MAC: an unlock
 * rebuilds it) and whether its Keystore key still works.
 */
class KeySet(val id: Int, val name: String, val account: PublicAccount?, val state: SeedState) {
    fun ref() = KeySetRef(id, name, account?.fingerprint)
}

/**
 * All app state. Secrets (phrase words) live here only while a screen needs
 * them and are dropped when it closes; nothing secret goes through saved
 * instance state.
 */
class AppViewModel(app: Application) : AndroidViewModel(app) {
    private val files = KeySetFiles(app.noBackupFilesDir, SeedVault::deleteKeystoreAlias)
    private val prefs = app.getSharedPreferences("bunker", Context.MODE_PRIVATE)
    private val tokenListStore = TokenListStore(app.noBackupFilesDir)

    /**
     * The event log ([EventLog]): what happened on this phone and when. It
     * sits outside the key sets' directory and has its own Keystore key, so
     * deleting a key set, or wiping all of them, does not take it along.
     */
    private val eventLog = EventLog(
        File(app.noBackupFilesDir, EventLog.FILE_NAME),
        { logMac(create = true) ?: throw java.io.IOException("no key for the event log") },
        { logMac(create = false) },
    )

    /**
     * The log's MAC, under a key derived once per process from the log's
     * Keystore key: one Keystore call, then plain HMAC for every line.
     */
    private var logChainKey: ByteArray? = null
    private fun logMac(create: Boolean): ((ByteArray) -> ByteArray)? {
        val key = logChainKey ?: run {
            val keystore = CacheMac(EventLog.KEY_ALIAS)
            val mac = if (create) keystore.forWriting() else keystore.existing() ?: return null
            mac("bunker-log-chain-key-v1".toByteArray(Charsets.UTF_8)).also { logChainKey = it }
        }
        return { data ->
            javax.crypto.Mac.getInstance("HmacSHA256").run {
                init(javax.crypto.spec.SecretKeySpec(key, "HmacSHA256"))
                doFinal(data)
            }
        }
    }
    var log by mutableStateOf(runCatching { eventLog.read() }.getOrDefault(LogView(emptyList(), true)))
        private set

    /**
     * Set when an entry could not be written, and kept until one is: the
     * home screen and the log screen show it. Not [error], which every
     * navigation clears.
     */
    var logError by mutableStateOf<String?>(null)
        private set

    /** Logging never stops the action it records: a log that cannot be written is reported in [logError]. */
    private fun record(kind: EventKind, detail: String = "") {
        try {
            log = eventLog.append(kind, detail)
            logError = null
        } catch (e: Exception) {
            logError = "The event log could not be written (${e.javaClass.simpleName}). \"${kind.title}\" and anything after it is not recorded."
        }
    }

    /** Mark every exposure so far as seen. The acknowledgement is itself an entry. */
    fun acknowledgeExposure() {
        val n = log.unacknowledged.size
        if (n > 0) record(EventKind.ACKNOWLEDGED, if (n == 1) "1 event seen" else "$n events seen")
    }

    fun clearLog() {
        try {
            log = eventLog.clear()
            logError = null
        } catch (e: Exception) {
            logError = "The event log could not be cleared (${e.javaClass.simpleName})."
        }
    }

    /** The last reading of the radios, for the gate on secret-bearing actions. */
    private var airGap: AirGapStatus? = null

    /** The three actions that put a secret to use, and what the gate says about each. */
    enum class Gated(val doing: String, val why: String) {
        AddKeySet(
            "add a key set",
            "A key made or typed in while this phone can reach a network was never cold. Anything that reached the phone may have it.",
        ),
        ShowPhrase(
            "show the recovery phrase",
            "The phrase is the whole wallet. While a radio or USB debugging is on, something else on this phone may be able to reach it.",
        ),
        Approve(
            "approve this signature",
            "The key is decrypted to sign. While a radio or USB debugging is on, the phone is not in the state it was set up to sign in.",
        ),
    }

    /** An action waiting behind the exposure warning. */
    class Gate(val action: Gated, val blockers: List<String>, internal val proceed: () -> Unit)

    var gate by mutableStateOf<Gate?>(null)
        private set

    /** Run [proceed] now if the phone is sealed; otherwise stop at the warning. */
    private fun gated(action: Gated, proceed: () -> Unit) {
        val blockers = AirGapStatus.Gate.blockers(airGap)
        if (blockers.isEmpty()) proceed() else gate = Gate(action, blockers, proceed)
    }

    /** The phone was sealed while the warning was up: go on, nothing to override. */
    fun passGate() {
        val g = gate ?: return
        if (AirGapStatus.Gate.blockers(airGap).isNotEmpty()) return
        gate = null
        g.proceed()
    }

    /**
     * Go on while exposed. Only with the word typed in full, and the override
     * is logged as a flagged entry with what was on, before anything else
     * happens.
     */
    fun bypassGate(typed: String): Boolean {
        val g = gate ?: return false
        if (!AirGapStatus.Gate.isBypass(typed)) return false
        val now = AirGapStatus.Gate.blockers(airGap)
        gate = null
        record(EventKind.BYPASSED, "to ${g.action.doing} · ${now.ifEmpty { g.blockers }.joinToString("; ")}")
        g.proceed()
        return true
    }

    fun cancelGate() {
        gate = null
    }

    private var lastRadios: List<String>? = null
    private var lastUsbDebugging: Boolean? = null

    /**
     * Called with every reading of the radios while Bunker is open. Writes an
     * entry when the reading changes, and at start if the phone is not
     * sealed. Bunker cannot watch while it is closed: an exposure that began
     * and ended in between is not seen.
     */
    fun onAirGap(status: AirGapStatus) {
        airGap = status
        val problems = status.radioProblems
        val stored = "key sets stored: ${keySets.size}"
        if (problems != lastRadios) {
            val first = lastRadios == null
            if (problems.isNotEmpty()) {
                record(EventKind.ONLINE, (if (first) "Found when Bunker opened: " else "") + problems.joinToString("; ") + " · $stored")
            } else if (!first) {
                record(EventKind.OFFLINE, "Airplane mode on; Wi-Fi, Bluetooth and NFC off")
            }
            lastRadios = problems
        }
        val usb = status.usbDebugging
        if (usb == true && lastUsbDebugging != true) {
            record(EventKind.USB_DEBUGGING, (if (lastUsbDebugging == null) "Found when Bunker opened" else "Turned on while Bunker was open") + " · $stored")
        }
        lastUsbDebugging = usb
    }

    /**
     * Set when moving Bunker 0.1's single wallet into key set 1 failed. Runs
     * before anything below reads the key sets.
     */
    val storageProblem: String? = try {
        files.migrate()
        null
    } catch (e: java.io.IOException) {
        "Bunker could not move the stored wallet into key set 1 (${e.message}). Nothing was deleted; restart the app to retry."
    }

    var screen by mutableStateOf(Screen.KeySets)
        private set
    /** Every stored key set, by id. */
    var keySets by mutableStateOf(loadKeySets())
        private set
    /** The key set the detail, backup and reveal screens are about. */
    var selectedId by mutableStateOf<Int?>(null)
        private set
    val selected: KeySet? get() = keySets.firstOrNull { it.id == selectedId }
    /** The selected key set's public data. */
    val account: PublicAccount? get() = selected?.account

    /** Name for the key set being added; asked on the Add screen. */
    var pendingName by mutableStateOf("")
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
    /** Whether the new phrase is uncovered on screen; hidden again when the app leaves the foreground. */
    var newWordsShown by mutableStateOf(false)
        private set

    /** The built-in recovery phrase keyboard's word list, from the core. */
    val wordPicker: WordPicker by lazy { WordPicker(uniffi.bunker_core.bip39EnglishWords()) }
    /** The same keyboard for SLIP-39 shares (1024 words), also from the core. */
    val slip39Picker: WordPicker by lazy {
        WordPicker(uniffi.bunker_core.slip39EnglishWords(), WordPicker.SLIP39_WORD_COUNT)
    }

    // SLIP-39 create flow: the shares and the new wallet, held only until
    // stored (or the flow is left). Never stored: shown once.
    var newShares by mutableStateOf<List<List<String>>>(emptyList())
        private set
    var newSlip39Threshold by mutableStateOf(0)
        private set
    private var newSlip39: RecoveredWallet? = null
    var shareIndex by mutableStateOf(0)
        private set
    var shareChecks by mutableStateOf<List<WordCheck.ShareWord>>(emptyList())
        private set

    // Restore flows: the core collects the shares; the recovered wallet
    // waits on the confirm screen until stored.
    private var slip39Restore: Slip39Restore? = null
    var slip39Progress by mutableStateOf<Slip39Progress?>(null)
        private set
    /** Core-side collector for Banana Split QR shares; the scan screen feeds it from the camera thread. */
    var bananaRestore: BananaRestore? = null
        private set
    var bananaProgress by mutableStateOf<BananaProgress?>(null)
        private set
    /** Bumped on "Start over", so the scanner forgets the last code it read. */
    var bananaGeneration by mutableStateOf(0)
        private set
    var recovered by mutableStateOf<RecoveredWallet?>(null)
        private set
    var restoreSource by mutableStateOf(RestoreSource.Slip39)
        private set

    // Check my backup.
    var checkPositions by mutableStateOf<List<Int>>(emptyList())
        private set
    var checkResult by mutableStateOf<BackupCheckResult?>(null)
        private set

    // Signing flow.
    private var scannedCbor: ByteArray? = null
    private var reviewTestnet = false
    /** The key set the review was built for; the same one signs. */
    var reviewKeySet by mutableStateOf<KeySetRef?>(null)
        private set
    /** The account xpub the review was built from; signing must use the same one. */
    private var reviewXpub: String? = null
    var review by mutableStateOf<TxReview?>(null)
        private set
    /** The core's refusal of the scanned request; no Approve button when set. */
    var reviewRefusal by mutableStateOf<String?>(null)
        private set
    /**
     * Set with [reviewRefusal] when the request is valid for the other BSC
     * chain than the Testnet setting: the setting that would review it (true
     * = turn Testnet on). The review screen offers [switchTestnetAndReview].
     */
    var reviewTestnetFix by mutableStateOf<Boolean?>(null)
        private set
    var signature by mutableStateOf<UrEncoder?>(null)
        private set

    // Token lists: per chain id, the stored list that verified, and why a
    // stored one did not.
    var tokenLists by mutableStateOf<Map<Long, StoredTokenList>>(emptyMap())
        private set
    var tokenListProblems by mutableStateOf<List<String>>(emptyList())
        private set
    /** False when this build has no token list key (every list is refused). */
    val tokenListsEnabled: Boolean by lazy { runCatching { uniffi.bunker_core.tokenListKeySet() }.getOrDefault(false) }
    var pendingTokenList by mutableStateOf<PendingTokenList?>(null)
        private set
    /** Why the scanned token list cannot be imported; no Import button when set. */
    var tokenListRefusal by mutableStateOf<String?>(null)
        private set
    /** The token list bytes the review used; signing passes the very same bytes. */
    private var reviewTokenList: ByteArray? = null

    // Settings: the phrase on screen.
    var revealedWords by mutableStateOf<List<String>>(emptyList())
        private set

    fun navigate(to: Screen) {
        error = null
        gate = null
        leaving(screen, to)
        screen = to
    }

    /** Clean up whatever the screen being left was holding. */
    private fun leaving(from: Screen, to: Screen) {
        if (from == to) return
        when (from) {
            Screen.Reveal -> revealedWords = emptyList()
            Screen.AddKeySet -> if (to != Screen.CreateChoice && to != Screen.ImportChoice) pendingName = ""
            Screen.CreateWords, Screen.Slip39Shares -> newWordsShown = false
            Screen.RestoreConfirm -> if (to != Screen.SetupDone) dropRecovered()
            Screen.CheckBackup -> clearCheck()
            Screen.Review -> if (to != Screen.Signed) clearSigning()
            Screen.Signed -> clearSigning()
            Screen.TokenListImport -> clearPendingTokenList()
            else -> {}
        }
    }

    fun back() {
        when (screen) {
            Screen.KeySets -> {}
            Screen.KeySetDetail, Screen.AddKeySet -> navigate(Screen.KeySets)
            // the system Back gesture must leave the same trace as the Reject button
            Screen.Review -> reject()
            Screen.Pairing, Screen.Reveal, Screen.CheckBackup, Screen.DeleteKeySet ->
                navigate(if (selected != null) Screen.KeySetDetail else Screen.KeySets)
            Screen.CreateConfirm -> navigate(Screen.CreateWords)
            Screen.CreateWords -> { dropNewPhrase(); navigate(Screen.CreateChoice) }
            Screen.Slip39Setup -> navigate(Screen.CreateChoice)
            Screen.Slip39Shares -> if (shareIndex > 0) previousShare() else { dropNewSlip39(); navigate(Screen.Slip39Setup) }
            Screen.Slip39Confirm -> { shareIndex = newShares.size - 1; navigate(Screen.Slip39Shares) }
            Screen.Import, Screen.Slip39Restore, Screen.BananaRestore -> { dropRestores(); navigate(Screen.ImportChoice) }
            Screen.RestoreConfirm -> navigate(if (restoreSource == RestoreSource.Banana) Screen.BananaRestore else Screen.Slip39Restore)
            Screen.Wipe, Screen.TokenListImport, Screen.Log, Screen.Guide -> navigate(Screen.Settings)
            Screen.CreateChoice, Screen.ImportChoice -> { dropNewPhrase(); dropNewSlip39(); dropRestores(); navigate(Screen.AddKeySet) }
            else -> navigate(Screen.KeySets)
        }
    }

    /** App left the foreground: hide the phrase if it is showing. */
    fun onBackground() {
        if (screen == Screen.Reveal) navigate(Screen.KeySetDetail)
        // A recovered wallet waits for confirmation in memory only; drop it.
        if (screen == Screen.RestoreConfirm) back()
        // The new phrase is not stored yet, so keep it, but covered.
        newWordsShown = false
    }

    fun showNewWords() {
        if (screen == Screen.CreateWords || screen == Screen.Slip39Shares) newWordsShown = true
    }

    fun hideNewWords() {
        newWordsShown = false
    }

    fun changeTestnet(on: Boolean) {
        if (on != testnet) record(EventKind.TESTNET, if (on) "On: signing for chain 97" else "Off: signing for chain 56")
        testnet = on
        prefs.edit().putBoolean(PREF_TESTNET, on).apply()
    }

    // ---- key sets ----

    fun openKeySet(id: Int) {
        if (keySets.none { it.id == id }) return
        selectedId = id
        navigate(Screen.KeySetDetail)
    }

    /** "+": the name screen, then create or import. */
    fun startAddKeySet() = gated(Gated.AddKeySet) { startAddKeySetNow() }

    private fun startAddKeySetNow() {
        // Storage that failed to migrate is not added to until a restart fixes it.
        storageProblem?.let {
            error = it
            return
        }
        pendingName = KeySetFiles.defaultName(files.lastId() + 1)
        navigate(Screen.AddKeySet)
    }

    /** Name chosen on the Add screen; returns false (with [error]) when it is not usable. */
    fun chooseName(name: String, create: Boolean): Boolean {
        val clean = KeySetName.clean(name)
        if (clean == null) {
            error = NAME_RULE
            return false
        }
        pendingName = clean
        navigate(if (create) Screen.CreateChoice else Screen.ImportChoice)
        return true
    }

    /** Renames key set [id]; returns false (with [error]) when the name is not usable. */
    fun renameKeySet(id: Int, name: String): Boolean {
        error = null
        val clean = KeySetName.clean(name)
        if (clean == null) {
            error = NAME_RULE
            return false
        }
        return try {
            val old = keySets.firstOrNull { it.id == id }?.name
            saveName(id, clean)
            keySets = loadKeySets()
            if (old != clean) record(EventKind.KEY_SET_RENAMED, "\"$old\" to \"$clean\"")
            true
        } catch (e: Exception) {
            error = "Could not rename: ${e.javaClass.simpleName}"
            false
        }
    }

    /**
     * Deletes key set [id] after the typed confirmation: its encrypted
     * wallet, cache, name and both Keystore keys. Asks for authentication
     * with that key set's own key first; a key set whose key no longer works
     * (invalidated, or the file is unreadable) cannot ask, and is deleted on
     * the typed confirmation alone.
     */
    fun deleteKeySet(id: Int, auth: Authenticator) = runBusy {
        val set = keySets.firstOrNull { it.id == id } ?: return@runBusy
        val sealed = try {
            vault(id).openForDecrypt()
        } catch (_: VaultException) {
            null
        }
        if (sealed != null) {
            val authed = auth.authenticate(sealed.cipher, "Delete key set", "Confirm deleting \"${set.name}\" from this phone")
            // The prompt is what authorises; the plaintext is wiped at once.
            runCatching { sealed.decrypt(authed).fill(0) }
        }
        if (screen != Screen.DeleteKeySet || selectedId != id) return@runBusy
        if (reviewKeySet?.id == id) clearSigning()
        withContext(Dispatchers.IO) { files.delete(id) }
        record(EventKind.KEY_SET_DELETED, "\"${set.name}\" ${set.account?.fingerprint ?: "(fingerprint not loaded)"}")
        keySets = loadKeySets()
        selectedId = null
        navigate(Screen.KeySets)
    }

    // ---- create / import ----

    fun startCreate() {
        error = null
        newWords = try {
            WordCheck.words(uniffi.bunker_core.generateMnemonic())
        } catch (e: BunkerException) {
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
        if (wrong.isEmpty()) storeSecret(auth) { uniffi.bunker_core.bip39WalletSecret(newWords.joinToString(" ")) }
        return wrong
    }

    fun importPhrase(typed: String, auth: Authenticator) {
        error = null
        val secret = try {
            uniffi.bunker_core.bip39WalletSecret(typed)
        } catch (e: BunkerException) {
            error = e.message
            return
        }
        storeSecret(auth) { secret }
    }

    // ---- SLIP-39 create ----

    /**
     * Creates the wallet and its shares in the core. [passphrase] is
     * printable ASCII (the keyboard offers nothing else), possibly empty.
     */
    fun startSlip39(threshold: Int, count: Int, passphrase: String) = runBusy {
        dropNewSlip39()
        val created = withContext(Dispatchers.Default) {
            uniffi.bunker_core.slip39Create(threshold.toUByte(), count.toUByte(), passphrase)
        }
        if (screen != Screen.Slip39Setup) {
            created.wallet.secret.fill(0)
            return@runBusy
        }
        newSlip39 = created.wallet
        newShares = created.shares.map { WordCheck.words(it) }
        newSlip39Threshold = threshold
        shareIndex = 0
        navigate(Screen.Slip39Shares)
    }

    fun nextShare() {
        newWordsShown = false
        if (shareIndex < newShares.size - 1) {
            shareIndex++
        } else {
            shareChecks = WordCheck.pickShareWords(newShares.size, newSlip39Threshold, newShares.first().size)
            navigate(Screen.Slip39Confirm)
        }
    }

    private fun previousShare() {
        newWordsShown = false
        if (shareIndex > 0) shareIndex--
    }

    /** Returns the wrong words; on success stores the new SLIP-39 wallet. */
    fun confirmSharesAndStore(answers: List<String>, auth: Authenticator): List<WordCheck.ShareWord> {
        val wrong = WordCheck.wrongShareWords(newShares, shareChecks, answers)
        val wallet = newSlip39
        if (wrong.isEmpty() && wallet != null) storeSecret(auth) { wallet.secret.copyOf() }
        return wrong
    }

    private fun dropNewSlip39() {
        newSlip39?.secret?.fill(0)
        newSlip39 = null
        newShares = emptyList()
        shareChecks = emptyList()
        shareIndex = 0
        newWordsShown = false
    }

    // ---- SLIP-39 and Banana Split restore ----

    fun startSlip39Restore() {
        dropRestores()
        slip39Restore = Slip39Restore()
        slip39Progress = slip39Restore?.progress()
        navigate(Screen.Slip39Restore)
    }

    /** Checks and adds one typed share; returns true when it was accepted. */
    fun addSlip39Share(words: List<String>): Boolean {
        error = null
        val r = slip39Restore ?: return false
        return try {
            slip39Progress = r.addShare(words.joinToString(" "))
            true
        } catch (e: BunkerException) {
            error = e.message
            false
        }
    }

    fun recoverSlip39(passphrase: String) {
        val r = slip39Restore ?: return
        runBusy {
            val w = withContext(Dispatchers.Default) { r.recover(passphrase) }
            if (screen != Screen.Slip39Restore) {
                w.secret.fill(0)
                return@runBusy
            }
            showRecovered(w, RestoreSource.Slip39)
        }
    }

    fun resetSlip39Restore() {
        error = null
        slip39Restore?.reset()
        slip39Progress = slip39Restore?.progress()
    }

    fun startBananaRestore() {
        dropRestores()
        bananaRestore = BananaRestore()
        navigate(Screen.BananaRestore)
    }

    /** Main thread: the scan screen's latest progress from the core. */
    fun onBananaProgress(p: BananaProgress?) {
        bananaProgress = p
    }

    fun resetBananaRestore() {
        error = null
        bananaRestore?.reset()
        bananaProgress = null
        bananaGeneration++
    }

    fun recoverBanana(passphrase: String) {
        val r = bananaRestore ?: return
        runBusy {
            // scrypt (N = 2^15): about a second.
            val w = withContext(Dispatchers.Default) { r.recover(passphrase) }
            if (screen != Screen.BananaRestore) {
                w.secret.fill(0)
                return@runBusy
            }
            showRecovered(w, RestoreSource.Banana)
        }
    }

    private fun showRecovered(w: RecoveredWallet, source: RestoreSource) {
        dropRecovered()
        recovered = w
        restoreSource = source
        navigate(Screen.RestoreConfirm)
    }

    /** "This is my wallet": store the recovered wallet. */
    fun storeRecovered(auth: Authenticator) {
        val w = recovered ?: return
        storeSecret(auth) { w.secret.copyOf() }
    }

    private fun dropRecovered() {
        recovered?.secret?.fill(0)
        recovered = null
    }

    private fun dropRestores() {
        dropRecovered()
        slip39Restore?.close()
        slip39Restore = null
        slip39Progress = null
        bananaRestore?.close()
        bananaRestore = null
        bananaProgress = null
    }

    private fun dropNewPhrase() {
        newWordsShown = false
        newWords = emptyList()
        confirmPositions = emptyList()
    }

    /**
     * Encrypts and stores the wallet secret (the core's opaque encoding of
     * the phrase or the SLIP-39 master secret) that [secretOf] returns; the
     * copy is wiped afterwards.
     */
    private fun storeSecret(auth: Authenticator, secretOf: () -> ByteArray) = runBusy {
        val name = KeySetName.clean(pendingName) ?: KeySetFiles.defaultName(files.lastId() + 1)
        val secret = secretOf()
        var newId: Int? = null
        var stored = false
        try {
            val from = screen
            val public = withContext(Dispatchers.Default) { derivePublic(secret) }
            if (screen != from) return@runBusy // user left while deriving
            // The same seed twice would make routing ambiguous: refuse before
            // any key is made or prompt shown.
            val dup = KeySetRouting.checkDuplicate(public.fingerprint, keySets.map { it.ref() })
            if (dup is DuplicateCheck.Refuse) {
                error = dup.message
                return@runBusy
            }
            val id = files.allocate()
            newId = id
            val vault = vault(id)
            val cipher = vault.encryptCipher()
            val authed = auth.authenticate(
                cipher,
                "Encrypt wallet",
                "Unlock to store \"$name\" in this phone's keystore",
            )
            vault.store(authed, secret)
            stored = true
            // logged the moment the wallet exists, whatever happens to its cache below
            record(EventKind.KEY_SET_STORED, "\"$name\" ${public.fingerprint}")
            saveCache(id, public)
            runCatching { saveName(id, name) }
            keySets = loadKeySets()
            selectedId = id
        } finally {
            secret.fill(0)
            // Cancelled or failed before the wallet was written: drop the new
            // id's directory and key, never another key set's.
            if (!stored) newId?.let { id -> runCatching { files.delete(id) } }
        }
        pendingName = ""
        dropNewPhrase()
        dropNewSlip39()
        dropRestores()
        navigate(Screen.SetupDone)
    }

    // ---- unlocks ----

    /**
     * Decrypts the wallet secret behind a prompt, hands it to [use] and wipes
     * it afterwards. The core reads it as opaque bytes (it copies them and
     * wipes its copy); it is never turned into a String here.
     */
    private suspend fun <T> withSecret(
        id: Int,
        auth: Authenticator,
        title: String,
        subtitle: String,
        use: suspend (ByteArray) -> T,
    ): T {
        val sealed = vault(id).openForDecrypt()
        val authed = auth.authenticate(sealed.cipher, title, subtitle)
        val bytes = sealed.decrypt(authed)
        try {
            return use(bytes)
        } finally {
            bytes.fill(0)
        }
    }

    /** Key set [id]'s cache missing or unreadable: re-derive its public data once. */
    fun rebuildAccount(id: Int, auth: Authenticator) = runBusy {
        val name = keySets.firstOrNull { it.id == id }?.name ?: return@runBusy
        val public = withSecret(id, auth, "Unlock \"$name\"", "Derive its addresses and pairing code") { secret ->
            withContext(Dispatchers.Default) { derivePublic(secret) }
        }
        // Another key set already has this fingerprint: storage was tampered
        // with or copied; do not cache a second one.
        val clash = keySets.firstOrNull { it.id != id && it.account?.fingerprint == public.fingerprint }
        if (clash != null) {
            error = "Key set \"${clash.name}\" already has fingerprint ${public.fingerprint}. Delete one of them."
            return@runBusy
        }
        saveCache(id, public)
        keySets = loadKeySets()
    }

    /** BIP39 wallets only; Settings offers no button for a SLIP-39 wallet (the core refuses it too). */
    fun revealPhrase(auth: Authenticator) = gated(Gated.ShowPhrase) { revealPhraseNow(auth) }

    private fun revealPhraseNow(auth: Authenticator) = runBusy {
        val id = selectedId ?: return@runBusy
        val words = withSecret(id, auth, "Show recovery phrase", "Make sure no one can see your screen") {
            uniffi.bunker_core.walletRecoveryPhrase(it)
        }
        // Decrypted, so logged, even if the screen was left before it showed.
        record(EventKind.PHRASE_SHOWN, "\"${keySets.firstOrNull { it.id == id }?.name}\"")
        if (screen != Screen.KeySetDetail || selectedId != id) {
            // Left while the prompt ran: never show it elsewhere.
            return@runBusy
        }
        revealedWords = words
        navigate(Screen.Reveal)
    }

    // ---- check my backup ----

    fun startCheckBackup() {
        val wallet = account?.wallet ?: return
        clearCheck()
        when (wallet.kind) {
            WalletProfile.Kind.BIP39 -> checkPositions = WordCheck.pickPositions(wallet.words, CHECK_WORDS)
            WalletProfile.Kind.SLIP39 -> {
                slip39Restore = Slip39Restore()
                slip39Progress = slip39Restore?.progress()
            }
        }
        navigate(Screen.CheckBackup)
    }

    /** BIP39: compares the typed words with the stored phrase inside the core. */
    fun checkWords(answers: List<String>, auth: Authenticator) {
        val positions = checkPositions
        val id = selectedId ?: return
        runBusy {
            val wrong = withSecret(id, auth, "Check your backup", "Compare the words with the stored wallet") { secret ->
                withContext(Dispatchers.Default) {
                    uniffi.bunker_core.walletCheckWords(secret, positions.map { it.toUInt() }, answers)
                }
            }
            if (screen != Screen.CheckBackup) return@runBusy
            checkResult = if (wrong.isEmpty()) {
                BackupCheckResult(true, "All ${positions.size} words match your stored phrase.")
            } else {
                BackupCheckResult(false, "Does not match: " + wrong.joinToString(", ") { "word #${it.toInt() + 1}" })
            }
            record(EventKind.BACKUP_CHECKED, "\"${selected?.name}\": " + if (wrong.isEmpty()) "matches" else "does not match")
        }
    }

    /** SLIP-39: combines the entered shares and compares them with the stored wallet inside the core. */
    fun checkShares(passphrase: String, auth: Authenticator) {
        val r = slip39Restore ?: return
        val id = selectedId ?: return
        runBusy {
            val result = withSecret(id, auth, "Check your backup", "Compare the shares with the stored wallet") { secret ->
                withContext(Dispatchers.Default) { r.checkWallet(secret, passphrase) }
            }
            if (screen != Screen.CheckBackup) return@runBusy
            checkResult = BackupCheckResult(result.matches, result.message)
            record(EventKind.BACKUP_CHECKED, "\"${selected?.name}\": " + if (result.matches) "matches" else "does not match")
        }
    }

    private fun clearCheck() {
        checkPositions = emptyList()
        checkResult = null
        slip39Restore?.close()
        slip39Restore = null
        slip39Progress = null
    }

    // ---- signing ----

    /** A complete UR came off the camera: a sign request or a token list. */
    fun onScanned(urType: String, cbor: ByteArray) {
        if (urType == UR_TOKEN_LIST) {
            onTokenListScanned(cbor)
            return
        }
        clearSigning()
        scannedCbor = cbor
        reviewTestnet = testnet
        navigate(Screen.Review)
    }

    /**
     * Picks the key set whose master fingerprint the request names, then
     * checks and reviews the request from that key set's cached account xpub,
     * no unlock. A key set without a valid cache has no known fingerprint and
     * is never picked: it must be unlocked in Key sets first.
     */
    fun loadReview() {
        val cbor = scannedCbor ?: return
        val net = reviewTestnet
        // The list for the review's chain, held so Approve signs with these bytes.
        val list = tokenLists[chainOf(net)]?.bytes
        val sets = keySets
        runBusy {
            try {
                val fingerprint = withContext(Dispatchers.Default) { uniffi.bunker_core.signRequestFingerprint(cbor) }
                val ref = when (val route = KeySetRouting.route(fingerprint, sets.map { it.ref() })) {
                    is Route.Refuse -> {
                        if (stillReviewing(cbor)) {
                            reviewRefusal = route.message
                            record(EventKind.REFUSED, route.message)
                        }
                        return@runBusy
                    }
                    is Route.Use -> route.keySet
                }
                // A routed key set always has a cache: its fingerprint came from it.
                val xpub = sets.first { it.id == ref.id }.account?.accountXpub ?: return@runBusy
                val r = withContext(Dispatchers.Default) {
                    uniffi.bunker_core.reviewSignRequestPublicWithTokens(xpub, cbor, net, list)
                }
                if (stillReviewing(cbor)) {
                    reviewKeySet = ref
                    reviewXpub = xpub
                    reviewTokenList = list
                    review = r
                }
            } catch (e: BunkerException) {
                if (stillReviewing(cbor)) {
                    reviewRefusal = e.message ?: "Bunker refused this request."
                    reviewTestnetFix = when (e) {
                        is BunkerException.TestnetRequest -> true
                        is BunkerException.MainnetRequest -> false
                        else -> null
                    }
                    // A request for the other network is offered again after one tap: not a refusal worth a line.
                    if (reviewTestnetFix == null) record(EventKind.REFUSED, reviewRefusal ?: "")
                }
            }
        }
    }

    /**
     * Flips the Testnet setting as the core asked and reviews the same
     * scanned bytes again, so the request need not be scanned twice.
     */
    fun switchTestnetAndReview(on: Boolean) {
        if (busy || scannedCbor == null || reviewTestnetFix != on) return
        changeTestnet(on)
        reviewTestnet = on
        review = null
        reviewRefusal = null
        reviewTestnetFix = null
        reviewXpub = null
        reviewKeySet = null
        reviewTokenList = null
        loadReview()
    }

    fun approve(auth: Authenticator) {
        if (scannedCbor == null || review == null) return
        gated(Gated.Approve) { approveNow(auth) }
    }

    private fun approveNow(auth: Authenticator) {
        val cbor = scannedCbor ?: return
        if (review == null) return
        // The core refuses unless this is the seed's own account key, so a
        // tampered cache cannot show one account and sign with another.
        val xpub = reviewXpub ?: return
        val id = reviewKeySet?.id ?: return
        val net = reviewTestnet
        val list = reviewTokenList
        runBusy {
            val encoder = try {
                withSecret(id, auth, "Approve and sign", "Sign what you just reviewed") { secret ->
                    withContext(Dispatchers.Default) {
                        uniffi.bunker_core.walletSignRequestWithTokens(secret, xpub, cbor, net, list, MAX_FRAGMENT_LEN)
                    }
                }
            } catch (e: BunkerException.WrongAccount) {
                // Only a cached xpub that is not this key set's gets here: drop
                // that key set's cache, so Key sets offers the Unlock that rebuilds it.
                if (keySets.firstOrNull { it.id == id }?.account?.accountXpub == xpub) {
                    files.cacheFile(id).delete()
                    keySets = loadKeySets()
                }
                throw e
            }
            // Rejected or backed out while the prompt or signing ran: drop it.
            if (!stillReviewing(cbor)) {
                encoder.close()
                return@runBusy
            }
            signature = encoder
            review?.let { r ->
                record(EventKind.SIGNED, "hash ${r.signingHash} · ${r.title} · \"${reviewKeySet?.name}\" account #${r.accountIndex} · ${r.chainName}")
            }
            navigate(Screen.Signed)
        }
    }

    private fun stillReviewing(cbor: ByteArray): Boolean = screen == Screen.Review && scannedCbor === cbor

    fun reject() {
        // Back from a refusal comes through here too; only a request that could have been signed is a rejection.
        val r = review
        if (r != null && signature == null) record(EventKind.REJECTED, "hash ${r.signingHash} · ${r.title}")
        clearSigning()
        navigate(Screen.KeySets)
    }

    private fun clearSigning() {
        scannedCbor = null
        reviewXpub = null
        reviewKeySet = null
        reviewTokenList = null
        review = null
        reviewRefusal = null
        reviewTestnetFix = null
        signature?.close()
        signature = null
    }

    // ---- token lists ----

    private fun chainOf(testnet: Boolean): Long = if (testnet) 97L else 56L

    /**
     * Loads the stored lists. A list is used only if the core verifies it
     * and it is not older than the highest sequence accepted on its chain.
     */
    private fun loadTokenLists() {
        val state = tokenListStore.state()
        val lists = mutableMapOf<Long, StoredTokenList>()
        val problems = mutableListOf<String>()
        if (state == null) {
            problems += "The token list record failed its integrity check, so no token list is used and none can " +
                "be imported. Wipe Bunker to reset it."
        }
        for (chain in TokenListState.CHAINS) {
            val bytes = tokenListStore.list(chain) ?: continue
            val info = try {
                uniffi.bunker_core.verifyTokenList(bytes)
            } catch (e: BunkerException) {
                problems += "The stored token list for chain $chain is not used: ${e.message}"
                continue
            } catch (e: LinkageError) {
                problems += "The stored token list for chain $chain is not used: the core did not load."
                continue
            }
            if (info.chainId.toLong() != chain) {
                problems += "The stored token list for chain $chain is for chain ${info.chainId}; it is not used."
            } else if (!TokenListRules.storedListUsable(chain, info.sequence.toLong(), state)) {
                if (state != null) {
                    problems += "The stored token list #${info.sequence} for chain $chain is older than one already " +
                        "accepted; it is not used."
                }
            } else {
                lists[chain] = StoredTokenList(bytes, info)
            }
        }
        tokenLists = lists
        tokenListProblems = problems
    }

    /** A complete ur:bunker-token-list came off the camera. */
    private fun onTokenListScanned(bytes: ByteArray) {
        clearPendingTokenList()
        navigate(Screen.TokenListImport)
        runBusy {
            try {
                pendingTokenList = withContext(Dispatchers.Default) { checkTokenList(bytes) }
            } catch (e: BunkerException) {
                if (screen == Screen.TokenListImport) tokenListRefusal = e.message ?: "Bunker refused this token list."
            }
        }
    }

    /** Verifies [bytes] with the core and applies the anti-rollback rule. */
    private fun checkTokenList(bytes: ByteArray): PendingTokenList {
        val info = uniffi.bunker_core.verifyTokenList(bytes)
        val chain = info.chainId.toLong()
        val decision = TokenListRules.decide(chain, info.sequence.toLong(), tokenListStore.state(), tokenLists[chain]?.info?.sequence?.toLong())
        return PendingTokenList(bytes, info, decision)
    }

    /** Import tapped: verify and check the rule again, then store. */
    fun importTokenList() {
        val pending = pendingTokenList ?: return
        runBusy {
            val again = withContext(Dispatchers.Default) { checkTokenList(pending.bytes) }
            if (screen != Screen.TokenListImport || pendingTokenList !== pending) return@runBusy
            if (again.decision !is ImportDecision.Accept) {
                pendingTokenList = again
                return@runBusy
            }
            val state = tokenListStore.state() ?: return@runBusy
            withContext(Dispatchers.IO) {
                tokenListStore.save(again.info.chainId.toLong(), again.info.sequence.toLong(), again.bytes, state)
            }
            loadTokenLists()
            record(EventKind.TOKEN_LIST_IMPORTED, "Chain ${again.info.chainId}, list #${again.info.sequence}, ${again.info.count} tokens")
            clearPendingTokenList()
            navigate(Screen.Settings)
        }
    }

    /** Removes the stored list for [chainId]. Its sequence stays recorded: an older list stays refused. */
    fun removeTokenList(chainId: Long) {
        tokenListStore.remove(chainId)
        record(EventKind.TOKEN_LIST_REMOVED, "Chain $chainId")
        loadTokenLists()
    }

    private fun clearPendingTokenList() {
        pendingTokenList = null
        tokenListRefusal = null
    }

    // ---- wipe ----

    /** Every key set, every key, every token list. */
    fun wipe() {
        val had = keySets.size
        files.wipeAll()
        record(EventKind.WIPED, if (had == 1) "1 key set and every token list" else "$had key sets and every token list")
        tokenListStore.wipe()
        loadTokenLists()
        clearPendingTokenList()
        keySets = loadKeySets()
        selectedId = null
        pendingName = ""
        clearSigning()
        revealedWords = emptyList()
        dropNewPhrase()
        dropNewSlip39()
        dropRestores()
        clearCheck()
        navigate(Screen.KeySets)
    }

    fun keyStorage(id: Int): String? = vault(id).keyStorage()

    // ---- helpers ----

    private fun vault(id: Int) = SeedVault(files.seedFile(id), KeySetFiles.aliases(id).seed)

    private fun cacheMac(id: Int) = CacheMac(KeySetFiles.aliases(id).cacheMac)

    private fun loadKeySets(): List<KeySet> {
        // Caches before v3 had no MAC and lived in this file.
        File(getApplication<Application>().noBackupFilesDir, LEGACY_CACHE_V1_FILE).delete()
        return files.ids().map { id ->
            val mac = cacheMac(id).existing()
            val name = mac?.let { m ->
                runCatching { AtomicFile(files.nameFile(id)).readFully() }.getOrNull()?.let { KeySetName.open(id, it, m) }
            } ?: KeySetFiles.defaultName(id)
            KeySet(id, name, mac?.let { loadCache(id, it) }, seedStateOf(id))
        }
    }

    /**
     * Initialising a cipher needs no authentication, but fails at once when
     * the key was invalidated (new biometric enrolled, lock screen removed),
     * so Key sets can say so before the user tries to sign.
     */
    private fun seedStateOf(id: Int): SeedState {
        return try {
            vault(id).openForDecrypt()
            SeedState.Ready
        } catch (_: VaultException.KeyInvalidated) {
            SeedState.Invalidated
        } catch (_: Exception) {
            // Corrupt file or keystore hiccup: the unlock will report it.
            SeedState.Ready
        }
    }

    private fun derivePublic(secret: ByteArray): PublicAccount {
        val addresses = List(PublicAccount.ADDRESS_COUNT) { uniffi.bunker_core.walletDeriveAddress(secret, it.toUInt()) }
        val fingerprint = uniffi.bunker_core.walletMasterFingerprint(secret).lowercase()
        val parts = uniffi.bunker_core.walletExportAccount(secret, MAX_FRAGMENT_LEN).use { enc ->
            val n = enc.partCount().toInt()
            // Single part: one static QR. Multi-part: the n pure fragments
            // plus as many fountain parts, cycled on screen.
            List(if (n <= 1) 1 else 2 * n) { enc.nextPart() }
        }
        val xpub = uniffi.bunker_core.walletAccountXpub(secret)
        val info = uniffi.bunker_core.walletInfo(secret)
        val kind = when (info.kind) {
            WalletKind.BIP39 -> WalletProfile.Kind.BIP39
            WalletKind.SLIP39 -> WalletProfile.Kind.SLIP39
        }
        return PublicAccount(fingerprint, addresses, parts, xpub, WalletProfile(kind, info.words.toInt(), info.backup))
    }

    /**
     * Key set [id]'s cached public data, or null when it is missing, malformed
     * or fails its MAC (the caller passes null for [mac] when the key is
     * gone). Null sends the user through the Unlock that rebuilds it.
     */
    private fun loadCache(id: Int, mac: (ByteArray) -> ByteArray): PublicAccount? {
        val bytes = runCatching { AtomicFile(files.cacheFile(id)).readFully() }.getOrNull() ?: return null
        // A cache without the wallet kind predates it: rebuilt by an unlock.
        return runCatching { PublicAccount.open(bytes, mac) }.getOrNull()?.takeIf { it.wallet != null }
    }

    private fun saveCache(id: Int, public: PublicAccount) =
        writeAtomic(files.cacheFile(id), PublicAccount.seal(public, cacheMac(id).forWriting()))

    private fun saveName(id: Int, name: String) =
        writeAtomic(files.nameFile(id), KeySetName.seal(id, name, cacheMac(id).forWriting()))

    private fun writeAtomic(file: File, bytes: ByteArray) {
        val f = AtomicFile(file)
        val out = f.startWrite()
        try {
            out.write(bytes)
            f.finishWrite(out)
        } catch (e: Exception) {
            f.failWrite(out)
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
                record(EventKind.UNLOCK_FAILED, e.message ?: "")
            } catch (e: VaultException.KeyInvalidated) {
                keySets = loadKeySets()
                error = e.message
            } catch (e: VaultException) {
                error = e.message
            } catch (e: BunkerException) {
                error = e.message
            } catch (e: java.security.GeneralSecurityException) {
                error = "Keystore error: ${e.javaClass.simpleName}"
            } catch (e: java.security.ProviderException) {
                error = "Keystore error: ${e.javaClass.simpleName}"
            } catch (e: java.io.IOException) {
                error = "Storage error: ${e.javaClass.simpleName}"
            } catch (e: IllegalStateException) {
                // KeySetFiles.allocate when the directory cannot be made
                error = "Storage error: ${e.message ?: e.javaClass.simpleName}"
            } finally {
                busy = false
            }
        }
    }

    init {
        loadTokenLists()
    }

    override fun onCleared() {
        clearSigning()
        revealedWords = emptyList()
        dropNewPhrase()
        dropNewSlip39()
        dropRestores()
        clearCheck()
    }

    companion object {
        const val MAX_FRAGMENT_LEN = 200u
        /** Words asked for in "Check my backup" of a recovery phrase. */
        const val CHECK_WORDS = 4
        private const val PREF_TESTNET = "testnet"
        const val UR_TOKEN_LIST = "bunker-token-list"
        private const val LEGACY_CACHE_V1_FILE = "public.v1.txt"
        const val NAME_RULE = "Name: 1 to ${KeySetName.MAX_LENGTH} characters, one line."
    }
}
