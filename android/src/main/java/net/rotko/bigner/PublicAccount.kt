package net.rotko.bigner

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
        /** v2 added the account xpub; a v1 cache is refused and rebuilt by an unlock. */
        private const val HEADER = "bigner-public-v2"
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
