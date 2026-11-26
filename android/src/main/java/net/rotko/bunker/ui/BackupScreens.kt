package net.rotko.bunker.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.RestoreSource
import net.rotko.bunker.Screen
import net.rotko.bunker.WalletProfile
import net.rotko.bunker.WordCheck
import uniffi.bunker_core.BananaRestore
import uniffi.bunker_core.BunkerException

/*
 * Split backups: creating a SLIP-39 wallet, restoring from SLIP-39 shares or
 * from a Banana Split QR set, and "Check my backup". Words go through
 * Bunker's own keyboards (WordKeyboard, PassphraseKeyboard): no text field,
 * so the system keyboard, autofill and the clipboard never see them.
 */

/** SLIP-39 share lengths offered on entry: 128-bit and 256-bit backups (Bunker creates 33). */
private val SHARE_LENGTHS = listOf(20, 33)

// ---- create -------------------------------------------------------------------------

@Composable
fun CreateChoiceScreen(vm: AppViewModel) {
    Page("Create account", onBack = { vm.back() }) {
        Card {
            Text("24-word recovery phrase", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(6.dp))
            Text(
                "One list of words, written down once. Works with almost every wallet.",
                color = Tokens.TextMuted,
            )
            Spacer(Modifier.height(12.dp))
            Button(onClick = { vm.startCreate() }, modifier = Modifier.fillMaxWidth()) { Text("Create 24 words") }
        }
        Spacer(Modifier.height(12.dp))
        Card {
            Text("Split into shares (SLIP-39)", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(6.dp))
            Text(
                "Several word lists kept in different places; a set number of them restores the wallet, " +
                    "fewer reveal nothing.",
                color = Tokens.TextMuted,
            )
            Spacer(Modifier.height(12.dp))
            OutlinedButton(onClick = { vm.navigate(Screen.Slip39Setup) }, modifier = Modifier.fillMaxWidth()) {
                Text("Split into shares")
            }
        }
        ErrorText(vm.error)
    }
}

@Composable
fun Slip39SetupScreen(vm: AppViewModel) {
    var threshold by remember { mutableStateOf(2) }
    var count by remember { mutableStateOf(3) }
    var usePassphrase by remember { mutableStateOf(false) }
    // Plain remember: the passphrase never goes into saved instance state.
    var first by remember { mutableStateOf("") }
    var second by remember { mutableStateOf("") }
    var typingSecond by remember { mutableStateOf(false) }
    val passphrase = if (usePassphrase) first else ""
    val passphraseOk = !usePassphrase || (first.isNotEmpty() && first == second)

    Page("Split into shares", onBack = { vm.back() }) {
        AlertBox(
            "Before you choose SLIP-39",
            listOf(
                "A SLIP-39 wallet has no 24-word recovery phrase. It can be restored in Bunker, or in a Trezor " +
                    "or Keystone hardware wallet; most phone and browser wallets cannot restore it.",
                "An existing 24-word wallet cannot be converted. Using SLIP-39 means a new wallet with new " +
                    "addresses, and moving your funds to it.",
                "Each share is shown once. Bunker does not keep the shares and cannot show them again.",
            ),
        )
        Spacer(Modifier.height(16.dp))
        Text("How many shares?", fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(2 to 3, 3 to 5).forEach { (t, n) ->
                val selected = threshold == t && count == n
                val label = "$t of $n"
                if (selected) {
                    Button(onClick = {}, modifier = Modifier.weight(1f)) { Text(label) }
                } else {
                    OutlinedButton(onClick = { threshold = t; count = n }, modifier = Modifier.weight(1f)) { Text(label) }
                }
            }
        }
        Spacer(Modifier.height(8.dp))
        Stepper("Shares in total", count, 2..16) {
            count = it
            threshold = threshold.coerceAtMost(it)
        }
        Stepper("Shares needed to restore", threshold, 2..count) { threshold = it }
        Text(
            "Any $threshold of the $count shares restore the wallet. Keep them in $count different places; " +
                "anyone who gets $threshold of them can take your funds.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )

        Spacer(Modifier.height(16.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Passphrase (optional)", fontWeight = FontWeight.SemiBold)
                Text("Needed, with the shares, to restore.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
            }
            Switch(checked = usePassphrase, onCheckedChange = {
                usePassphrase = it
                first = ""
                second = ""
                typingSecond = false
            })
        }
        if (usePassphrase) {
            Spacer(Modifier.height(8.dp))
            AlertBox(
                "A passphrase you forget cannot be recovered",
                listOf(
                    "Without it the shares restore nothing of value: every passphrase gives a wallet, a wrong " +
                        "one gives an empty wallet with other addresses, and no error.",
                    "Write it down separately from the shares. Letters, digits, space and punctuation only.",
                ),
            )
            Spacer(Modifier.height(12.dp))
            Text(if (typingSecond) "Type it again" else "Passphrase", fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(6.dp))
            if (!typingSecond) {
                PassphraseKeyboard(first, enabled = !vm.busy) { first = it }
                Spacer(Modifier.height(8.dp))
                OutlinedButton(onClick = { typingSecond = true }, enabled = first.isNotEmpty(), modifier = Modifier.fillMaxWidth()) {
                    Text("Next: type it again")
                }
            } else {
                PassphraseKeyboard(second, enabled = !vm.busy) { second = it }
                if (second.isNotEmpty() && second.length >= first.length && second != first) {
                    ErrorText("The two passphrases differ.")
                }
                Spacer(Modifier.height(8.dp))
                OutlinedButton(onClick = { typingSecond = false; second = "" }, modifier = Modifier.fillMaxWidth()) {
                    Text("Change the passphrase")
                }
            }
        }

        Spacer(Modifier.height(20.dp))
        Button(
            onClick = { vm.startSlip39(threshold, count, passphrase) },
            enabled = !vm.busy && passphraseOk,
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Create $count shares") }
        if (vm.busy) {
            Spacer(Modifier.height(8.dp))
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        }
        ErrorText(vm.error)
    }
}

@Composable
private fun Stepper(label: String, value: Int, range: IntRange, onChange: (Int) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
        Text(label, modifier = Modifier.weight(1f))
        OutlinedButton(onClick = { onChange(value - 1) }, enabled = value > range.first) { Text("-") }
        Text("$value", fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, modifier = Modifier.width(40.dp))
        OutlinedButton(onClick = { onChange(value + 1) }, enabled = value < range.last) { Text("+") }
    }
}

@Composable
fun Slip39SharesScreen(vm: AppViewModel) {
    val shares = vm.newShares
    val i = vm.shareIndex
    if (shares.isEmpty()) return
    val n = shares.size
    Page("Share ${i + 1} of $n", onBack = { vm.back() }) {
        AlertBox(
            "Share ${i + 1} of $n: any ${vm.newSlip39Threshold} restore the wallet",
            listOf(
                "Write these ${shares[i].size} words on a card marked \"Share ${i + 1}\", in order. Never type " +
                    "them into a computer or take a photo.",
                "This is the only time this share is shown.",
            ),
        )
        Spacer(Modifier.height(16.dp))
        if (vm.newWordsShown) {
            WordGrid(shares[i])
            Spacer(Modifier.height(8.dp))
            OutlinedButton(onClick = { vm.hideNewWords() }, modifier = Modifier.fillMaxWidth()) { Text("Hide the words") }
        } else {
            Card {
                Text("The words are hidden", style = MaterialTheme.typography.titleMedium)
                Spacer(Modifier.height(8.dp))
                Text("Make sure no one can see your screen.", color = Tokens.TextMuted)
                Spacer(Modifier.height(12.dp))
                Button(onClick = { vm.showNewWords() }, modifier = Modifier.fillMaxWidth()) { Text("Show share ${i + 1}") }
            }
        }
        Spacer(Modifier.height(20.dp))
        Button(onClick = { vm.nextShare() }, modifier = Modifier.fillMaxWidth()) {
            Text(if (i < n - 1) "I wrote share ${i + 1} down: next share" else "I wrote all $n shares down")
        }
        if (i > 0) {
            Spacer(Modifier.height(8.dp))
            OutlinedButton(onClick = { vm.back() }, modifier = Modifier.fillMaxWidth()) { Text("Previous share") }
        }
    }
}

@Composable
fun Slip39ConfirmScreen(vm: AppViewModel, auth: Authenticator) {
    val checks = vm.shareChecks
    // Plain remember: picked words never go into saved instance state.
    val answers = remember(checks) { mutableStateListOf(*Array(checks.size) { "" }) }
    var slot by remember(checks) { mutableStateOf(0) }
    var wrong by remember(checks) { mutableStateOf<List<WordCheck.ShareWord>>(emptyList()) }
    val shareNumbers = checks.map { it.share + 1 }.distinct()

    Page("Check your shares", onBack = { vm.back() }) {
        Text(
            "Pick these words from your written shares (${shareNumbers.joinToString(", ") { "share $it" }}). " +
                "Each box is share:word, so 2:7 is word 7 of share 2.",
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(16.dp))
        WordSlots(checks.map { "${it.share + 1}:${it.position + 1}" }, answers, slot) { slot = it }
        if (wrong.isNotEmpty()) {
            ErrorText("Does not match: " + wrong.joinToString(", ") { "word ${it.position + 1} of share ${it.share + 1}" })
        }
        Spacer(Modifier.height(12.dp))
        WordKeyboard(vm.slip39Picker, enabled = !vm.busy) { word ->
            answers[slot] = word
            wrong = wrong - checks[slot]
            slot = nextEmptySlot(answers, slot)
        }
        Spacer(Modifier.height(12.dp))
        Button(
            onClick = { wrong = vm.confirmSharesAndStore(answers.toList(), auth) },
            enabled = !vm.busy && answers.all { it.isNotEmpty() },
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Check and store") }
        Text(
            "Storing asks for your fingerprint or screen lock. The wallet is encrypted with a key held in the " +
                "phone's secure hardware; the shares are not stored.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )
        ErrorText(vm.error)
        Spacer(Modifier.height(8.dp))
        OutlinedButton(onClick = { vm.back() }, modifier = Modifier.fillMaxWidth()) { Text("Show the shares again") }
    }
}

/** The next empty slot after [from], wrapping; [from] itself when all are filled. */
private fun nextEmptySlot(words: List<String>, from: Int): Int {
    for (k in 1..words.size) {
        val i = (from + k) % words.size
        if (words[i].isEmpty()) return i
    }
    return from
}

// ---- import -------------------------------------------------------------------------

@Composable
fun ImportChoiceScreen(vm: AppViewModel) {
    Page("Import account", onBack = { vm.back() }) {
        ChoiceCard("Recovery phrase", "12 to 24 words (BIP39).", "Enter recovery phrase") { vm.navigate(Screen.Import) }
        Spacer(Modifier.height(12.dp))
        ChoiceCard(
            "SLIP-39 shares",
            "Shares made by Bunker, Trezor or Keystone (20 or 33 words each).",
            "Enter shares",
        ) { vm.startSlip39Restore() }
        Spacer(Modifier.height(12.dp))
        ChoiceCard(
            "Restore from Banana Split",
            "Printed QR codes made with Banana Split; Bunker scans them and asks for the passphrase.",
            "Scan Banana Split",
        ) { vm.startBananaRestore() }
        ErrorText(vm.error)
    }
}

@Composable
private fun ChoiceCard(title: String, body: String, action: String, onClick: () -> Unit) {
    Card {
        Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.height(6.dp))
        Text(body, color = Tokens.TextMuted)
        Spacer(Modifier.height(12.dp))
        OutlinedButton(onClick = onClick, modifier = Modifier.fillMaxWidth()) { Text(action) }
    }
}

/**
 * Typing SLIP-39 shares one at a time: each is checked by the core (word
 * list, checksum, fit with the others) when added, and progress is shown
 * per backup.
 */
@Composable
private fun ColumnScope.ShareEntry(vm: AppViewModel) {
    var length by remember { mutableStateOf(33) }
    // Plain remember: share words never go into saved instance state.
    val words = remember(length) { mutableStateListOf(*Array(length) { "" }) }
    var slot by remember(length) { mutableStateOf(0) }
    val progress = vm.slip39Progress

    progress?.sets?.forEach { set ->
        Card {
            // The prefix is the first words of every share in the set.
            SecretContent(description = "Shares of one backup, $SECRET_DESCRIPTION_LC") {
                Text("Shares starting \"${set.prefix}\"", fontWeight = FontWeight.SemiBold)
            }
            Text(set.summary, color = if (set.complete) Tokens.Ok else Tokens.TextMuted)
        }
        Spacer(Modifier.height(8.dp))
    }
    if (progress?.complete == true) return

    val entered = progress?.sharesEntered?.toInt() ?: 0
    Text("Share ${entered + 1}", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
    Spacer(Modifier.height(8.dp))
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        SHARE_LENGTHS.forEach { n ->
            if (n == length) {
                Button(onClick = {}, modifier = Modifier.weight(1f)) { Text("$n words") }
            } else {
                OutlinedButton(onClick = { length = n }, enabled = !vm.busy, modifier = Modifier.weight(1f)) { Text("$n words") }
            }
        }
    }
    Spacer(Modifier.height(12.dp))
    WordSlots(List(length) { "${it + 1}." }, words, slot) { slot = it }
    Spacer(Modifier.height(12.dp))
    Text("Word ${slot + 1}", fontWeight = FontWeight.SemiBold)
    Spacer(Modifier.height(6.dp))
    WordKeyboard(vm.slip39Picker, enabled = !vm.busy) { word ->
        words[slot] = word
        slot = nextEmptySlot(words, slot)
    }
    Spacer(Modifier.height(12.dp))
    Button(
        onClick = {
            if (vm.addSlip39Share(words.toList())) {
                for (k in words.indices) words[k] = ""
                slot = 0
            }
        },
        enabled = !vm.busy && words.all { it.isNotEmpty() },
        modifier = Modifier.fillMaxWidth(),
    ) { Text("Add share") }
    ErrorText(vm.error)
}

@Composable
fun Slip39RestoreScreen(vm: AppViewModel) {
    var passphrase by remember { mutableStateOf("") }
    Page("Restore from SLIP-39 shares", onBack = { vm.back() }) {
        Text(
            "Enter one share at a time with Bunker's keyboard. Each share is checked as you add it.",
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(12.dp))
        ShareEntry(vm)
        if (vm.slip39Progress?.complete == true) {
            Spacer(Modifier.height(8.dp))
            PassphraseStep(vm, passphrase, { passphrase = it }, "Recover") { vm.recoverSlip39(passphrase) }
            ErrorText(vm.error)
        }
        if ((vm.slip39Progress?.sharesEntered ?: 0u) > 0u) {
            Spacer(Modifier.height(12.dp))
            OutlinedButton(onClick = { passphrase = ""; vm.resetSlip39Restore() }, modifier = Modifier.fillMaxWidth()) {
                Text("Start over")
            }
        }
    }
}

@Composable
private fun PassphraseStep(vm: AppViewModel, value: String, onChange: (String) -> Unit, action: String, onGo: () -> Unit) {
    Text("Passphrase", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
    Text(
        "Leave it empty if the backup has none. Any passphrase gives a wallet: check the address on the next screen.",
        color = Tokens.TextMuted,
        style = MaterialTheme.typography.bodySmall,
    )
    Spacer(Modifier.height(8.dp))
    PassphraseKeyboard(value, enabled = !vm.busy, onChange = onChange)
    Spacer(Modifier.height(12.dp))
    Button(onClick = onGo, enabled = !vm.busy, modifier = Modifier.fillMaxWidth()) { Text(action) }
    if (vm.busy) {
        Spacer(Modifier.height(8.dp))
        LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
    }
}

@Composable
fun BananaRestoreScreen(vm: AppViewModel) {
    val restore = vm.bananaRestore ?: return
    var passphrase by remember { mutableStateOf("") }
    val progress = vm.bananaProgress
    Page("Restore from Banana Split", onBack = { vm.back() }) {
        Text(
            "Banana Split prints a recovery phrase as several QR codes plus a passphrase. Scan enough of the " +
                "codes, then type the passphrase written on them.",
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(8.dp))
        Text(
            "To make a Banana Split backup, use bs.parity.io, ideally on a computer that is offline while you " +
                "use it: the phrase is typed into that page.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )
        Spacer(Modifier.height(12.dp))
        if (progress != null) {
            Card {
                Text("\"${progress.title}\"", fontWeight = FontWeight.SemiBold)
                Text(
                    "${progress.have} of ${progress.need} shares scanned",
                    color = if (progress.complete) Tokens.Ok else Tokens.TextMuted,
                )
            }
            Spacer(Modifier.height(12.dp))
        }
        if (progress?.complete == true) {
            PassphraseStep(vm, passphrase, { passphrase = it }, "Recover") { vm.recoverBanana(passphrase) }
            ErrorText(vm.error)
        } else {
            key(vm.bananaGeneration) { BananaScanner(vm, restore) }
        }
        if (progress != null) {
            Spacer(Modifier.height(12.dp))
            OutlinedButton(onClick = { passphrase = ""; vm.resetBananaRestore() }, modifier = Modifier.fillMaxWidth()) {
                Text("Start over")
            }
        }
    }
}

/**
 * Camera for Banana Split shares. Every decoded text goes to the core's
 * [BananaRestore] on the camera thread; anything that is not a share of the
 * backup being restored is refused there and shown here, and scanning goes on.
 */
@Composable
private fun BananaScanner(vm: AppViewModel, restore: BananaRestore) {
    val context = LocalContext.current
    var granted by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted = it }
    LaunchedEffect(Unit) { if (!granted) launcher.launch(Manifest.permission.CAMERA) }
    if (!granted) {
        Text("Bunker needs the camera to read the QR codes.", color = Tokens.TextMuted)
        Spacer(Modifier.height(12.dp))
        Button(onClick = { launcher.launch(Manifest.permission.CAMERA) }, modifier = Modifier.fillMaxWidth()) {
            Text("Allow camera")
        }
        return
    }
    val main = remember { ContextCompat.getMainExecutor(context) }
    var refusal by remember { mutableStateOf<String?>(null) }
    val lock = remember { Any() }
    var last by remember { mutableStateOf<String?>(null) }
    QrScanner(
        onText = { text ->
            // Camera thread. The same code is read many times a second: skip repeats.
            val fresh = synchronized(lock) { (text != last).also { last = text } }
            if (!fresh) return@QrScanner
            val outcome: () -> Unit = try {
                val p = restore.addQr(text)
                ({ refusal = null; vm.onBananaProgress(p) })
            } catch (e: BunkerException) {
                val m = e.message ?: "This QR code is not a Banana Split share."
                ({ refusal = m })
            } catch (_: IllegalStateException) {
                // The collector was closed (screen left); drop the frame.
                ({})
            }
            main.execute { if (vm.bananaRestore === restore) outcome() }
        },
        modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(12.dp)),
    )
    Spacer(Modifier.height(12.dp))
    val r = refusal
    if (r != null) AlertBox("Cannot use this code", listOf(r)) else Text("Looking for a Banana Split code...", color = Tokens.TextMuted)
}

@Composable
fun RestoreConfirmScreen(vm: AppViewModel, auth: Authenticator) {
    val w = vm.recovered ?: return
    Page("Is this your wallet?", onBack = { vm.back() }) {
        Text(
            "Compare the first address with the one you know for this wallet (account 0). A wrong passphrase " +
                "gives a different wallet with other addresses, without an error.",
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(16.dp))
        Card {
            Text("Account 0", fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(8.dp))
            Mono(w.firstAddress)
            Spacer(Modifier.height(8.dp))
            Text("Wallet fingerprint ${w.fingerprint}", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
            Text(w.info.backup, color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
        }
        Spacer(Modifier.height(20.dp))
        Button(onClick = { vm.storeRecovered(auth) }, enabled = !vm.busy, modifier = Modifier.fillMaxWidth()) {
            Text("This is my wallet: store it")
        }
        Text("Storing asks for your fingerprint or screen lock.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
        Spacer(Modifier.height(8.dp))
        OutlinedButton(onClick = { vm.back() }, modifier = Modifier.fillMaxWidth()) {
            Text(if (vm.restoreSource == RestoreSource.Banana) "No: back to Banana Split" else "No: back to the shares")
        }
        ErrorText(vm.error)
    }
}

// ---- check my backup ------------------------------------------------------------------

@Composable
fun CheckBackupScreen(vm: AppViewModel, auth: Authenticator) {
    val wallet = vm.account?.wallet ?: return
    Page("Check my backup", onBack = { vm.back() }) {
        when (wallet.kind) {
            WalletProfile.Kind.BIP39 -> CheckWords(vm, auth)
            WalletProfile.Kind.SLIP39 -> CheckShares(vm, auth)
        }
        vm.checkResult?.let { r ->
            Spacer(Modifier.height(12.dp))
            if (r.ok) {
                Card { Text(r.message, color = Tokens.Ok, fontWeight = FontWeight.SemiBold) }
            } else {
                AlertBox("Backup does not match", listOf(r.message))
            }
        }
        // While shares are typed, ShareEntry shows the errors itself.
        if (wallet.kind == WalletProfile.Kind.BIP39 || vm.slip39Progress?.complete == true) ErrorText(vm.error)
    }
}

@Composable
private fun ColumnScope.CheckWords(vm: AppViewModel, auth: Authenticator) {
    val positions = vm.checkPositions
    val answers = remember(positions) { mutableStateListOf(*Array(positions.size) { "" }) }
    var slot by remember(positions) { mutableStateOf(0) }
    Text("Pick these words from your written recovery phrase.", color = Tokens.TextMuted)
    Spacer(Modifier.height(16.dp))
    WordSlots(positions.map { "#${it + 1}" }, answers, slot) { slot = it }
    Spacer(Modifier.height(12.dp))
    WordKeyboard(vm.wordPicker, enabled = !vm.busy) { word ->
        answers[slot] = word
        slot = nextEmptySlot(answers, slot)
    }
    Spacer(Modifier.height(12.dp))
    Button(
        onClick = { vm.checkWords(answers.toList(), auth) },
        enabled = !vm.busy && answers.all { it.isNotEmpty() },
        modifier = Modifier.fillMaxWidth(),
    ) { Text("Check") }
    Text("Checking asks for your fingerprint or screen lock.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
}

@Composable
private fun ColumnScope.CheckShares(vm: AppViewModel, auth: Authenticator) {
    var passphrase by remember { mutableStateOf("") }
    Text(
        "Enter as many of your shares as a restore needs, then the passphrase (empty if none). Bunker combines " +
            "them and compares the result with the stored wallet.",
        color = Tokens.TextMuted,
    )
    Spacer(Modifier.height(12.dp))
    ShareEntry(vm)
    if (vm.slip39Progress?.complete == true) {
        Spacer(Modifier.height(8.dp))
        PassphraseStep(vm, passphrase, { passphrase = it }, "Check") { vm.checkShares(passphrase, auth) }
    }
}
