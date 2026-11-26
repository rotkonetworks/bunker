package net.rotko.bunker

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

class BlindSigningTest {
    private val t0 = 5_000_000L // elapsedRealtime when turned on

    // ---- typed consent ----

    @Test
    fun theExactSentenceIsAccepted() {
        assertTrue(BlindRules.consentMatches("I understand this can lose all my funds"))
        // Whitespace around it (a keyboard's trailing space) is not part of the sentence.
        assertTrue(BlindRules.consentMatches("  I understand this can lose all my funds "))
    }

    @Test
    fun anythingElseIsRefused() {
        for (typed in listOf(
            "",
            "i understand this can lose all my funds",
            "I UNDERSTAND THIS CAN LOSE ALL MY FUNDS",
            "I understand this can lose all my funds.",
            "I understand this can lose all funds",
            "I understand  this can lose all my funds",
            "I understand this can lose all my funds I understand this can lose all my funds",
            "understand",
            "WIPE",
        )) {
            assertFalse(typed, BlindRules.consentMatches(typed))
        }
    }

    // ---- auto-disable ----

    @Test
    fun onForTenMinutesThenOff() {
        val w = BlindWindow(t0)
        assertTrue(w.isActive(t0))
        assertTrue(w.isActive(t0 + 9 * 60_000))
        assertTrue(w.isActive(t0 + BlindRules.WINDOW_MS - 1))
        assertFalse(w.isActive(t0 + BlindRules.WINDOW_MS))
        assertFalse(w.isActive(t0 + 60 * 60_000))
        assertEquals(10 * 60_000L, BlindRules.WINDOW_MS)
    }

    @Test
    fun remainingCountsDown() {
        val w = BlindWindow(t0)
        assertEquals(BlindRules.WINDOW_MS, w.remainingMs(t0))
        assertEquals(60_000L, w.remainingMs(t0 + BlindRules.WINDOW_MS - 60_000))
        assertEquals(0L, w.remainingMs(t0 + BlindRules.WINDOW_MS))
    }

    @Test
    fun aClockBeforeTheEnableTimeIsOff() {
        // elapsedRealtime restarts at boot: a reading before the stored time
        // means a reboot, not a fresh window.
        assertFalse(BlindWindow(t0).isActive(t0 - 1))
        assertFalse(BlindWindow(t0).isActive(0))
        assertEquals(0L, BlindWindow(t0).remainingMs(t0 - 1))
    }

    @Test
    fun oneBlindSignatureEndsIt() {
        val w = BlindWindow(t0)
        assertNull(BlindWindow.afterSignature(w, wasBlind = true))
        // A normal signature while it is on leaves it as it was.
        assertEquals(w, BlindWindow.afterSignature(w, wasBlind = false))
        assertNull(BlindWindow.afterSignature(null, wasBlind = false))
    }

    @Test
    fun currentDropsAnExpiredWindow() {
        val w = BlindWindow(t0)
        assertEquals(w, BlindWindow.current(w, t0 + 1000))
        assertNull(BlindWindow.current(w, t0 + BlindRules.WINDOW_MS))
        assertNull(BlindWindow.current(null, t0))
    }

    // ---- counter ----

    private val key = SecretKeySpec(ByteArray(32) { it.toByte() }, "HmacSHA256")
    private val mac: (ByteArray) -> ByteArray = { Mac.getInstance("HmacSHA256").run { init(key); doFinal(it) } }

    @Test
    fun counterCountsFromTheFirstBlindSignature() {
        val r = BlindRecord().plusOne(1_700_000_000_000).plusOne(1_800_000_000_000)
        assertEquals(BlindRecord(2, 1_700_000_000_000), r)
    }

    @Test
    fun counterRoundTripsUnderItsMac() {
        for (r in listOf(BlindRecord(), BlindRecord(3, 1_700_000_000_000))) {
            assertEquals(r, BlindRecord.open(BlindRecord.seal(r, mac), mac))
        }
    }

    @Test
    fun aTamperedCounterIsRefused() {
        val sealed = BlindRecord.seal(BlindRecord(3, 1_700_000_000_000), mac)
        val lowered = String(sealed).replace("count=3", "count=0").toByteArray()
        assertNull(BlindRecord.open(lowered, mac))
        val otherKey = SecretKeySpec(ByteArray(32) { 1 }, "HmacSHA256")
        assertNull(BlindRecord.open(sealed) { Mac.getInstance("HmacSHA256").run { init(otherKey); doFinal(it) } })
        assertNull(BlindRecord.open(sealed.copyOf(sealed.size - 1), mac))
    }

    @Test
    fun malformedCountersAreRefused() {
        for (body in listOf(
            "bunker-blind-record-v1\n",
            "bunker-blind-record-v1\ncount=2\n", // a count without a date
            "bunker-blind-record-v1\ncount=0\nsince=1\n", // a date without a count
            "bunker-blind-record-v1\ncount=-1\n",
            "bunker-blind-record-v1\ncount=01\nsince=1\n",
            "other\ncount=0\n",
        )) {
            assertNull(body, BlindRecord.decode(body))
        }
        assertEquals(BlindRecord(), BlindRecord.decode("bunker-blind-record-v1\ncount=0\n"))
    }
}
