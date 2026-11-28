package net.rotko.bunker.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.KeySet
import net.rotko.bunker.KeySetName
import net.rotko.bunker.R
import net.rotko.bunker.Screen
import net.rotko.bunker.SeedState
import net.rotko.bunker.WalletProfile

private const val DELETE_WORD = "DELETE"

/** "24 words", "SLIP-39 any 2 of 3", ...: the kind column of the list. */
fun kindLabel(wallet: WalletProfile?): String = when (wallet?.kind) {
    null -> "Not loaded"
    WalletProfile.Kind.BIP39 -> "${wallet.words} words"
    WalletProfile.Kind.SLIP39 -> {
        val any = Regex("any (\\d+) of (\\d+)").find(wallet.backup)
        if (any != null) {
            "SLIP-39 ${any.groupValues[1]}-of-${any.groupValues[2]}"
        } else {
            "SLIP-39 " + wallet.backup.substringAfter(": ")
        }
    }
}

// ---- the list (home) ----------------------------------------------------------------

@Composable
fun KeySetsScreen(vm: AppViewModel) = KeySetsContent(
    keySets = vm.keySets,
    storageProblem = vm.storageProblem,
    error = vm.error,
    onAdd = { vm.startAddKeySet() },
    onOpen = { vm.openKeySet(it) },
)

/** The key set list, from state only (screenshot tests draw it with fake key sets). */
@Composable
fun KeySetsContent(
    keySets: List<KeySet>,
    storageProblem: String?,
    error: String?,
    onAdd: () -> Unit,
    onOpen: (Int) -> Unit,
) {
    Page(
        "Key sets",
        onBack = null,
        actions = { IconButton(BunkerIcons.Add, "Add key set", onAdd, tint = Tokens.Yellow) },
    ) {
        storageProblem?.let {
            AlertBox("Storage problem", listOf(it))
            Spacer(Modifier.height(12.dp))
        }
        val airGap = LocalAirGapStatus.current
        // The top bar says Sealed/Exposed; when exposed, say what is on.
        if (!airGap.isAirGapped) {
            AirGapBanner(airGap, keysStored = keySets.isNotEmpty())
            Spacer(Modifier.height(12.dp))
        }
        if (keySets.isEmpty()) {
            EmptyKeySets(error, onAdd)
            return@Page
        }
        Hairline()
        keySets.forEach { set -> KeySetRow(set) { onOpen(set.id) } }
        Spacer(Modifier.height(16.dp))
        OutlinedButton(onClick = onAdd, modifier = Modifier.fillMaxWidth()) { Text("Add key set") }
        ErrorText(error)
        Spacer(Modifier.height(12.dp))
        Text(
            "When you scan a request, Bunker signs with the key set whose fingerprint the request names.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

@Composable
private fun KeySetRow(set: KeySet, onClick: () -> Unit) {
    val account = set.account
    ListRow(onClick = onClick) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    set.name,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    modifier = Modifier.weight(1f, fill = false),
                )
                Spacer(Modifier.width(8.dp))
                when {
                    set.state == SeedState.Invalidated -> Chip("Locked out", Tokens.Error)
                    else -> Chip(kindLabel(account?.wallet), if (account == null) Tokens.Yellow else Tokens.TextMuted)
                }
            }
            Spacer(Modifier.height(4.dp))
            if (account != null) {
                Text(account.fingerprint, color = Tokens.TextMuted, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
                Text(account.addresses.first(), fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall, maxLines = 1)
            } else {
                Text("Addresses not loaded. Open to unlock.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

@Composable
private fun EmptyKeySets(error: String?, onAdd: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = 24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Illustration(R.drawable.bunker_keys_bunkered, "A key inside the bunker", height = 96.dp)
        Spacer(Modifier.height(16.dp))
        Text("Your keys stay bunkered.", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(8.dp))
        Text(
            "No key set yet. Create a new wallet, or import one from a recovery phrase, SLIP-39 shares or a " +
                "Banana Split backup.",
            style = MaterialTheme.typography.bodyMedium,
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(20.dp))
        Button(onClick = onAdd, modifier = Modifier.fillMaxWidth()) { Text("Add key set") }
    }
    ErrorText(error)
}

// ---- detail --------------------------------------------------------------------------

@Composable
fun KeySetDetailScreen(vm: AppViewModel, auth: Authenticator) {
    val set = vm.selected
    val keyStorage = remember(set?.id, set?.state) { set?.let { vm.keyStorage(it.id) } }
    KeySetDetailContent(
        set = set,
        keyStorage = keyStorage,
        busy = vm.busy,
        error = vm.error,
        onBack = { vm.back() },
        onUnlock = { vm.rebuildAccount(it, auth) },
        onPair = { vm.navigate(Screen.Pairing) },
        onReveal = { if (!vm.busy) vm.revealPhrase(auth) },
        onCheckBackup = { if (!vm.busy) vm.startCheckBackup() },
        onRename = { id, name -> vm.renameKeySet(id, name) },
        onDelete = { vm.navigate(Screen.DeleteKeySet) },
    )
}

/** One key set, from state only. */
@Composable
fun KeySetDetailContent(
    set: KeySet?,
    keyStorage: String?,
    busy: Boolean,
    error: String?,
    onBack: () -> Unit,
    onUnlock: (Int) -> Unit,
    onPair: () -> Unit,
    onReveal: () -> Unit,
    onCheckBackup: () -> Unit,
    onRename: (Int, String) -> Boolean,
    onDelete: () -> Unit,
) {
    if (set == null) {
        Page("Key set", onBack = onBack) { Text("This key set is gone.", color = Tokens.TextMuted) }
        return
    }
    val account = set.account
    var renaming by rememberSaveable(set.id) { mutableStateOf(false) }

    Page(set.name, onBack = onBack) {
        // Header: kind and fingerprint.
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (set.state == SeedState.Invalidated) Chip("Locked out", Tokens.Error) else Chip(kindLabel(account?.wallet))
            Spacer(Modifier.width(8.dp))
            account?.let {
                Text("Fingerprint ${it.fingerprint}", color = Tokens.TextMuted, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
            }
        }
        Spacer(Modifier.height(12.dp))

        when {
            set.state == SeedState.Invalidated -> {
                AlertBox(
                    "Key set locked out",
                    listOf(
                        "The keystore key protecting this key set was invalidated (screen lock removed or " +
                            "biometrics changed). Delete it and import it again from your written backup.",
                    ),
                )
            }
            account == null -> {
                Text("Addresses not loaded", style = MaterialTheme.typography.titleMedium)
                Spacer(Modifier.height(4.dp))
                Text("Unlock once to derive the addresses and pairing code.", color = Tokens.TextMuted)
                Spacer(Modifier.height(12.dp))
                Button(onClick = { onUnlock(set.id) }, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
                    Text("Unlock")
                }
            }
        }

        if (account != null) {
            OutlinedButton(onClick = onPair, modifier = Modifier.fillMaxWidth()) {
                Text("Connect to MetaMask / Rabby")
            }
            Addresses(set.id, account.addresses)
        }

        SectionHeader("Backup")
        val wallet = account?.wallet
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
        if (set.state == SeedState.Ready && wallet != null) {
            if (wallet.kind == WalletProfile.Kind.SLIP39) {
                Text(
                    "The SLIP-39 shares were shown once, when this key set was created. Bunker does not store them " +
                        "and cannot show them again. This wallet has no 24-word phrase.",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.padding(vertical = 8.dp),
                )
            } else {
                ListRow(onClick = onReveal) {
                    Text("Show recovery phrase", modifier = Modifier.weight(1f))
                }
            }
            ListRow(onClick = onCheckBackup) {
                Text("Check my backup", modifier = Modifier.weight(1f))
            }
        }

        SectionHeader("Manage")
        if (renaming) {
            RenameField(set, onRename) { renaming = false }
        } else {
            ListRow(onClick = { renaming = true }) {
                Text("Rename", modifier = Modifier.weight(1f))
                Text(set.name, color = Tokens.TextMuted, maxLines = 1)
            }
        }
        ListRow(onClick = onDelete) {
            Text("Delete key set", color = Tokens.Error, modifier = Modifier.weight(1f))
        }
        ErrorText(error)
    }
}

/** Addresses 0-4 as rows; tapping one shows its QR under it. */
@Composable
private fun Addresses(id: Int, addresses: List<String>) {
    var open by rememberSaveable(id) { mutableStateOf(-1) }
    SectionHeader("Addresses")
    addresses.forEachIndexed { i, address ->
        Column(Modifier.fillMaxWidth()) {
            Row(
                Modifier.fillMaxWidth().clickable { open = if (open == i) -1 else i }.padding(vertical = Dimens.RowVertical),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Row {
                        Text("Account #$i", style = MaterialTheme.typography.labelMedium)
                        Spacer(Modifier.width(8.dp))
                        Text("m/44'/60'/0'/0/$i", color = Tokens.TextMuted, style = MaterialTheme.typography.labelSmall, fontFamily = FontFamily.Monospace)
                    }
                    Spacer(Modifier.height(2.dp))
                    Text(address, fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall)
                }
                Text(if (open == i) "Hide QR" else "QR", color = Tokens.Yellow, style = MaterialTheme.typography.labelSmall)
            }
            if (open == i) {
                QrCode(address, Modifier.padding(bottom = Dimens.RowVertical))
            }
            Hairline()
        }
    }
}

@Composable
private fun RenameField(set: KeySet, onRename: (Int, String) -> Boolean, done: () -> Unit) {
    var name by remember(set.id) { mutableStateOf(set.name) }
    Column(Modifier.padding(vertical = 10.dp)) {
        OutlinedTextField(
            value = name,
            onValueChange = { if (it.length <= KeySetName.MAX_LENGTH) name = it },
            singleLine = true,
            label = { Text("Name") },
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = done, modifier = Modifier.weight(1f)) { Text("Cancel") }
            Button(
                onClick = { if (onRename(set.id, name)) done() },
                enabled = KeySetName.clean(name) != null,
                modifier = Modifier.weight(1f),
            ) { Text("Save") }
        }
    }
    Hairline()
}

// ---- add ---------------------------------------------------------------------------

@Composable
fun AddKeySetScreen(vm: AppViewModel) = AddKeySetContent(
    initialName = vm.pendingName,
    error = vm.error,
    onBack = { vm.back() },
    onChoose = { name, create -> vm.chooseName(name, create) },
)

@Composable
fun AddKeySetContent(initialName: String, error: String?, onBack: () -> Unit, onChoose: (String, Boolean) -> Unit) {
    // The name is not secret: the system keyboard is fine for it.
    var name by remember { mutableStateOf(initialName) }
    Page("Add key set", onBack = onBack) {
        Text(
            "Each key set is one wallet with its own name, its own encrypted storage and its own keystore key.",
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(16.dp))
        OutlinedTextField(
            value = name,
            onValueChange = { if (it.length <= KeySetName.MAX_LENGTH) name = it },
            singleLine = true,
            label = { Text("Name") },
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        SectionHeader("New wallet")
        ListRow(onClick = { onChoose(name, true) }) {
            Column(Modifier.weight(1f)) {
                Text("Create", style = MaterialTheme.typography.titleMedium)
                Text("A 24-word recovery phrase, or SLIP-39 shares.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
            }
        }
        SectionHeader("Existing wallet")
        ListRow(onClick = { onChoose(name, false) }) {
            Column(Modifier.weight(1f)) {
                Text("Import", style = MaterialTheme.typography.titleMedium)
                Text(
                    "A recovery phrase, SLIP-39 shares or a Banana Split backup.",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        ErrorText(error)
    }
}

// ---- delete ------------------------------------------------------------------------

@Composable
fun DeleteKeySetScreen(vm: AppViewModel, auth: Authenticator) {
    val set = vm.selected ?: return
    var typed by remember(set.id) { mutableStateOf("") }
    Page("Delete key set", onBack = { vm.back() }) {
        Illustration(R.drawable.bunker_wipe, "The bunker door blown open", height = 96.dp)
        Spacer(Modifier.height(16.dp))
        AlertBox(
            "This deletes \"${set.name}\" from this phone",
            listOf(
                "Its encrypted wallet, its keystore keys, its cached addresses and its name are deleted. Other key " +
                    "sets and token lists stay.",
                "Without the written backup (recovery phrase or shares), funds on these addresses are lost.",
            ),
        )
        set.account?.let {
            Spacer(Modifier.height(12.dp))
            InfoRow("Fingerprint", it.fingerprint)
            InfoRow("Account #0", it.addresses.first())
        }
        Spacer(Modifier.height(16.dp))
        Text("Type $DELETE_WORD to confirm.", color = Tokens.TextMuted)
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
            onClick = { vm.deleteKeySet(set.id, auth) },
            enabled = !vm.busy && typed.trim() == DELETE_WORD,
            colors = ButtonDefaults.buttonColors(containerColor = Tokens.Error, contentColor = Tokens.Text),
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Delete key set") }
        Text(
            if (set.state == SeedState.Ready) {
                "Deleting asks for your fingerprint or screen lock."
            } else {
                "This key set's keystore key no longer works, so the typed confirmation is all Bunker can ask for."
            },
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )
        ErrorText(vm.error)
    }
}
