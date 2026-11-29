package net.rotko.bunker.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.BuildConfig
import net.rotko.bunker.Core
import net.rotko.bunker.R
import net.rotko.bunker.Screen

private const val WIPE_WORD = "WIPE"

@Composable
fun SettingsScreen(vm: AppViewModel) {
    val core = remember { Core.version() }
    SettingsContent(
        testnet = vm.testnet,
        onTestnet = { vm.changeTestnet(it) },
        tokenLists = { TokenListSettings(vm) },
        keySetCount = vm.keySets.size,
        canWipe = vm.keySets.isNotEmpty() || vm.tokenLists.isNotEmpty() || vm.tokenListProblems.isNotEmpty(),
        onWipe = { vm.navigate(Screen.Wipe) },
        error = vm.error,
        appVersion = BuildConfig.VERSION_NAME,
        core = core,
        logSummary = logSummary(vm.log),
        onLog = { vm.navigate(Screen.Log) },
        onGuide = { vm.navigate(Screen.Guide) },
    )
}

/** Settings, from state only; [tokenLists] draws the token list section. */
@Composable
fun SettingsContent(
    testnet: Boolean,
    onTestnet: (Boolean) -> Unit,
    tokenLists: @Composable () -> Unit,
    keySetCount: Int,
    canWipe: Boolean,
    onWipe: () -> Unit,
    error: String?,
    appVersion: String,
    core: Result<String>,
    logSummary: String = "",
    onLog: () -> Unit = {},
    onGuide: () -> Unit = {},
) {
    Page(null, onBack = null, header = { PageHeader("Settings", "This phone") }) {
        SectionHeader("Network", top = 0.dp)
        ListRow(chevron = false) {
            Column(Modifier.weight(1f)) {
                Text("Testnet", style = MaterialTheme.typography.titleMedium)
                Text(
                    "Sign for BSC testnet (chain 97) instead of BNB Smart Chain (chain 56).",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
            Spacer(Modifier.width(Dimens.S3))
            Switch(checked = testnet, onCheckedChange = onTestnet)
        }

        SectionHeader("Token lists")
        Spacer(Modifier.height(Dimens.S3))
        tokenLists()

        SectionHeader("This phone")
        Text(
            "Recovery phrases, backup checks, renaming and deleting are per key set: open one in Key sets.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.padding(vertical = Dimens.S3),
        )
        Hairline()
        ListRow(onClick = onGuide) {
            Column(Modifier.weight(1f)) {
                Text("Setup and use", style = MaterialTheme.typography.titleMedium)
                Text(
                    "How to prepare the phone, install offline, make keys and sign, and what none of it covers.",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        ListRow(onClick = onLog) {
            Column(Modifier.weight(1f)) {
                Text("Event log", style = MaterialTheme.typography.titleMedium)
                Text(
                    "Every time radio silence was broken, and what was signed, shown or changed. $logSummary",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        if (canWipe) {
            ListRow(onClick = onWipe) {
                Column(Modifier.weight(1f)) {
                    Text("Wipe everything", color = Tokens.Danger, style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Every key set ($keySetCount), every keystore key and every token list. The event log stays and records the wipe.",
                        color = Tokens.TextMuted,
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
        } else {
            Text("No key set stored.", color = Tokens.TextMuted, modifier = Modifier.padding(vertical = Dimens.S3))
        }
        ErrorText(error)

        SectionHeader("About")
        Spacer(Modifier.height(Dimens.S4))
        Plate {
            Image(
                painterResource(R.drawable.bunker_lockup),
                contentDescription = "Bunker",
                modifier = Modifier.padding(top = Dimens.S2).width(165.dp).height(32.dp),
            )
            Spacer(Modifier.height(Dimens.S3))
            // Plain text: the app is offline and opens no links.
            Text("by Rotko Networks \u00b7 rotko.net", color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium)
            Spacer(Modifier.height(Dimens.S3))
            Hairline()
            InfoRow("App", appVersion)
            InfoRow("Core", core.getOrElse { "failed to load: ${it.message}" }, error = core.isFailure)
            Hairline()
            Spacer(Modifier.height(Dimens.S3))
            Text(
                "Bunker is an offline signer for BNB Smart Chain. It is an independent " +
                    "project and is not affiliated with BNB Chain.",
                color = Tokens.TextMuted,
                style = MaterialTheme.typography.bodyMedium,
            )
            Spacer(Modifier.height(Dimens.S3))
            Chip("Apache-2.0", ChipTone.Neutral)
        }
    }
}

@Composable
fun RevealScreen(vm: AppViewModel) {
    Page("Recovery phrase", onBack = { vm.back() }) {
        AlertBox(null, listOf("Anyone who sees these words can take your funds. Hidden again when you leave this screen or the app."))
        Spacer(Modifier.height(Dimens.S4))
        WordGrid(vm.revealedWords)
        Spacer(Modifier.height(Dimens.S6))
        Button(onClick = { vm.back() }, modifier = Modifier.fillMaxWidth()) { Text("Hide") }
    }
}

@Composable
fun WipeScreen(vm: AppViewModel) = WipeContent(onBack = { vm.back() }, onWipe = { vm.wipe() })

/** Wipe everything, from state only. */
@Composable
fun WipeContent(onBack: () -> Unit, onWipe: () -> Unit) {
    var typed by remember { mutableStateOf("") }
    Page("Wipe", onBack = onBack, header = { HazardStripe(color = Tokens.Danger) }) {
        Illustration(R.drawable.bunker_wipe, "The bunker door blown open", height = 96.dp)
        Spacer(Modifier.height(16.dp))
        AlertBox(
            "This deletes every key set from this phone",
            listOf(
                "Every key set's encrypted wallet, keystore keys, cached addresses and name, and every token list, " +
                    "are deleted. Without your written backups (recovery phrases or shares), funds on these " +
                    "addresses are lost.",
                "To remove one key set only, open it in Key sets and choose Delete key set.",
                "The event log is kept and records the wipe. It still names the key sets, their fingerprints and " +
                    "what was signed; clear it in Settings, Event log, if that should go too.",
            ),
        )
        Spacer(Modifier.height(16.dp))
        Text("Type $WIPE_WORD to confirm.", color = Tokens.TextMuted)
        Spacer(Modifier.height(8.dp))
        NameField(typed, label = null, capitalization = KeyboardCapitalization.Characters) { typed = it }
        Spacer(Modifier.height(16.dp))
        DangerButton(
            onClick = onWipe,
            enabled = typed.trim() == WIPE_WORD,
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Wipe everything") }
    }
}
