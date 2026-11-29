package net.rotko.bunker.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextFieldDefaults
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
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.KeySet
import net.rotko.bunker.LogView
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
    log = vm.log,
    onLog = { vm.navigate(Screen.Log) },
    logError = vm.logError,
)

/** The key set list, from state only (screenshot tests draw it with fake key sets). */
@Composable
fun KeySetsContent(
    keySets: List<KeySet>,
    storageProblem: String?,
    error: String?,
    onAdd: () -> Unit,
    onOpen: (Int) -> Unit,
    log: LogView = LogView.EMPTY,
    onLog: () -> Unit = {},
    logError: String? = null,
) {
    val airGap = LocalAirGapStatus.current
    Page(
        title = null,
        onBack = null,
        actions = { IconButton(BunkerIcons.Add, "Add key set", onAdd, tint = Tokens.Yellow) },
        header = {
            if (keySets.isEmpty()) {
                EmptyHero()
            } else {
                PageHeader(
                    kicker = "Key sets",
                    title = if (keySets.size == 1) "1 wallet on this phone" else "${keySets.size} wallets on this phone",
                )
            }
        },
    ) {
        storageProblem?.let {
            AlertBox("Storage problem", listOf(it))
            Spacer(Modifier.height(Dimens.S4))
        }
        // What happened before now: exposures the log holds that nobody has acknowledged.
        ExposureNotice(log, onLog, logError)
        // The top bar says Sealed/Exposed; when exposed, say what is on.
        if (!airGap.isAirGapped) {
            AirGapBanner(airGap, keysStored = keySets.isNotEmpty())
            Spacer(Modifier.height(Dimens.S4))
        }
        if (keySets.isEmpty()) {
            EmptyKeySets(error, onAdd)
            return@Page
        }
        keySets.forEach { set -> KeySetRow(set) { onOpen(set.id) } }
        Spacer(Modifier.height(Dimens.S6))
        OutlinedButton(onClick = onAdd, modifier = Modifier.fillMaxWidth()) { Text("Add key set") }
        ErrorText(error)
        Spacer(Modifier.height(Dimens.S4))
        Text(
            "When you scan a request, Bunker signs with the key set whose fingerprint the request names.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodyMedium,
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
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                Spacer(Modifier.width(Dimens.S2))
                when {
                    set.state == SeedState.Invalidated -> Chip("Locked out", ChipTone.Danger)
                    account == null -> Chip(kindLabel(null), ChipTone.Caution)
                    else -> Chip(kindLabel(account.wallet), ChipTone.Outline)
                }
            }
            Spacer(Modifier.height(Dimens.S1))
            if (account != null) {
                Text(account.fingerprint, color = Tokens.Yellow, style = MonoStyles.Small)
                Spacer(Modifier.height(2.dp))
                AddressText(account.addresses.first(), style = MonoStyles.Small)
            } else {
                Text("Addresses not loaded. Open to unlock.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

@Composable
private fun EmptyKeySets(error: String?, onAdd: () -> Unit) {
    Button(onClick = onAdd, modifier = Modifier.fillMaxWidth()) { Text("Add key set") }
    ErrorText(error)
    Spacer(Modifier.height(Dimens.S10))
    Illustration(R.drawable.bunker_keys_bunkered, "A key inside the bunker", height = 136.dp)
}

/** The empty list's header: the site's hero in small, a stencil line on concrete. */
@Composable
private fun EmptyHero() {
    Column(Modifier.fillMaxWidth().concrete()) {
        Column(Modifier.fillMaxWidth().padding(horizontal = Dimens.Gutter, vertical = Dimens.S8)) {
            Kicker("Key sets")
            Text(
                "YOUR KEYS STAY\nBUNKERED.",
                style = MaterialTheme.typography.displayMedium,
                color = Tokens.Yellow,
                modifier = Modifier.semantics { heading() },
            )
            Spacer(Modifier.height(Dimens.S5))
            Text(
                "The recovery phrase never leaves this phone.",
                style = MaterialTheme.typography.titleMedium,
            )
            Spacer(Modifier.height(Dimens.S2))
            Text(
                "No key set yet. Create a new wallet, or import one from a recovery phrase, SLIP-39 shares or a " +
                    "Banana Split backup.",
                style = MaterialTheme.typography.bodyLarge,
                color = Tokens.TextMuted,
            )
        }
        Rule()
    }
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

    Page(
        "Key set",
        onBack = onBack,
        header = {
            PageHeader(
                kicker = "Key set",
                title = set.name,
                lead = account?.let { "Fingerprint ${it.fingerprint}" },
                trailing = {
                    if (set.state == SeedState.Invalidated) {
                        Chip("Locked out", ChipTone.Danger)
                    } else {
                        Chip(kindLabel(account?.wallet), if (account == null) ChipTone.Caution else ChipTone.Outline)
                    }
                },
            )
        },
    ) {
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
                Callout(
                    "Addresses not loaded",
                    listOf("Unlock once to derive the addresses and pairing code."),
                    CalloutTone.Caution,
                )
                Spacer(Modifier.height(Dimens.S4))
                Button(onClick = { onUnlock(set.id) }, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
                    Text("Unlock")
                }
            }
        }

        if (account != null) {
            Button(onClick = onPair, modifier = Modifier.fillMaxWidth()) {
                Text("Connect a wallet or website")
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
        if (wallet != null || keyStorage != null) Hairline(Modifier.padding(top = Dimens.S2))
        if (set.state == SeedState.Ready && wallet != null) {
            if (wallet.kind == WalletProfile.Kind.SLIP39) {
                Text(
                    "The SLIP-39 shares were shown once, when this key set was created. Bunker does not store them " +
                        "and cannot show them again. This wallet has no 24-word phrase.",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(vertical = Dimens.S3),
                )
                Hairline()
            } else {
                ListRow(onClick = onReveal) {
                    Text("Show recovery phrase", style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
                }
            }
            ListRow(onClick = onCheckBackup) {
                Text("Check my backup", style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
            }
        }

        SectionHeader("Manage")
        if (renaming) {
            RenameField(set, onRename) { renaming = false }
        } else {
            ListRow(onClick = { renaming = true }) {
                Text("Rename", style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
                Text(set.name, color = Tokens.TextMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        ListRow(onClick = onDelete) {
            Text("Delete key set", color = Tokens.Danger, style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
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
                Modifier
                    .fillMaxWidth()
                    .clickable(onClickLabel = if (open == i) "Hide QR code" else "Show QR code") { open = if (open == i) -1 else i }
                    .padding(vertical = Dimens.RowVertical),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Account #$i", style = MaterialTheme.typography.titleSmall)
                        Spacer(Modifier.width(Dimens.S2))
                        Text("m/44'/60'/0'/0/$i", color = Tokens.TextMuted, style = MonoStyles.Small)
                    }
                    Spacer(Modifier.height(Dimens.S1))
                    AddressText(address, style = MonoStyles.Medium)
                }
                Spacer(Modifier.width(Dimens.S2))
                Box(
                    Modifier.heightIn(min = Dimens.Touch).widthIn(min = Dimens.Touch),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(if (open == i) "HIDE" else "QR", color = Tokens.Yellow, style = MaterialTheme.typography.labelMedium)
                }
            }
            if (open == i) {
                QrFrame(Modifier.padding(bottom = Dimens.RowVertical)) { QrCode(address) }
            }
            Hairline()
        }
    }
}

@Composable
private fun RenameField(set: KeySet, onRename: (Int, String) -> Boolean, done: () -> Unit) {
    var name by remember(set.id) { mutableStateOf(set.name) }
    Column(Modifier.padding(vertical = Dimens.S3)) {
        NameField(name) { if (it.length <= KeySetName.MAX_LENGTH) name = it }
        Spacer(Modifier.height(Dimens.S3))
        Row(horizontalArrangement = Arrangement.spacedBy(Dimens.S3)) {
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

/** A text field for non-secret text (names, confirmation words): square, yellow when focused. */
@Composable
fun NameField(
    value: String,
    label: String? = "Name",
    capitalization: KeyboardCapitalization = KeyboardCapitalization.Sentences,
    onValueChange: (String) -> Unit,
) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = true,
        label = label?.let { { Text(it) } },
        textStyle = MaterialTheme.typography.bodyLarge,
        keyboardOptions = KeyboardOptions(capitalization = capitalization, autoCorrectEnabled = false),
        colors = OutlinedTextFieldDefaults.colors(
            focusedBorderColor = Tokens.Yellow,
            unfocusedBorderColor = Tokens.TextMuted,
            focusedLabelColor = Tokens.Yellow,
            unfocusedLabelColor = Tokens.TextMuted,
            cursorColor = Tokens.Yellow,
            focusedContainerColor = Tokens.Ink,
            unfocusedContainerColor = Tokens.Ink,
        ),
        modifier = Modifier.fillMaxWidth(),
    )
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
    Page(
        "Add key set",
        onBack = onBack,
        header = {
            PageHeader(
                "New key set",
                "Name it, then create or import",
                "Each key set is one wallet with its own name, its own encrypted storage and its own keystore key.",
            )
        },
    ) {
        NameField(name) { if (it.length <= KeySetName.MAX_LENGTH) name = it }
        SectionHeader("New wallet")
        ListRow(onClick = { onChoose(name, true) }) {
            Column(Modifier.weight(1f)) {
                Text("Create", style = MaterialTheme.typography.titleMedium)
                Text("A 24-word recovery phrase, or SLIP-39 shares.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium)
            }
        }
        SectionHeader("Existing wallet")
        ListRow(onClick = { onChoose(name, false) }) {
            Column(Modifier.weight(1f)) {
                Text("Import", style = MaterialTheme.typography.titleMedium)
                Text(
                    "A recovery phrase, SLIP-39 shares or a Banana Split backup.",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodyMedium,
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
    DeleteKeySetContent(set, vm.busy, vm.error, onBack = { vm.back() }, onDelete = { vm.deleteKeySet(set.id, auth) })
}

/** Delete one key set, from state only. */
@Composable
fun DeleteKeySetContent(set: KeySet, busy: Boolean, error: String?, onBack: () -> Unit, onDelete: () -> Unit) {
    var typed by remember(set.id) { mutableStateOf("") }
    Page("Delete key set", onBack = onBack, header = { HazardStripe(color = Tokens.Danger) }) {
        Illustration(R.drawable.bunker_wipe, "The bunker door blown open", height = 96.dp)
        Spacer(Modifier.height(Dimens.S4))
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
        NameField(typed, label = null, capitalization = KeyboardCapitalization.Characters) { typed = it }
        Spacer(Modifier.height(16.dp))
        DangerButton(
            onClick = onDelete,
            enabled = !busy && typed.trim() == DELETE_WORD,
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Delete key set") }
        Spacer(Modifier.height(Dimens.S3))
        Text(
            if (set.state == SeedState.Ready) {
                "Deleting asks for your fingerprint or screen lock."
            } else {
                "This key set's keystore key no longer works, so the typed confirmation is all Bunker can ask for."
            },
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodyMedium,
        )
        ErrorText(error)
    }
}
