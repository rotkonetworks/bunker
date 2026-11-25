package net.rotko.bigner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

class TokenListRulesTest {
    private val fresh = TokenListState()

    @Test
    fun firstListIsAccepted() {
        assertEquals(ImportDecision.Accept(null), TokenListRules.decide(56, 1, fresh, null))
    }

    @Test
    fun lowerSequenceIsRefused() {
        val state = fresh.accepted(56, 7)
        assertEquals(ImportDecision.Rollback(7), TokenListRules.decide(56, 6, state, 7))
        assertEquals(ImportDecision.Rollback(7), TokenListRules.decide(56, 1, state, 7))
    }

    @Test
    fun sameOrHigherSequenceIsAccepted() {
        val state = fresh.accepted(56, 7)
        assertEquals(ImportDecision.Accept(7), TokenListRules.decide(56, 7, state, 7))
        assertEquals(ImportDecision.Accept(7), TokenListRules.decide(56, 8, state, 7))
        assertEquals(ImportDecision.Accept(7), TokenListRules.decide(56, Long.MAX_VALUE, state, 7))
    }

    /** Remove deletes the list but not the record, so an older list stays refused. */
    @Test
    fun removeKeepsTheRecord() {
        val state = fresh.accepted(56, 7)
        assertEquals(ImportDecision.Accept(null), TokenListRules.decide(56, 7, state, null))
        assertEquals(ImportDecision.Rollback(7), TokenListRules.decide(56, 3, state, null))
    }

    /** Wipe forgets the record: a fresh state takes any list again. */
    @Test
    fun wipeResets() {
        assertEquals(ImportDecision.Accept(null), TokenListRules.decide(56, 3, TokenListState(), null))
    }

    @Test
    fun chainsAreIndependent() {
        val state = fresh.accepted(97, 50)
        assertEquals(ImportDecision.Accept(null), TokenListRules.decide(56, 1, state, null))
        assertEquals(ImportDecision.Rollback(50), TokenListRules.decide(97, 49, state, null))
    }

    @Test
    fun untrustedStateRefusesEverything() {
        assertEquals(ImportDecision.StateUnknown, TokenListRules.decide(56, 100, null, null))
        assertFalse(TokenListRules.storedListUsable(56, 100, null))
    }

    @Test
    fun acceptedNeverLowers() {
        val state = fresh.accepted(56, 9).accepted(56, 4)
        assertEquals(9L, state.highestFor(56))
        assertNull(state.highestFor(97))
    }

    @Test
    fun storedListMustNotBeOlderThanTheRecord() {
        val state = fresh.accepted(56, 7)
        assertTrue(TokenListRules.storedListUsable(56, 7, state))
        assertTrue(TokenListRules.storedListUsable(56, 8, state))
        assertFalse(TokenListRules.storedListUsable(56, 6, state))
        // A list file with no record (written outside the import) is not used.
        assertFalse(TokenListRules.storedListUsable(97, 7, state))
    }

    private fun hmac(key: ByteArray): (ByteArray) -> ByteArray = { data ->
        Mac.getInstance("HmacSHA256").run {
            init(SecretKeySpec(key, "HmacSHA256"))
            doFinal(data)
        }
    }

    private val mac = hmac(ByteArray(32) { it.toByte() })

    @Test
    fun stateRoundTrips() {
        val state = fresh.accepted(56, 7).accepted(97, Long.MAX_VALUE)
        assertEquals(state, TokenListState.decode(TokenListState.encode(state)))
        assertEquals(state, TokenListState.open(TokenListState.seal(state, mac), mac))
        assertEquals(fresh, TokenListState.open(TokenListState.seal(fresh, mac), mac))
    }

    @Test
    fun stateRejectsTampering() {
        val sealed = String(TokenListState.seal(fresh.accepted(56, 7), mac), Charsets.UTF_8)
        // Lowering the record keeps a well-formed body, so only the MAC catches it.
        val lowered = sealed.replace("chain56=7", "chain56=1")
        assertEquals(1L, TokenListState.decode(lowered.substringBeforeLast("mac="))?.highestFor(56))
        assertNull(TokenListState.open(lowered.toByteArray(), mac))
        assertNull(TokenListState.open(sealed.toByteArray(), hmac(ByteArray(32))))
        assertNull(TokenListState.open(TokenListState.encode(fresh).toByteArray(), mac))
        assertNull(TokenListState.open(byteArrayOf(), mac))
        // Malformed bodies.
        assertNull(TokenListState.decode("bigner-tokenlist-state-v1\nchain1=5\n"))
        assertNull(TokenListState.decode("bigner-tokenlist-state-v1\nchain56=0\n"))
        assertNull(TokenListState.decode("bigner-tokenlist-state-v1\nchain56=-1\n"))
        assertNull(TokenListState.decode("bigner-tokenlist-state-v1\nchain56=07\n"))
        assertNull(TokenListState.decode("bigner-tokenlist-state-v1\nchain56=99999999999999999999\n"))
        assertNull(TokenListState.decode("bigner-tokenlist-state-v1\nchain56=5\nchain56=6\n"))
        assertNull(TokenListState.decode("bigner-tokenlist-state-v0\nchain56=5\n"))
    }
}
