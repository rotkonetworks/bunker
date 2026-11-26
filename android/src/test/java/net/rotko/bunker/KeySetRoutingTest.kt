package net.rotko.bunker

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class KeySetRoutingTest {
    private val main = KeySetRef(1, "Main", "73c5da0a")
    private val savings = KeySetRef(2, "Savings", "0a0b0c0d")
    private val locked = KeySetRef(3, "Cold", null)

    private fun refused(r: Route): String {
        assertTrue("expected a refusal, got $r", r is Route.Refuse)
        return (r as Route.Refuse).message
    }

    @Test
    fun theFingerprintPicksTheKeySet() {
        assertEquals(Route.Use(main), KeySetRouting.route("73c5da0a", listOf(main, savings)))
        assertEquals(Route.Use(savings), KeySetRouting.route("0a0b0c0d", listOf(main, savings)))
        // Order does not matter, nor upper-case hex.
        assertEquals(Route.Use(savings), KeySetRouting.route("0A0B0C0D", listOf(savings, main)))
        // An unloaded key set does not block a match elsewhere.
        assertEquals(Route.Use(main), KeySetRouting.route("73c5da0a", listOf(locked, main)))
    }

    @Test
    fun noMatchIsRefusedWithTheFingerprint() {
        assertEquals(
            "No key set on this phone matches this request (fingerprint deadbeef).",
            refused(KeySetRouting.route("deadbeef", listOf(main, savings))),
        )
        val m = refused(KeySetRouting.route("deadbeef", listOf(main, locked)))
        assertTrue(m, m.contains("deadbeef") && m.contains("Unlock \"Cold\""))
        assertTrue(refused(KeySetRouting.route("73c5da0a", emptyList())).contains("No key set"))
        assertTrue(refused(KeySetRouting.route("73c5da0", listOf(main))).contains("malformed"))
    }

    @Test
    fun twoMatchesAreRefused() {
        val copy = KeySetRef(4, "Main again", "73c5da0a")
        val m = refused(KeySetRouting.route("73c5da0a", listOf(main, savings, copy)))
        assertTrue(m, m.contains("Main") && m.contains("Main again"))
    }

    @Test
    fun aRequestWithoutFingerprintGoesToTheOnlyKeySetOrIsRefused() {
        assertEquals(Route.Use(main), KeySetRouting.route(null, listOf(main)))
        assertTrue(refused(KeySetRouting.route(null, listOf(main, savings))).contains("Bunker will not guess"))
        assertTrue(refused(KeySetRouting.route(null, listOf(locked))).contains("Unlock"))
    }

    @Test
    fun theSameSeedTwiceIsRefusedAtImport() {
        assertEquals(DuplicateCheck.New, KeySetRouting.checkDuplicate("deadbeef", listOf(main, savings)))
        assertEquals(DuplicateCheck.New, KeySetRouting.checkDuplicate("deadbeef", emptyList()))
        val dup = KeySetRouting.checkDuplicate("73C5DA0A", listOf(savings, main))
        assertEquals(DuplicateCheck.Refuse("This wallet is already stored as \"Main\" (fingerprint 73c5da0a)."), dup)
        // A key set whose fingerprint is unknown could be the same seed: unlock it first.
        val unknown = KeySetRouting.checkDuplicate("deadbeef", listOf(main, locked))
        assertTrue(unknown is DuplicateCheck.Refuse && unknown.message.contains("Unlock \"Cold\""))
    }
}
