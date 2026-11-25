package net.rotko.bigner

/**
 * Anti-rollback state for signed token lists: the highest sequence number
 * accepted so far, per chain (56 and 97 count separately, so a testnet list
 * never blocks a mainnet one).
 *
 * The core is stateless and verifies each list's signature; this is the one
 * thing it cannot know. Removing a list keeps these numbers; only Wipe
 * forgets them.
 */
data class TokenListState(val highest: Map<Long, Long> = emptyMap()) {

    fun highestFor(chainId: Long): Long? = highest[chainId]

    /** The state after accepting [sequence] on [chainId]; never lowers a number. */
    fun accepted(chainId: Long, sequence: Long): TokenListState =
        TokenListState(highest + (chainId to maxOf(sequence, highest[chainId] ?: sequence)))

    companion object {
        /** Chains a list can be for. */
        val CHAINS = listOf(56L, 97L)

        private const val HEADER = "bigner-tokenlist-state-v1"
        private const val MAC_PREFIX = "mac="
        private val MAC_LINE = Regex("^mac=[0-9a-f]{64}$")
        private val ENTRY = Regex("^chain(56|97)=([1-9][0-9]{0,18})$")

        fun encode(state: TokenListState): String = buildString {
            append(HEADER).append('\n')
            for (chain in CHAINS) state.highest[chain]?.let { append("chain").append(chain).append('=').append(it).append('\n') }
        }

        /** Null for anything malformed. */
        fun decode(text: String): TokenListState? {
            val lines = text.split('\n').filter { it.isNotEmpty() }
            if (lines.firstOrNull() != HEADER) return null
            val highest = mutableMapOf<Long, Long>()
            for (line in lines.drop(1)) {
                val m = ENTRY.matchEntire(line) ?: return null
                val chain = m.groupValues[1].toLong()
                val seq = m.groupValues[2].toLongOrNull() ?: return null
                if (highest.put(chain, seq) != null) return null
            }
            return TokenListState(highest)
        }

        /** [encode]d text, then `mac=<hex HMAC-SHA256 of that text>`. */
        fun seal(state: TokenListState, mac: (ByteArray) -> ByteArray): ByteArray {
            val body = encode(state).toByteArray(Charsets.UTF_8)
            return body + "$MAC_PREFIX${hex(mac(body))}\n".toByteArray(Charsets.UTF_8)
        }

        /** Inverse of [seal]; null on a missing or wrong MAC or a malformed body. */
        fun open(file: ByteArray, mac: (ByteArray) -> ByteArray): TokenListState? {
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

/** What the import screen may do with a verified list. */
sealed interface ImportDecision {
    /** Import it. [replaces] is the sequence of the list it replaces, if any is stored. */
    data class Accept(val replaces: Long?) : ImportDecision

    /** A list with a lower sequence than one already accepted on this chain. */
    data class Rollback(val highest: Long) : ImportDecision

    /** The anti-rollback state failed its MAC or is unreadable: no import until Wipe. */
    data object StateUnknown : ImportDecision
}

/** The anti-rollback rule, free of Android and the core so it can be unit tested. */
object TokenListRules {
    /**
     * A list may be imported when its sequence is at least the highest one
     * accepted on its chain. An equal sequence is the same list again (after
     * Remove), not a rollback. [state] null means the stored state could not
     * be trusted.
     */
    fun decide(chainId: Long, sequence: Long, state: TokenListState?, storedSequence: Long?): ImportDecision {
        if (state == null) return ImportDecision.StateUnknown
        val highest = state.highestFor(chainId)
        if (highest != null && sequence < highest) return ImportDecision.Rollback(highest)
        return ImportDecision.Accept(storedSequence)
    }

    /** A stored list is used only if it is not older than the highest accepted on its chain. */
    fun storedListUsable(chainId: Long, sequence: Long, state: TokenListState?): Boolean {
        if (state == null) return false
        val highest = state.highestFor(chainId) ?: return false
        return sequence >= highest
    }
}
