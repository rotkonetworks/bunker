package net.rotko.bunker

import androidx.core.util.AtomicFile
import java.io.File

/**
 * Signed token lists in app-private storage (the no-backup directory), one
 * per chain, plus the anti-rollback [TokenListState] under its own Keystore
 * HMAC key. The list bytes need no MAC: the core verifies their signature on
 * every use. The state does: it is the one thing the signature cannot cover.
 */
class TokenListStore(private val dir: File) {
    private val stateFile = AtomicFile(File(dir, STATE_FILE))
    private val mac = CacheMac(CacheMac.TOKEN_LIST_KEY_ALIAS)

    /**
     * The anti-rollback state, or null when it cannot be trusted: a state
     * file that fails its MAC, or a MAC key without a state file (the file
     * was removed). Neither file nor key: nothing was ever imported.
     */
    fun state(): TokenListState? {
        val file = File(dir, STATE_FILE)
        if (!file.exists()) return if (mac.exists()) null else TokenListState()
        val m = mac.existing() ?: return null
        val bytes = runCatching { stateFile.readFully() }.getOrNull() ?: return null
        return TokenListState.open(bytes, m)
    }

    /** The stored list bytes for [chainId], if any. */
    fun list(chainId: Long): ByteArray? = runCatching { listFile(chainId).readFully() }.getOrNull()

    /** Stores [bytes] as the list for [chainId] and raises its highest accepted sequence. */
    fun save(chainId: Long, sequence: Long, bytes: ByteArray, state: TokenListState) {
        // A new key without a state file reads as a removed state file, which
        // blocks lists until Wipe: drop the key again if the first write fails.
        val hadKey = mac.exists()
        try {
            write(stateFile, TokenListState.seal(state.accepted(chainId, sequence), mac.forWriting()))
        } catch (e: Exception) {
            if (!hadKey && !File(dir, STATE_FILE).exists()) mac.delete()
            throw e
        }
        write(listFile(chainId), bytes)
    }

    /** Deletes the list for [chainId]; the anti-rollback state stays. */
    fun remove(chainId: Long) = listFile(chainId).delete()

    /** Everything, state and key included (Wipe). */
    fun wipe() {
        TokenListState.CHAINS.forEach { listFile(it).delete() }
        stateFile.delete()
        mac.delete()
    }

    private fun listFile(chainId: Long) = AtomicFile(File(dir, "tokenlist-$chainId.bin"))

    private fun write(file: AtomicFile, bytes: ByteArray) {
        val out = file.startWrite()
        try {
            out.write(bytes)
            file.finishWrite(out)
        } catch (e: Exception) {
            file.failWrite(out)
            throw e
        }
    }

    private companion object {
        const val STATE_FILE = "tokenlist-state.txt"
    }
}
