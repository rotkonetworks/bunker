package net.rotko.bunker

/** What routing and the duplicate check know about a stored key set without an unlock. */
data class KeySetRef(
    val id: Int,
    val name: String,
    /** Master fingerprint from the key set's verified cache; null when the cache is not loaded. */
    val fingerprint: String?,
)

/** Which key set reviews and signs a scanned request. */
sealed interface Route {
    data class Use(val keySet: KeySetRef) : Route

    /** Refused: [message] is user-facing. */
    data class Refuse(val message: String) : Route
}

/** Whether a wallet about to be stored is already on the phone. */
sealed interface DuplicateCheck {
    data object New : DuplicateCheck

    /** Refused: [message] is user-facing. */
    data class Refuse(val message: String) : DuplicateCheck
}

/**
 * Picks the key set for a request by the master fingerprint the request
 * names (the core reads it, [uniffi.bunker_core.signRequestFingerprint]).
 * The chosen key set's cached xpub drives the review and the same key set
 * signs; the core still checks fingerprint, path and address against it.
 */
object KeySetRouting {
    private val FINGERPRINT = Regex("^[0-9a-f]{8}$")

    fun route(requestFingerprint: String?, sets: List<KeySetRef>): Route {
        if (sets.isEmpty()) return Route.Refuse("No key set is stored on this phone. Add one first.")
        if (requestFingerprint == null) {
            // MetaMask and Rabby always name it; without one there is nothing
            // to choose by. With a single key set the core still checks the
            // path and, when the request carries one, the address.
            val only = sets.singleOrNull()
            return when {
                only == null -> Route.Refuse(
                    "This request does not say which wallet it is for (no fingerprint), and this phone has " +
                        "${sets.size} key sets. Bunker will not guess.",
                )
                only.fingerprint == null -> Route.Refuse(notLoaded(listOf(only)))
                else -> Route.Use(only)
            }
        }
        val fp = requestFingerprint.lowercase()
        if (!FINGERPRINT.matches(fp)) return Route.Refuse("The request's wallet fingerprint is malformed.")
        val matches = sets.filter { it.fingerprint == fp }
        return when {
            // Refused at import, so only tampered storage gets here.
            matches.size > 1 -> Route.Refuse(
                "More than one key set on this phone has fingerprint $fp (" +
                    matches.joinToString(", ") { it.name } + "). Delete the extra one first.",
            )
            matches.size == 1 -> Route.Use(matches.single())
            else -> {
                val unloaded = sets.filter { it.fingerprint == null }
                if (unloaded.isEmpty()) {
                    Route.Refuse("No key set on this phone matches this request (fingerprint $fp).")
                } else {
                    Route.Refuse(
                        "No loaded key set on this phone matches this request (fingerprint $fp). " + notLoaded(unloaded),
                    )
                }
            }
        }
    }

    /**
     * Refuses a wallet whose fingerprint an existing key set already has (the
     * same seed imported twice, or, once in four billion, another seed with
     * the same fingerprint, which routing could not tell apart). Key sets
     * whose fingerprint is unknown must be unlocked first.
     */
    fun checkDuplicate(fingerprint: String, sets: List<KeySetRef>): DuplicateCheck {
        val fp = fingerprint.lowercase()
        sets.firstOrNull { it.fingerprint == fp }?.let {
            return DuplicateCheck.Refuse("This wallet is already stored as \"${it.name}\" (fingerprint $fp).")
        }
        val unloaded = sets.filter { it.fingerprint == null }
        if (unloaded.isNotEmpty()) {
            return DuplicateCheck.Refuse("Bunker cannot check this wallet against every stored key set. " + notLoaded(unloaded))
        }
        return DuplicateCheck.New
    }

    private fun notLoaded(sets: List<KeySetRef>): String =
        "Unlock " + sets.joinToString(", ") { "\"${it.name}\"" } + " in Key sets first, or delete it if it is locked out."
}
