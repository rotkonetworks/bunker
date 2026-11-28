package net.rotko.bunker.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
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
) {
    Page("Settings", onBack = null) {
        SectionHeader("Network")
        ListRow(chevron = false) {
            Column(Modifier.weight(1f)) {
                Text("Testnet", style = MaterialTheme.typography.titleMedium)
                Text(
                    "Sign for BSC testnet (chain 97) instead of BNB Smart Chain (chain 56).",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            Spacer(Modifier.width(12.dp))
            Switch(checked = testnet, onCheckedChange = onTestnet)
        }

        SectionHeader("Token lists")
        Spacer(Modifier.height(10.dp))
        tokenLists()

        SectionHeader("This phone")
        Text(
            "Recovery phrases, backup checks, renaming and deleting are per key set: open one in Key sets.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.padding(vertical = 10.dp),
        )
        if (canWipe) {
            ListRow(onClick = onWipe) {
                Column(Modifier.weight(1f)) {
                    Text("Wipe everything", color = Tokens.Error, style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Every key set ($keySetCount), every keystore key and every token list.",
                        color = Tokens.TextMuted,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        } else {
            Text("No key set stored.", color = Tokens.TextMuted, modifier = Modifier.padding(vertical = 10.dp))
        }
        ErrorText(error)

        SectionHeader("About")
        Spacer(Modifier.height(12.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Image(painterResource(R.drawable.bunker_mark), contentDescription = "Bunker mark", modifier = Modifier.width(37.dp).height(40.dp))
            Spacer(Modifier.width(12.dp))
            Column {
                Text("Bunker \u00b7 by Rotko Networks", style = MaterialTheme.typography.titleMedium)
                // Plain text: the app is offline and opens no links.
                Text("rotko.net", color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium)
            }
        }
        Spacer(Modifier.height(8.dp))
        InfoRow("App", appVersion)
        InfoRow("Core", core.getOrElse { "failed to load: ${it.message}" }, error = core.isFailure)
        Spacer(Modifier.height(8.dp))
        Text(
            "Bunker is an offline signer for BNB Smart Chain. It is an independent " +
                "project and is not affiliated with BNB Chain.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodyMedium,
        )
        Spacer(Modifier.height(8.dp))
        Text("Licensed under Apache-2.0.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
fun RevealScreen(vm: AppViewModel) {
    Page("Recovery phrase", onBack = { vm.back() }) {
        AlertBox(null, listOf("Anyone who sees these words can take your funds. Hidden again when you leave this screen or the app."))
        Spacer(Modifier.height(16.dp))
        WordGrid(vm.revealedWords)
        Spacer(Modifier.height(20.dp))
        Button(onClick = { vm.back() }, modifier = Modifier.fillMaxWidth()) { Text("Hide") }
    }
}

@Composable
fun WipeScreen(vm: AppViewModel) {
    var typed by remember { mutableStateOf("") }
    Page("Wipe", onBack = { vm.back() }) {
        Illustration(R.drawable.bunker_wipe, "The bunker door blown open", height = 96.dp)
        Spacer(Modifier.height(16.dp))
        AlertBox(
            "This deletes every key set from this phone",
            listOf(
                "Every key set's encrypted wallet, keystore keys, cached addresses and name, and every token list, " +
                    "are deleted. Without your written backups (recovery phrases or shares), funds on these " +
                    "addresses are lost.",
                "To remove one key set only, open it in Key sets and choose Delete key set.",
            ),
        )
        Spacer(Modifier.height(16.dp))
        Text("Type $WIPE_WORD to confirm.", color = Tokens.TextMuted)
        Spacer(Modifier.height(8.dp))
        OutlinedTextField(
            value = typed,
            onValueChange = { typed = it },
            singleLine = true,
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(16.dp))
        Button(
            onClick = { vm.wipe() },
            enabled = typed.trim() == WIPE_WORD,
            colors = ButtonDefaults.buttonColors(containerColor = Tokens.Error, contentColor = Tokens.Text),
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Wipe everything") }
    }
}
