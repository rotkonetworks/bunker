package net.rotko.bunker

import java.io.File
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class EventLogTest {
    @get:Rule val tmp = TemporaryFolder()

    private fun macOf(key: String): (ByteArray) -> ByteArray = { data ->
        Mac.getInstance("HmacSHA256").run {
            init(SecretKeySpec(key.toByteArray(), "HmacSHA256"))
            doFinal(data)
        }
    }

    private var clock = 1_800_000_000L
    private fun log(file: File = File(tmp.root, "events.log"), key: String? = "k") =
        EventLog(file, { macOf(key ?: "fresh") }, { key?.let(::macOf) }) { clock++ }

    @Test fun emptyWhenThereIsNoFile() {
        val v = log().read()
        assertTrue(v.events.isEmpty())
        assertFalse(v.damaged)
    }

    @Test fun appendsInOrderAndReadsBack() {
        val l = log()
        l.append(EventKind.KEY_SET_STORED, "Main 3fa91c0e")
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        val v = l.append(EventKind.SIGNED, "Send BNB")
        assertEquals(listOf(1L, 2L, 3L), v.events.map { it.seq })
        assertEquals(v.events, log().read().events)
        assertEquals(EventKind.ONLINE, v.events[1].kind)
        assertEquals("Wi-Fi is on", v.events[1].detail)
        assertEquals(1_800_000_001L, v.events[1].time)
        assertFalse(log().read().damaged)
    }

    @Test fun separatorsInDetailCannotForgeLines() {
        val v = log().append(EventKind.REFUSED, "a\tb\nc\r 9\t1\tsigned\tx")
        assertEquals("a b c  9 1 signed x", v.events.single().detail)
        assertEquals(1, log().read().events.size)
        assertEquals(EventLog.MAX_DETAIL, log().append(EventKind.REFUSED, "x".repeat(5000)).events.last().detail.length)
    }

    @Test fun anEditedLineAndEverythingAfterItIsDropped() {
        val file = File(tmp.root, "events.log")
        val l = log(file)
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        l.append(EventKind.SIGNED, "Send BNB")
        l.append(EventKind.OFFLINE, "")
        file.writeText(file.readText().replace("Wi-Fi is on", "Wi-Fi is off"))
        val v = log(file).read()
        assertTrue(v.damaged)
        assertTrue(v.events.isEmpty())
    }

    @Test fun aRemovedLineShows() {
        val file = File(tmp.root, "events.log")
        val l = log(file)
        l.append(EventKind.KEY_SET_STORED, "Main")
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        l.append(EventKind.SIGNED, "Send BNB")
        val lines = file.readText().split('\n')
        file.writeText((lines.take(1) + lines.drop(2)).joinToString("\n"))
        val v = log(file).read()
        assertTrue(v.damaged)
        assertEquals(1, v.events.size)
    }

    @Test fun aTornLastLineIsDamageButKeepsTheRest() {
        val file = File(tmp.root, "events.log")
        val l = log(file)
        l.append(EventKind.KEY_SET_STORED, "Main")
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        file.writeText(file.readText().dropLast(20))
        val v = log(file).read()
        assertTrue(v.damaged)
        assertEquals(1, v.events.size)
    }

    @Test fun aLogMadeUnderAnotherKeyDoesNotVerify() {
        val file = File(tmp.root, "events.log")
        log(file, "one").append(EventKind.ONLINE, "Wi-Fi is on")
        assertTrue(log(file, "two").read().damaged)
        // and with no key at all
        assertTrue(log(file, null).read().damaged)
    }

    @Test fun damageBecomesAnEntryThatStaysUntilAcknowledged() {
        val file = File(tmp.root, "events.log")
        val l = log(file)
        l.append(EventKind.KEY_SET_STORED, "Main")
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        file.writeText(file.readText().replace("Wi-Fi is on", "nothing"))
        val v = log(file).append(EventKind.SIGNED, "Send BNB")
        assertEquals(listOf(EventKind.KEY_SET_STORED, EventKind.LOG_DAMAGED, EventKind.SIGNED), v.events.map { it.kind })
        assertTrue(File(file.path + ".damaged").readText().contains("nothing"))
        // the file verifies again, but the damage is still on record and still flagged
        log(file).append(EventKind.OFFLINE, "")
        val later = log(file).read()
        assertFalse(later.damaged)
        assertEquals(listOf(EventKind.LOG_DAMAGED), later.unacknowledged.map { it.kind })
        log(file).append(EventKind.ACKNOWLEDGED, "1 event seen")
        assertTrue(log(file).read().unacknowledged.isEmpty())
    }

    @Test fun aLogWhoseKeyIsGoneIsDamageToo() {
        val file = File(tmp.root, "events.log")
        log(file, "one").append(EventKind.ONLINE, "Wi-Fi is on")
        val v = log(file, "two").append(EventKind.SIGNED, "Send BNB")
        assertEquals(listOf(EventKind.LOG_DAMAGED, EventKind.SIGNED), v.events.map { it.kind })
    }

    @Test fun anAppendAddsOneLineAndLeavesTheRestAlone() {
        val file = File(tmp.root, "events.log")
        val l = log(file)
        l.append(EventKind.KEY_SET_STORED, "Main")
        val before = file.readText()
        l.append(EventKind.SIGNED, "Send BNB")
        assertTrue(file.readText().startsWith(before))
        assertEquals(2, file.readText().trimEnd('\n').split('\n').size)
    }

    @Test fun dangerStaysFlaggedUntilAcknowledged() {
        val l = log()
        l.append(EventKind.KEY_SET_STORED, "Main")
        assertTrue(l.read().unacknowledged.isEmpty())
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        l.append(EventKind.OFFLINE, "")
        l.append(EventKind.USB_DEBUGGING, "")
        assertEquals(listOf(EventKind.ONLINE, EventKind.USB_DEBUGGING), l.read().unacknowledged.map { it.kind })
        l.append(EventKind.ACKNOWLEDGED, "2 events")
        assertTrue(l.read().unacknowledged.isEmpty())
        l.append(EventKind.ONLINE, "Bluetooth is on")
        assertEquals(1, l.read().unacknowledged.size)
    }

    @Test fun clearingLeavesOneLineThatSaysSo() {
        val l = log()
        l.append(EventKind.KEY_SET_STORED, "Main")
        l.append(EventKind.SIGNED, "Send BNB")
        val v = l.clear()
        assertEquals(EventKind.LOG_CLEARED, v.events.single().kind)
        assertEquals("2 earlier entries removed", v.events.single().detail)
        assertEquals(v.events, l.read().events)
        assertFalse(l.read().damaged)
    }

    @Test fun clearingDoesNotMakeAnExposureGoAway() {
        val l = log()
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        l.append(EventKind.USB_DEBUGGING, "")
        val v = l.clear()
        assertEquals(listOf(EventKind.LOG_CLEARED, EventKind.EXPOSURE_KEPT), v.events.map { it.kind })
        assertEquals("2 exposures were not acknowledged when the log was cleared", v.events[1].detail)
        assertEquals(1, l.read().unacknowledged.size)
        l.append(EventKind.ACKNOWLEDGED, "1 event seen")
        assertEquals(listOf(EventKind.LOG_CLEARED, EventKind.EXPOSURE_PAST), l.clear().events.map { it.kind })
    }

    @Test fun aCleanRecordIsLostForGood() {
        val l = log()
        l.append(EventKind.KEY_SET_STORED, "Main")
        l.append(EventKind.SIGNED, "Send BNB")
        assertFalse(l.read().everExposed)
        assertFalse(l.clear().everExposed)
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        assertTrue(l.read().everExposed)
        // acknowledging clears the flag, not the record
        l.append(EventKind.ACKNOWLEDGED, "1 event seen")
        assertTrue(l.read().unacknowledged.isEmpty())
        assertTrue(l.read().everExposed)
        // and clearing the log, even twice, does not bring it back
        assertEquals(listOf(EventKind.LOG_CLEARED, EventKind.EXPOSURE_PAST), l.clear().events.map { it.kind })
        assertTrue(l.clear().everExposed)
        assertTrue(l.read().unacknowledged.isEmpty())
    }

    @Test fun tagsAreUniqueAndStable() {
        assertEquals(EventKind.entries.size, EventKind.entries.map { it.tag }.toSet().size)
        assertEquals(EventKind.ONLINE, EventKind.of("online"))
        assertEquals(EventKind.SIGNED, EventKind.of("signed"))
    }
}
