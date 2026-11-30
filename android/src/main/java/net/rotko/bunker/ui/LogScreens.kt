package net.rotko.bunker.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Event
import net.rotko.bunker.LogView
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/** Most entries drawn at once; the file keeps all of them. */
private const val SHOWN = 300

private val TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss 'UTC'").withZone(ZoneOffset.UTC)

fun logTime(seconds: Long): String = TIME.format(Instant.ofEpochSecond(seconds))

@Composable
fun LogScreen(vm: AppViewModel) = LogContent(
    log = vm.log,
    error = vm.error,
    onBack = { vm.back() },
    onAcknowledge = { vm.acknowledgeExposure() },
    onClear = { vm.clearLog() },
    logError = vm.logError,
)

/** The event log, newest first, from state only. */
@Composable
fun LogContent(log: LogView, error: String?, onBack: () -> Unit, onAcknowledge: () -> Unit, onClear: () -> Unit, logError: String? = null) {
    val open = log.unacknowledged
    Page("Event log", onBack = onBack) {
        if (logError != null) {
            Callout("The log is not being written", listOf(logError, "Free some storage and open Bunker again. Until an entry is written, what happens on this phone leaves no record."))
            Spacer(Modifier.height(Dimens.S4))
        }
        if (open.isNotEmpty()) {
            Callout(
                if (open.size == 1) "1 exposure not yet acknowledged" else "${open.size} exposures not yet acknowledged",
                listOf(
                    "Since you last acknowledged, Bunker found this phone's radios or USB debugging on, or its log " +
                        "damaged. The entries are marked below. If you did not expect them, treat the keys on this phone as exposed.",
                ),
            )
            Spacer(Modifier.height(Dimens.S3))
            Button(onClick = onAcknowledge, modifier = Modifier.fillMaxWidth()) { Text("I have seen these") }
            Spacer(Modifier.height(Dimens.S4))
        }
        if (log.damaged) {
            Callout(
                "The log does not verify",
                listOf(
                    "Part of the log file was changed, removed or cut short outside Bunker, or its key is gone. " +
                        "Only the entries before the first bad line are shown.",
                ),
            )
            Spacer(Modifier.height(Dimens.S4))
        }
        Text(
            "What happened on this phone, written as it happened. It never leaves the phone. " +
            "A radio or USB debugging found on while no key set was stored is recorded but not flagged: there was nothing to expose. " +
                "Times come from this phone's clock, which nothing corrects while it is offline. " +
                "Bunker can only see the radios while it is open.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodyMedium,
        )
        ErrorText(error)
        SectionHeader(if (log.events.size == 1) "1 entry" else "${log.events.size} entries")
        if (log.events.isEmpty()) {
            Text("Nothing has been logged yet.", color = Tokens.TextMuted, modifier = Modifier.padding(vertical = Dimens.S3))
        }
        val flagged = open.map { it.seq }.toSet()
        log.events.asReversed().take(SHOWN).forEach { e -> EventRow(e, flagged = e.seq in flagged) }
        if (log.events.size > SHOWN) {
            Text(
                "${log.events.size - SHOWN} older entries are kept in the file and not drawn here.",
                color = Tokens.TextMuted,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.padding(vertical = Dimens.S3),
            )
        }
        if (log.events.isNotEmpty()) {
            Spacer(Modifier.height(Dimens.S6))
            var sure by remember { mutableStateOf(false) }
            if (sure) {
                Text(
                    "This removes every entry. The new log starts with one line saying it was cleared. " +
                        "Exposures you have not acknowledged stay flagged.",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodyMedium,
                )
                Spacer(Modifier.height(Dimens.S3))
                Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(Dimens.S3)) {
                    OutlinedButton(onClick = { sure = false }, modifier = Modifier.weight(1f)) { Text("Keep") }
                    DangerButton(onClick = { sure = false; onClear() }, modifier = Modifier.weight(1f)) { Text("Clear log") }
                }
            } else {
                DangerOutlinedButton(onClick = { sure = true }, modifier = Modifier.fillMaxWidth()) { Text("Clear log") }
            }
        }
    }
}

@Composable
private fun EventRow(e: Event, flagged: Boolean) {
    Column(Modifier.fillMaxWidth().padding(vertical = Dimens.RowVertical)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                if (e.withoutKeys) "${e.kind.title}, no keys on the phone" else e.kind.title,
                style = MaterialTheme.typography.titleSmall,
                color = if (e.danger) Tokens.Danger else Tokens.Text,
                modifier = Modifier.weight(1f),
            )
            if (flagged) {
                Spacer(Modifier.width(Dimens.S2))
                Chip("Not acknowledged", ChipTone.Danger)
            }
        }
        if (e.detail.isNotEmpty()) {
            Spacer(Modifier.height(Dimens.S1))
            Text(e.detail, color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium)
        }
        Spacer(Modifier.height(Dimens.S1))
        Text("#${e.seq} · ${logTime(e.time)}", color = Tokens.TextMuted, style = MonoStyles.Small)
    }
    Hairline()
}

/** For the home screen: exposures nobody has acknowledged, with the way to the log. */
@Composable
fun ExposureNotice(log: LogView, onOpen: () -> Unit, logError: String? = null) {
    val open = log.unacknowledged
    if (logError != null) {
        Callout("The event log is not being written", listOf(logError))
        Spacer(Modifier.height(Dimens.S3))
    }
    if (open.isEmpty() && !log.damaged) return
    val last = open.lastOrNull()
    Callout(
        when {
            open.isEmpty() -> "The event log does not verify"
            open.size == 1 -> "1 exposure not acknowledged"
            else -> "${open.size} exposures not acknowledged"
        },
        listOfNotNull(
            last?.let { "Radio silence broken, USB debugging on, or the log damaged. Last: ${it.kind.title}, ${logTime(it.time)}." },
            if (log.damaged) "Part of the log file was changed or removed outside Bunker." else null,
        ),
    )
    Spacer(Modifier.height(Dimens.S3))
    OutlinedButton(onClick = onOpen, modifier = Modifier.fillMaxWidth()) { Text("Open the event log") }
    Spacer(Modifier.height(Dimens.S4))
}

/** Words for the Settings row. */
fun logSummary(log: LogView): String {
    val n = log.events.size
    val open = log.unacknowledged.size
    return buildString {
        append(if (n == 1) "1 entry" else "$n entries")
        if (open > 0) append(" · $open not acknowledged")
        if (log.damaged) append(" · does not verify")
    }
}
