package net.rotko.bunker

import androidx.core.util.AtomicFile
import java.io.File

/**
 * Blind signing: signing a transaction whose calldata the core cannot show
 * (`ReviewKind.BLIND_TRANSACTION`). Off by default. The rules live here, free
 * of Android, so they can be unit tested; times are
 * `SystemClock.elapsedRealtime()` milliseconds, never wall-clock time.
 */
object BlindRules {
    /** The sentence the user types, exactly, to turn blind signing on. */
    const val CONSENT_SENTENCE = "I understand this can lose all my funds"

    /** How long blind signing stays on at most. */
    const val WINDOW_MS = 10 * 60 * 1000L

    /**
     * Whether [typed] is the consent sentence. Exact: same words, case and
     * punctuation. Only whitespace around it is ignored (keyboards add a
     * trailing space).
     */
    fun consentMatches(typed: String): Boolean = typed.trim() == CONSENT_SENTENCE
}

/**
 * Blind signing turned on at [enabledAt] (elapsedRealtime). It ends after
 * [BlindRules.WINDOW_MS] or after one blind signature, whichever is first.
 * Held in memory only: a new process (or a reboot) starts with it off.
 */
data class BlindWindow(val enabledAt: Long) {
    /**
     * On between [enabledAt] and [enabledAt] + [BlindRules.WINDOW_MS]. A
     * clock reading before [enabledAt] cannot happen within one boot, so it
     * counts as off.
     */
    fun isActive(now: Long): Boolean = now >= enabledAt && now - enabledAt < BlindRules.WINDOW_MS

    /** Milliseconds left, 0 when off. */
    fun remainingMs(now: Long): Long = if (isActive(now)) BlindRules.WINDOW_MS - (now - enabledAt) else 0L

    companion object {
        /** The window after a signature: a blind one ends it, any other leaves it as it was. */
        fun afterSignature(window: BlindWindow?, wasBlind: Boolean): BlindWindow? = if (wasBlind) null else window

        /** The window still in force at [now], or null. */
        fun current(window: BlindWindow?, now: Long): BlindWindow? = window?.takeIf { it.isActive(now) }
    }
}

/**
 * How many blind signatures this phone has made, and since when (wall-clock
 * milliseconds of the first one, for display only). Kept like the token list
 * state: a text file with an HMAC-SHA256 line under its own Keystore key.
 */
data class BlindRecord(val count: Long = 0, val since: Long? = null) {

    /** The record after one more blind signature at wall-clock time [now]. */
    fun plusOne(now: Long): BlindRecord = BlindRecord(count + 1, since ?: now)

    companion object {
        private const val HEADER = "bunker-blind-record-v1"
        private const val MAC_PREFIX = "mac="
        private val MAC_LINE = Regex("^mac=[0-9a-f]{64}$")
        private val COUNT = Regex("^count=(0|[1-9][0-9]{0,17})$")
        private val SINCE = Regex("^since=([1-9][0-9]{0,17})$")

        fun encode(r: BlindRecord): String = buildString {
            append(HEADER).append('\n')
            append("count=").append(r.count).append('\n')
            r.since?.let { append("since=").append(it).append('\n') }
        }

        /** Null for anything malformed, including a count without a date or a date without a count. */
        fun decode(text: String): BlindRecord? {
            val lines = text.split('\n').filter { it.isNotEmpty() }
            if (lines.firstOrNull() != HEADER || lines.size !in 2..3) return null
            val count = COUNT.matchEntire(lines[1])?.groupValues?.get(1)?.toLongOrNull() ?: return null
            val since = if (lines.size == 3) SINCE.matchEntire(lines[2])?.groupValues?.get(1)?.toLongOrNull() ?: return null else null
            if ((count == 0L) != (since == null)) return null
            return BlindRecord(count, since)
        }

        /** [encode]d text, then `mac=<hex HMAC-SHA256 of that text>`. */
        fun seal(r: BlindRecord, mac: (ByteArray) -> ByteArray): ByteArray {
            val body = encode(r).toByteArray(Charsets.UTF_8)
            return body + "$MAC_PREFIX${hex(mac(body))}\n".toByteArray(Charsets.UTF_8)
        }

        /** Inverse of [seal]; null on a missing or wrong MAC or a malformed body. */
        fun open(file: ByteArray, mac: (ByteArray) -> ByteArray): BlindRecord? {
            val text = runCatching { Charsets.UTF_8.newDecoder().decode(java.nio.ByteBuffer.wrap(file)).toString() }.getOrNull()
                ?: return null
            if (!text.endsWith('\n')) return null
            val cut = text.lastIndexOf('\n', text.length - 2) + 1
            val macLine = text.substring(cut, text.length - 1)
            if (!MAC_LINE.matches(macLine)) return null
            val body = text.substring(0, cut).toByteArray(Charsets.UTF_8)
            val want = hex(mac(body)).toByteArray(Charsets.US_ASCII)
            val got = macLine.removePrefix(MAC_PREFIX).toByteArray(Charsets.US_ASCII)
            if (!java.security.MessageDigest.isEqual(want, got)) return null
            return decode(String(body, Charsets.UTF_8))
        }

        private fun hex(b: ByteArray): String = b.joinToString("") { "%02x".format(it.toInt() and 0xff) }
    }
}

/** The [BlindRecord] file in the no-backup directory, under its own Keystore HMAC key. */
class BlindRecordStore(private val dir: File) {
    private val file = AtomicFile(File(dir, FILE))
    private val mac = CacheMac(CacheMac.BLIND_RECORD_KEY_ALIAS)

    /**
     * The record, or null when it cannot be trusted: a file that fails its
     * MAC, or a MAC key without a file (the file was removed). Neither:
     * no blind signature yet.
     */
    fun record(): BlindRecord? {
        if (!File(dir, FILE).exists()) return if (mac.exists()) null else BlindRecord()
        val m = mac.existing() ?: return null
        val bytes = runCatching { file.readFully() }.getOrNull() ?: return null
        return BlindRecord.open(bytes, m)
    }

    /** Writes [r]. Throws on failure, so the caller can withhold the signature. */
    fun save(r: BlindRecord) {
        val hadKey = mac.exists()
        val sealed = BlindRecord.seal(r, mac.forWriting())
        val out = file.startWrite()
        try {
            out.write(sealed)
            file.finishWrite(out)
        } catch (e: Exception) {
            file.failWrite(out)
            if (!hadKey && !File(dir, FILE).exists()) mac.delete()
            throw e
        }
    }

    /** File and key (Wipe). */
    fun wipe() {
        file.delete()
        mac.delete()
    }

    private companion object {
        const val FILE = "blind-record.txt"
    }
}
