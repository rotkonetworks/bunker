package net.rotko.bunker

/**
 * Public data derived from the seed, cached so that viewing addresses or the
 * pairing QR never needs an unlock. Holds no secret: an account xpub (inside
 * the export UR) is privacy-sensitive but cannot sign.
 */
data class PublicAccount(
    /** Master key fingerprint, 8 lowercase hex chars. */
    val fingerprint: String,
    /** EIP-55 addresses for m/44'/60'/0'/0/i, i = 0 until [ADDRESS_COUNT]. */
    val addresses: List<String>,
    /** ur:crypto-hdkey parts to cycle on screen (one part = static QR). */
    val exportParts: List<String>,
    /**
     * `[fp/44'/60'/0']xpub...` from the core's account_xpub: lets the core
     * check and review a request without the seed.
     */
    val accountXpub: String,
) {
    companion object {
        const val ADDRESS_COUNT = 5
        /**
         * v2 added the account xpub, v3 the MAC line ([seal]). Older caches
         * are refused and rebuilt by an unlock.
         */
        private const val HEADER = "bunker-public-v3"
        private const val MAC_PREFIX = "mac="
        private val MAC_LINE = Regex("^mac=[0-9a-f]{64}$")
        private val FINGERPRINT = Regex("^[0-9a-f]{8}$")
        private val ADDRESS = Regex("^0x[0-9a-fA-F]{40}$")
        private val UR_PART = Regex("^ur:crypto-hdkey/[0-9a-z/-]+$")
        /** Key origin plus a base58 xpub (111 chars for a BIP 32 xpub). The core parses it strictly too. */
        private val XPUB = Regex("^\\[([0-9a-f]{8})/44'/60'/0'\\]xpub[1-9A-HJ-NP-Za-km-z]{107}$")

        /** Line-based text: header, fp, then addr and part lines. */
        fun encode(account: PublicAccount): String = buildString {
            append(HEADER).append('\n')
            append("fp=").append(account.fingerprint).append('\n')
            append("xpub=").append(account.accountXpub).append('\n')
            account.addresses.forEach { append("addr=").append(it).append('\n') }
            account.exportParts.forEach { append("part=").append(it).append('\n') }
        }

        /**
         * The cache file: [encode]d text, then `mac=<hex HMAC-SHA256 of that text>`.
         * [mac] is the keyed HMAC (a Keystore key on the device).
         */
        fun seal(account: PublicAccount, mac: (ByteArray) -> ByteArray): ByteArray {
            val body = encode(account).toByteArray(Charsets.UTF_8)
            return body + "$MAC_PREFIX${hex(mac(body))}\n".toByteArray(Charsets.UTF_8)
        }

        /** Inverse of [seal]; null on a missing or wrong MAC or a malformed body. */
        fun open(file: ByteArray, mac: (ByteArray) -> ByteArray): PublicAccount? {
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

        /** Null for anything malformed; the caller re-derives after an unlock. */
        fun decode(text: String): PublicAccount? {
            val lines = text.split('\n').filter { it.isNotEmpty() }
            if (lines.firstOrNull() != HEADER) return null
            var fp: String? = null
            var xpub: String? = null
            val addresses = mutableListOf<String>()
            val parts = mutableListOf<String>()
            for (line in lines.drop(1)) {
                val key = line.substringBefore('=', "")
                val value = line.substringAfter('=', "")
                when (key) {
                    "fp" -> if (fp == null && FINGERPRINT.matches(value)) fp = value else return null
                    "xpub" -> if (xpub == null && XPUB.matches(value)) xpub = value else return null
                    "addr" -> if (ADDRESS.matches(value)) addresses += value else return null
                    "part" -> if (UR_PART.matches(value)) parts += value else return null
                    else -> return null
                }
            }
            if (fp == null || xpub == null || addresses.size != ADDRESS_COUNT || parts.isEmpty()) return null
            // The xpub's key origin must name the same wallet as the fingerprint.
            if (XPUB.find(xpub)?.groupValues?.get(1) != fp) return null
            return PublicAccount(fp, addresses, parts, xpub)
        }
    }
}
