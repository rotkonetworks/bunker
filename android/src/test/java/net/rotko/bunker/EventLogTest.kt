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
    /** Keys that exist, as the Keystore would hold them: one is made by the first write, never by a read. */
    private val keys = mutableSetOf<String>()
    private fun log(file: File = File(tmp.root, "events.log"), key: String? = "k") =
        EventLog(
            file,
            { (key ?: "fresh").let { keys += it; macOf(it) } },
            { key?.takeIf { it in keys }?.let(::macOf) },
        ) { clock++ }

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

    @Test fun anEntryCutShortIsNotTreatedAsAnExposure() {
        val file = File(tmp.root, "events.log")
        val l = log(file)
        l.append(EventKind.KEY_SET_STORED, "Main")
        l.append(EventKind.SIGNED, "Send BNB")
        // the app was killed part-way through writing the second line
        file.writeText(file.readText().dropLast(20))
        val v = log(file).read()
        assertFalse(v.damaged)
        assertTrue(v.interrupted)
        assertEquals(1, v.events.size)
        // the next entry says a line was lost, and nothing is flagged
        val after = log(file).append(EventKind.OFFLINE, "")
        assertEquals(listOf(EventKind.KEY_SET_STORED, EventKind.LOG_INTERRUPTED, EventKind.OFFLINE), after.events.map { it.kind })
        assertTrue(after.unacknowledged.isEmpty())
        assertFalse(after.everExposed)
        val again = log(file).read()
        assertFalse(again.damaged)
        assertFalse(again.interrupted)
        assertEquals(after.events, again.events)
    }

    @Test fun aCutThatAlsoBreaksAWholeLineIsStillDamage() {
        val file = File(tmp.root, "events.log")
        val l = log(file)
        l.append(EventKind.KEY_SET_STORED, "Main")
        l.append(EventKind.ONLINE, "Wi-Fi is on")
        l.append(EventKind.SIGNED, "Send BNB")
        file.writeText(file.readText().replace("Wi-Fi is on", "nothing").dropLast(20))
        val v = log(file).read()
        assertTrue(v.damaged)
        assertEquals(1, v.events.size)
    }

    @Test fun aLogThatVanishesWhileItsKeyRemainsIsDamage() {
        val file = File(tmp.root, "events.log")
        log(file).append(EventKind.ONLINE, "Wi-Fi is on")
        file.delete()
        assertTrue(log(file).read().damaged)
        assertTrue(log(file).read().everExposed)
        file.writeText("")
        assertTrue(log(file).read().damaged)
        // the next entry puts it on record
        val v = log(file).append(EventKind.SIGNED, "Send BNB")
        assertEquals(listOf(EventKind.LOG_DAMAGED, EventKind.SIGNED), v.events.map { it.kind })
        // with no key there was never a log: that is the clean first run
        assertFalse(log(File(tmp.root, "other.log"), null).read().damaged)
    }

    @Test fun invisibleCharactersCannotReorderOrSplitALine() {
        val v = log().append(EventKind.KEY_SET_RENAMED, "a\u202Eb\u2028c\u2029d\u200Fe\uD83D")
        assertEquals("a b c d e", v.events.single().detail)
        // a character outside the basic plane is kept whole, and the cut never lands inside one
        val long = "\uD83D\uDD12".repeat(EventLog.MAX_DETAIL + 50)
        val kept = log().append(EventKind.REFUSED, long).events.last().detail
        assertEquals(EventLog.MAX_DETAIL, kept.codePointCount(0, kept.length))
        assertFalse(Character.isHighSurrogate(kept.last()))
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

    @Test fun beingOnlineBeforeAnyKeyExistsIsRecordedNotFlagged() {
        val l = log()
        // installed by cable, set up with Wi-Fi on: no key set yet
        l.append(EventKind.USB_DEBUGGING, "Found when Bunker opened · key sets stored: 0")
        l.append(EventKind.ONLINE, "Found when Bunker opened: Wi-Fi is on · key sets stored: 0")
        val before = l.read()
        assertTrue(before.events.all { it.withoutKeys && !it.danger })
        assertTrue(before.unacknowledged.isEmpty())
        assertFalse(before.everExposed)
        // once a key set is stored, the same thing is an exposure
        l.append(EventKind.KEY_SET_STORED, "\"Main\" 3fa91c0e")
        l.append(EventKind.ONLINE, "Wi-Fi is on · key sets stored: 1")
        val after = l.read()
        assertEquals(listOf(EventKind.ONLINE), after.unacknowledged.map { it.kind })
        assertTrue(after.everExposed)
        // ten key sets is not zero
        assertTrue(Event(1, 0, EventKind.ONLINE, "Wi-Fi is on · key sets stored: 10").danger)
        // and only exposure entries can be excused: an override never is
        assertTrue(Event(1, 0, EventKind.BYPASSED, "to add a key set · Wi-Fi is on · key sets stored: 0").danger)
        assertTrue(Event(1, 0, EventKind.LOG_DAMAGED, "key sets stored: 0").danger)
    }

    @Test fun tagsAreUniqueAndStable() {
        assertEquals(EventKind.entries.size, EventKind.entries.map { it.tag }.toSet().size)
        assertEquals(EventKind.ONLINE, EventKind.of("online"))
        assertEquals(EventKind.SIGNED, EventKind.of("signed"))
    }
}
