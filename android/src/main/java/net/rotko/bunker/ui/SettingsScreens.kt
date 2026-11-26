package net.rotko.bunker.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import net.rotko.bunker.Authenticator
import net.rotko.bunker.BlindRules
import net.rotko.bunker.BuildConfig
import net.rotko.bunker.Core
import net.rotko.bunker.R
import net.rotko.bunker.Screen
import net.rotko.bunker.SeedState
import net.rotko.bunker.WalletProfile

private const val WIPE_WORD = "WIPE"

@Composable
fun SettingsScreen(vm: AppViewModel, auth: Authenticator) {
    val core = remember { Core.version() }
    val keyStorage = remember(vm.seedState) { vm.keyStorage() }

    Page("Settings", onBack = { vm.back() }) {
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text("Testnet", fontWeight = FontWeight.SemiBold)
                    Text(
                        "Sign for BSC testnet (chain 97) instead of BNB Smart Chain (chain 56).",
                        color = Tokens.TextMuted,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
                Switch(checked = vm.testnet, onCheckedChange = { vm.changeTestnet(it) })
            }
        }

        Spacer(Modifier.height(16.dp))
        TokenListSettings(vm)

        if (vm.seedState == SeedState.Ready) {
            Spacer(Modifier.height(16.dp))
            BlindSigningSettings(vm)
        }

        Spacer(Modifier.height(24.dp))
        Text("Wallet backup", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.height(8.dp))
        val wallet = vm.account?.wallet
        if (wallet != null) {
            InfoRow(
                "Wallet",
                when (wallet.kind) {
                    WalletProfile.Kind.BIP39 -> "BIP39 recovery phrase"
                    WalletProfile.Kind.SLIP39 -> "SLIP-39 shares"
                },
                mono = false,
            )
            InfoRow("Backup", wallet.backup, mono = false)
        }
        if (keyStorage != null) InfoRow("Key storage", keyStorage, mono = false)
        if (vm.seedState == SeedState.Ready) {
            if (wallet?.kind == WalletProfile.Kind.SLIP39) {
                Text(
                    "Your SLIP-39 shares were shown once, when this wallet was created. Bunker does not store them " +
                        "and cannot show them again. This wallet has no 24-word phrase.",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodyMedium,
                )
            } else {
                OutlinedButton(onClick = { vm.revealPhrase(auth) }, enabled = !vm.busy, modifier = Modifier.fillMaxWidth()) {
                    Text("Show recovery phrase")
                }
            }
            Spacer(Modifier.height(8.dp))
            if (wallet != null) {
                OutlinedButton(onClick = { vm.startCheckBackup() }, enabled = !vm.busy, modifier = Modifier.fillMaxWidth()) {
                    Text("Check my backup")
                }
                Spacer(Modifier.height(8.dp))
            } else {
                Text("Unlock on the home screen to see the backup type.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
                Spacer(Modifier.height(8.dp))
            }
        }
        if (vm.seedState != SeedState.None || vm.account != null || vm.tokenLists.isNotEmpty() || vm.tokenListProblems.isNotEmpty()) {
            OutlinedButton(
                onClick = { vm.navigate(Screen.Wipe) },
                colors = ButtonDefaults.outlinedButtonColors(contentColor = Tokens.Error),
                modifier = Modifier.fillMaxWidth(),
            ) { Text("Wipe") }
        } else {
            Text("No recovery phrase stored.", color = Tokens.TextMuted)
        }
        ErrorText(vm.error)

        Spacer(Modifier.height(24.dp))
        Text("About", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.height(8.dp))
        InfoRow("App", BuildConfig.VERSION_NAME)
        InfoRow("Core", core.getOrElse { "failed to load: ${it.message}" }, error = core.isFailure)
        Spacer(Modifier.height(12.dp))
        Image(painterResource(R.drawable.bunker_mark), contentDescription = "Bunker mark", modifier = Modifier.width(37.dp).height(40.dp))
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
            "This deletes your wallet from this phone",
            listOf(
                "The encrypted wallet, its keystore key, the cached addresses and any token lists are deleted. " +
                    "Without your written backup (recovery phrase or shares), funds on these addresses are lost.",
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
        ) { Text("Wipe") }
    }
}

@Composable
private fun BlindSigningSettings(vm: AppViewModel) {
    Card {
        Text("Blind signing (dangerous)", fontWeight = FontWeight.SemiBold, color = Tokens.Error)
        Text(
            "Lets Bunker sign a contract call it cannot read, for one signature or 10 minutes, whichever comes " +
                "first. Bunker then shows only the contract, the BNB sent, the fee and a fingerprint of the call. " +
                "If your computer or hot wallet is compromised, one blind signature can empty this account.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )
        Spacer(Modifier.height(10.dp))
        when {
            vm.blindWindow != null -> OutlinedButton(onClick = { vm.disableBlindSigning() }, modifier = Modifier.fillMaxWidth()) {
                Text("Turn off blind signing")
            }
            vm.blindRecord == null -> Text(
                "Unavailable: the blind signature record failed its integrity check. Wipe Bunker to reset it.",
                color = Tokens.Error,
                style = MaterialTheme.typography.bodySmall,
            )
            else -> OutlinedButton(
                onClick = { vm.navigate(Screen.BlindSigning) },
                colors = ButtonDefaults.outlinedButtonColors(contentColor = Tokens.Error),
                modifier = Modifier.fillMaxWidth(),
            ) { Text("Turn on blind signing") }
        }
    }
}

/** Typed consent, then device authentication. No shortcut leads here except Settings. */
@Composable
fun BlindSigningScreen(vm: AppViewModel, auth: Authenticator) {
    var typed by remember { mutableStateOf("") }
    Page("Blind signing", onBack = { vm.back() }) {
        AlertBox(
            "Bunker cannot read what you would sign",
            listOf(
                "Blind signing lets Bunker sign contract calls it cannot show. You would see the contract, the BNB " +
                    "sent, the fee and a fingerprint of the call, but not what the call does.",
                "If your computer, browser or hot wallet is compromised, or someone is telling you to do this, one " +
                    "blind signature can take everything in this account.",
                "It turns itself off after one blind signature or 10 minutes.",
            ),
        )
        Spacer(Modifier.height(16.dp))
        Text("Type this sentence to continue:", color = Tokens.TextMuted)
        Spacer(Modifier.height(4.dp))
        Text(BlindRules.CONSENT_SENTENCE, fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.height(8.dp))
        OutlinedTextField(
            value = typed,
            onValueChange = { typed = it },
            singleLine = true,
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(16.dp))
        Button(
            onClick = { vm.enableBlindSigning(typed, auth) },
            enabled = BlindRules.consentMatches(typed) && !vm.busy,
            colors = ButtonDefaults.buttonColors(containerColor = Tokens.Error, contentColor = Tokens.Text),
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Turn on blind signing") }
        ErrorText(vm.error)
    }
}
