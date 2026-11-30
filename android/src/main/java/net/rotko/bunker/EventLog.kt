package net.rotko.bunker

import java.io.File

/**
 * What the log can say. [tag] is what is written to the file and must never
 * change; [title] is what the screen shows. [danger] marks the events that
 * mean the phone may have been reachable: they stay flagged until
 * acknowledged.
 */
enum class EventKind(val tag: String, val title: String, val danger: Boolean = false) {
    ONLINE("online", "Radio silence broken", danger = true),
    OFFLINE("offline", "Radio silence restored"),
    USB_DEBUGGING("usb-debug", "USB debugging is on", danger = true),
    ACKNOWLEDGED("ack", "Exposure acknowledged"),
    KEY_SET_STORED("keyset-add", "Key set stored"),
    KEY_SET_DELETED("keyset-del", "Key set deleted"),
    KEY_SET_RENAMED("keyset-name", "Key set renamed"),
    PHRASE_SHOWN("phrase", "Recovery phrase shown"),
    BACKUP_CHECKED("backup-check", "Backup checked"),
    SIGNED("signed", "Signed"),
    REFUSED("refused", "Request refused"),
    REJECTED("rejected", "Request rejected by you"),
    UNLOCK_FAILED("unlock-fail", "Unlock failed"),
    TOKEN_LIST_IMPORTED("tokens-add", "Token list imported"),
    TOKEN_LIST_REMOVED("tokens-del", "Token list removed"),
    TESTNET("testnet", "Testnet setting changed"),
    WIPED("wiped", "Everything wiped"),
    LOG_CLEARED("log-clear", "Log cleared"),
    LOG_DAMAGED("log-damaged", "The log did not verify", danger = true),
    LOG_INTERRUPTED("log-cut", "An entry was cut short"),
    EXPOSURE_KEPT("exposure-kept", "Exposures from the cleared log", danger = true),
    EXPOSURE_PAST("exposure-past", "The cleared log held exposures"),
    BYPASSED("bypass", "Warning overridden", danger = true),
    ;

    companion object {
        fun of(tag: String): EventKind? = entries.firstOrNull { it.tag == tag }
    }
}

/** One line of the log. [time] is Unix seconds from this phone's clock, which nothing corrects while it is offline. */
data class Event(val seq: Long, val time: Long, val kind: EventKind, val detail: String) {
    /**
     * Whether this entry is flagged until acknowledged. A radio or USB
     * debugging found on while no key set was on the phone put nothing at
     * risk (installing Bunker by cable, setting up the phone): it is
     * recorded, not flagged, and does not make the badge "was exposed".
     */
    val danger: Boolean get() = kind.danger && !withoutKeys

    /** An exposure entry written while the phone held no key set. */
    val withoutKeys: Boolean get() = kind in NO_KEY_KINDS && detail.endsWith(NO_KEYS)

    companion object {
        /**
         * How exposure entries end when no key set is stored: the app writes
         * "key sets stored: N" at the end of every one, and entries are MAC'd,
         * so only Bunker can write it. Entries from 0.2.0 on already end so.
         */
        const val NO_KEYS = "key sets stored: 0"
        private val NO_KEY_KINDS = setOf(EventKind.ONLINE, EventKind.USB_DEBUGGING)
    }
}

/**
 * What a read found. [damaged] is set when the file does not verify from
 * some line on (edited, a line removed, the MAC key gone, or the file gone
 * while its key remains): [events] then holds only the lines before it.
 * [interrupted] is the milder case: every whole line verifies and the file
 * ends in part of a line, which is what a write cut off by a crash or a
 * dead battery leaves. That is not treated as an exposure.
 */
class LogView(val events: List<Event>, val damaged: Boolean, val interrupted: Boolean = false) {
    /** Danger events nobody has acknowledged yet, oldest first. */
    val unacknowledged: List<Event>
        get() = events.drop(events.indexOfLast { it.kind == EventKind.ACKNOWLEDGED } + 1).filter { it.danger }

    /**
     * Whether this phone was ever found exposed, acknowledged or not: any
     * danger entry, or the mark a cleared log leaves when it held one. Only
     * a phone for which this is false has a clean record. Acknowledging
     * does not reset it, and neither does clearing the log.
     */
    val everExposed: Boolean
        get() = damaged || events.any { it.danger || it.kind == EventKind.EXPOSURE_PAST }

    companion object {
        val EMPTY = LogView(emptyList(), false)
    }
}

/**
 * The on-device event log: one append-only text file, never sent anywhere
 * (Bunker has no network permission).
 *
 * Each line is `seq TAB time TAB tag TAB detail TAB mac`, where mac is
 * HMAC-SHA256 over the previous line's mac and this line's first four
 * fields. The chain makes an edited or removed line show: every line after
 * it fails. It does not show lines cut off the end, and it is no defence
 * against someone who can use this app's Keystore key (a rooted phone).
 *
 * [macForWrite] may create the key; [macForRead] must not. Both are called
 * for every line, so they should be cheap: the app hands in a key derived
 * once per process from the Keystore key, not the Keystore itself.
 */
class EventLog(
    private val file: File,
    private val macForWrite: () -> (ByteArray) -> ByteArray,
    private val macForRead: () -> ((ByteArray) -> ByteArray)?,
    private val now: () -> Long = { System.currentTimeMillis() / 1000 },
) {
    fun read(): LogView {
        val text = try {
            if (file.exists()) file.readText(Charsets.UTF_8) else ""
        } catch (_: java.io.IOException) {
            return LogView(emptyList(), true)
        }
        // No file and no key: nothing was ever logged. No file but a key: there was a log, and it is gone.
        if (text.isEmpty()) return if (macForRead() == null) LogView.EMPTY else LogView(emptyList(), true)
        val mac = macForRead() ?: return LogView(emptyList(), true)
        val events = mutableListOf<Event>()
        var previous = GENESIS
        // every line ends with a newline: anything after the last one is a torn write
        val complete = text.endsWith('\n')
        val lines = text.split('\n').dropLast(1)
        for (line in lines) {
            val f = line.split('\t')
            val event = if (f.size == 5) parse(f) else null
            val body = line.substringBeforeLast('\t')
            if (event == null || event.seq != events.size + 1L || hex(mac(chain(previous, body))) != f[4]) {
                return LogView(events, true)
            }
            events += event
            previous = f[4]
        }
        // every whole line verified; only the unfinished last one is missing
        return LogView(events, damaged = false, interrupted = !complete)
    }

    /**
     * Add one event. A log that verifies gets one more line. A log that does
     * not is first cut back to the part that does (the file as found is kept
     * beside it as `events.log.damaged`) and gets a "did not verify" entry,
     * which stays flagged like an exposure until acknowledged: the damage
     * may have removed exactly the entries that mattered.
     */
    fun append(kind: EventKind, detail: String): LogView {
        val view = read()
        val mac = macForWrite()
        file.parentFile?.mkdirs()
        if (!view.damaged && !view.interrupted && file.exists()) {
            val event = Event(view.events.size + 1L, now(), kind, clean(detail))
            write(line(mac, lastMac(mac, view.events), event), append = true)
            return LogView(view.events + event, false)
        }
        if (view.damaged && file.exists()) runCatching { file.copyTo(File(file.path + ".damaged"), overwrite = true) }
        val events = view.events.toMutableList()
        if (view.damaged) {
            events += Event(events.size + 1L, now(), EventKind.LOG_DAMAGED, "${view.events.size} entries before the bad line kept; the rest is lost")
        } else if (view.interrupted) {
            events += Event(events.size + 1L, now(), EventKind.LOG_INTERRUPTED, "The last entry was not finished being written (the app was stopped or the phone lost power) and is lost")
        }
        events += Event(events.size + 1L, now(), kind, clean(detail))
        rewrite(mac, events)
        return LogView(events, false)
    }

    /**
     * Remove every entry. The new log starts with a line saying so; if
     * exposures were still unacknowledged, a second line carries that over,
     * so clearing is not a way to make the warning go away.
     */
    fun clear(): LogView {
        val old = read()
        val open = old.unacknowledged.size
        val events = mutableListOf(Event(1, now(), EventKind.LOG_CLEARED, "${old.events.size} earlier entries removed"))
        if (open > 0 || old.damaged) {
            events += Event(
                2, now(), EventKind.EXPOSURE_KEPT,
                (if (open == 1) "1 exposure was" else "$open exposures were") + " not acknowledged when the log was cleared" +
                    if (old.damaged) "; that log did not verify" else "",
            )
        } else if (old.everExposed) {
            // acknowledged, but it happened: the record of that outlives the entries
            events += Event(2, now(), EventKind.EXPOSURE_PAST, "Exposures in the cleared log had been acknowledged")
        }
        File(file.path + ".damaged").delete()
        file.parentFile?.mkdirs()
        rewrite(macForWrite(), events)
        return LogView(events, false)
    }

    private fun lastMac(mac: (ByteArray) -> ByteArray, events: List<Event>): String =
        events.fold(GENESIS) { previous, e -> hex(mac(chain(previous, body(e)))) }

    private fun line(mac: (ByteArray) -> ByteArray, previous: String, e: Event): String {
        val body = body(e)
        return "$body\t${hex(mac(chain(previous, body)))}\n"
    }

    private fun rewrite(mac: (ByteArray) -> ByteArray, events: List<Event>) {
        val text = StringBuilder()
        var previous = GENESIS
        for (e in events) {
            val l = line(mac, previous, e)
            text.append(l)
            previous = l.substringAfterLast('\t').trimEnd('\n')
        }
        val tmp = File(file.path + ".new")
        write(text.toString(), append = false, to = tmp)
        if (!tmp.renameTo(file)) {
            file.delete()
            if (!tmp.renameTo(file)) throw java.io.IOException("could not write the event log")
        }
    }

    /** Write and force it to storage before returning: an entry that only reached a cache is not an entry. */
    private fun write(text: String, append: Boolean, to: File = file) {
        java.io.FileOutputStream(to, append).use { out ->
            out.write(text.toByteArray(Charsets.UTF_8))
            out.flush()
            out.fd.sync()
        }
    }

    private fun parse(f: List<String>): Event? {
        val seq = f[0].toLongOrNull() ?: return null
        val time = f[1].toLongOrNull() ?: return null
        val kind = EventKind.of(f[2]) ?: return null
        if (!MAC.matches(f[4])) return null
        return Event(seq, time, kind, f[3])
    }

    private fun body(e: Event) = "${e.seq}\t${e.time}\t${e.kind.tag}\t${e.detail}"

    private fun chain(previous: String, body: String) = "$previous\n$body".toByteArray(Charsets.UTF_8)

    companion object {
        const val KEY_ALIAS = "bunker.log-mac.v1"
        const val FILE_NAME = "events.log"
        const val MAX_DETAIL = 400
        private const val GENESIS = "bunker-log-v1"
        private val MAC = Regex("^[0-9a-f]{64}$")

        /**
         * One line of plain text: no tabs or line breaks (the file's
         * separators), no other control or separator characters, and none
         * of the invisible formatting characters that can reorder what a
         * line appears to say. Cut at a whole character, never inside one.
         */
        fun clean(detail: String): String {
            val out = StringBuilder()
            var i = 0
            var count = 0
            while (i < detail.length && count < MAX_DETAIL) {
                val cp = detail.codePointAt(i)
                i += Character.charCount(cp)
                val type = Character.getType(cp).toByte()
                val drop = Character.isISOControl(cp) || type == Character.FORMAT || type == Character.LINE_SEPARATOR ||
                    type == Character.PARAGRAPH_SEPARATOR || type == Character.SURROGATE || type == Character.UNASSIGNED
                if (drop) out.append(' ') else out.appendCodePoint(cp)
                count++
            }
            return out.toString().trim()
        }

        private fun hex(b: ByteArray): String = b.joinToString("") { "%02x".format(it.toInt() and 0xff) }
    }
}
