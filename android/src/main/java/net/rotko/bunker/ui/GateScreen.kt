package net.rotko.bunker.ui

import android.content.Intent
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardCapitalization
import net.rotko.bunker.AirGapStatus
import net.rotko.bunker.AppViewModel

@Composable
fun GateScreen(vm: AppViewModel) {
    val g = vm.gate ?: return
    BackHandler { vm.cancelGate() }
    val context = LocalContext.current
    GateContent(
        doing = g.action.doing,
        why = g.action.why,
        blockersNow = AirGapStatus.Gate.blockers(LocalAirGapStatus.current),
        onSettings = {
            runCatching { context.startActivity(Intent(Settings.ACTION_AIRPLANE_MODE_SETTINGS)) }
                .recoverCatching { context.startActivity(Intent(Settings.ACTION_SETTINGS)) }
        },
        onDevSettings = { runCatching { context.startActivity(Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS)) } },
        onContinue = { vm.passGate() },
        onBypass = { vm.bypassGate(it) },
        onCancel = { vm.cancelGate() },
    )
}

/**
 * The warning before a secret-bearing action while the phone is exposed,
 * from state only. [blockersNow] is read live: once everything is off, the
 * plain Continue replaces the typed override.
 */
@Composable
fun GateContent(
    doing: String,
    why: String,
    blockersNow: List<String>,
    onSettings: () -> Unit,
    onDevSettings: () -> Unit,
    onContinue: () -> Unit,
    onBypass: (String) -> Boolean,
    onCancel: () -> Unit,
) {
    var typed by remember { mutableStateOf("") }
    var wrong by remember { mutableStateOf(false) }
    val sealed = blockersNow.isEmpty()
    Page(
        if (sealed) "Phone sealed" else "Phone not sealed",
        onBack = onCancel,
        header = { HazardStripe(color = if (sealed) Tokens.Ok else Tokens.Danger) },
    ) {
        if (sealed) {
            Callout("Sealed now", listOf("Every radio and USB debugging are off. You can go on."), CalloutTone.Info)
            Spacer(Modifier.height(Dimens.S4))
            Button(onClick = onContinue, modifier = Modifier.fillMaxWidth()) { Text("Continue") }
            Spacer(Modifier.height(Dimens.S3))
            OutlinedButton(onClick = onCancel, modifier = Modifier.fillMaxWidth()) { Text("Cancel") }
            return@Page
        }
        Callout("You are about to $doing while this phone can be reached", blockersNow)
        Spacer(Modifier.height(Dimens.S4))
        Text(why, style = MaterialTheme.typography.bodyLarge)
        Spacer(Modifier.height(Dimens.S4))
        Button(onClick = onSettings, modifier = Modifier.fillMaxWidth()) { Text("Open airplane mode settings") }
        if (blockersNow.any { it.startsWith("USB debugging") }) {
            Spacer(Modifier.height(Dimens.S3))
            OutlinedButton(onClick = onDevSettings, modifier = Modifier.fillMaxWidth()) { Text("Open developer options") }
        }
        Spacer(Modifier.height(Dimens.S3))
        OutlinedButton(onClick = onCancel, modifier = Modifier.fillMaxWidth()) { Text("Cancel") }

        SectionHeader("Go on anyway")
        Text(
            "Only if you mean to. The override is written to the event log with what was on, and stays flagged until you acknowledge it. " +
                "Type ${AirGapStatus.Gate.BYPASS_WORD} to continue.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodyMedium,
        )
        Spacer(Modifier.height(Dimens.S3))
        NameField(typed, label = "Type ${AirGapStatus.Gate.BYPASS_WORD}", capitalization = KeyboardCapitalization.Characters) {
            typed = it.take(20)
            wrong = false
        }
        Spacer(Modifier.height(Dimens.S3))
        DangerOutlinedButton(
            onClick = { if (!onBypass(typed)) wrong = true },
            enabled = typed.isNotBlank(),
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Continue while exposed") }
        if (wrong) ErrorText("Type ${AirGapStatus.Gate.BYPASS_WORD} exactly, in capitals.")
    }
}
