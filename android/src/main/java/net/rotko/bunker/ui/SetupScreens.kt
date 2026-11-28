package net.rotko.bunker.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.R
import net.rotko.bunker.Screen
import net.rotko.bunker.WordPicker

/*
 * Recovery phrase words are never typed into a text field: Bunker's own
 * keyboard (WordKeyboard) picks them from the BIP39 list, so the system
 * keyboard, autofill and the clipboard never see them.
 */

@Composable
fun CreateWordsScreen(vm: AppViewModel) = CreateWordsContent(
    words = vm.newWords,
    shown = vm.newWordsShown,
    onBack = { vm.back() },
    onShow = { vm.showNewWords() },
    onHide = { vm.hideNewWords() },
    onWritten = { vm.startConfirm() },
)

/** The new phrase, from state only. [words] are secret: drawn only through [WordGrid]. */
@Composable
fun CreateWordsContent(
    words: List<String>,
    shown: Boolean,
    onBack: () -> Unit,
    onShow: () -> Unit,
    onHide: () -> Unit,
    onWritten: () -> Unit,
) {
    Page("Your recovery phrase", onBack = onBack) {
        AlertBox(
            "Write these ${words.size} words down",
            listOf(
                "On paper, in order. Never type them into a computer or take a photo.",
                "Anyone with these words can take your funds. If you lose them, nobody can recover them.",
            ),
        )
        Spacer(Modifier.height(16.dp))
        if (shown) {
            WordGrid(words)
            Spacer(Modifier.height(Dimens.S4))
            OutlinedButton(onClick = onHide, modifier = Modifier.fillMaxWidth()) { Text("Hide the words") }
        } else {
            // Hidden until asked for, and again whenever Bunker leaves the
            // screen (screen timeout, app switch).
            Plate {
                FieldLabel("${words.size} words")
                Spacer(Modifier.height(Dimens.S1))
                Text("The words are hidden", style = MaterialTheme.typography.titleLarge)
                Spacer(Modifier.height(Dimens.S2))
                Text("Make sure no one can see your screen.", color = Tokens.TextMuted)
                Spacer(Modifier.height(Dimens.S4))
                Button(onClick = onShow, modifier = Modifier.fillMaxWidth()) { Text("Show the words") }
            }
        }
        Spacer(Modifier.height(20.dp))
        Button(onClick = onWritten, modifier = Modifier.fillMaxWidth()) { Text("I wrote them down") }
    }
}

@Composable
fun CreateConfirmScreen(vm: AppViewModel, auth: Authenticator) = CreateConfirmContent(
    positions = vm.confirmPositions,
    picker = vm.wordPicker,
    busy = vm.busy,
    error = vm.error,
    onBack = { vm.back() },
    onStore = { vm.confirmAndStore(it, auth) },
)

/** The create-flow word check, from state only. [onStore] returns the positions that did not match. */
@Composable
fun CreateConfirmContent(
    positions: List<Int>,
    picker: WordPicker,
    busy: Boolean,
    error: String?,
    onBack: () -> Unit,
    onStore: (List<String>) -> List<Int>,
) {
    // Plain remember: picked words never go into saved instance state.
    val answers = remember(positions) { mutableStateListOf(*Array(positions.size) { "" }) }
    var slot by remember(positions) { mutableStateOf(0) }
    var wrong by remember(positions) { mutableStateOf<List<Int>>(emptyList()) }

    WordEntryPage(
        title = "Check your backup",
        onBack = onBack,
        intro = "Pick these words from your paper backup.",
        labels = positions.map { "#${it + 1}" },
        words = answers,
        selected = slot,
        onSelect = { slot = it },
        picker = picker,
        enabled = !busy,
        onWord = { word ->
            answers[slot] = word
            wrong = wrong - positions[slot]
            slot = nextEmpty(answers, slot)
        },
        header = {
            if (wrong.isNotEmpty()) {
                ErrorText("Does not match: " + wrong.joinToString(", ") { "word #${it + 1}" })
            }
            ErrorText(error)
        },
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(Dimens.S3)) {
            OutlinedButton(onClick = onBack, modifier = Modifier.weight(1f)) { Text("Show words") }
            Button(
                onClick = { wrong = onStore(answers.toList()) },
                enabled = !busy && answers.all { it.isNotEmpty() },
                modifier = Modifier.weight(1.4f),
            ) { Text("Check and store") }
        }
        StoreNote()
    }
}

/** One line under a store button. */
@Composable
internal fun StoreNote(text: String = "Storing asks for your fingerprint or screen lock.") {
    Text(text, color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(top = Dimens.S2))
}

/** The next empty slot after [from], wrapping; [from] itself when all are filled. */
private fun nextEmpty(words: List<String>, from: Int): Int {
    for (k in 1..words.size) {
        val i = (from + k) % words.size
        if (words[i].isEmpty()) return i
    }
    return from
}

@Composable
fun ImportScreen(vm: AppViewModel, auth: Authenticator) = ImportContent(
    picker = vm.wordPicker,
    busy = vm.busy,
    error = vm.error,
    onBack = { vm.back() },
    onImport = { vm.importPhrase(it, auth) },
)

/** Phrase entry with Bunker's keyboard, from state only. */
@Composable
fun ImportContent(picker: WordPicker, busy: Boolean, error: String?, onBack: () -> Unit, onImport: (String) -> Unit) {
    var length by remember { mutableStateOf(24) }
    // Plain remember: picked words never go into saved instance state.
    val words = remember(length) { mutableStateListOf(*Array(length) { "" }) }
    var slot by remember(length) { mutableStateOf(0) }

    WordEntryPage(
        title = "Import account",
        onBack = onBack,
        intro = "Bunker's keyboard only: the phone's keyboard and clipboard are not used.",
        labels = List(length) { "${it + 1}" },
        words = words,
        selected = slot,
        onSelect = { slot = it },
        picker = picker,
        enabled = !busy,
        onWord = { word ->
            words[slot] = word
            slot = nextEmpty(words, slot)
        },
        header = {
            Spacer(Modifier.height(Dimens.S2))
            Row(verticalAlignment = Alignment.CenterVertically) {
                FieldLabel("Words")
                Spacer(Modifier.width(Dimens.S3))
                Box(Modifier.weight(1f)) {
                    Segmented(
                        WordPicker.PHRASE_LENGTHS.map { "$it" },
                        WordPicker.PHRASE_LENGTHS.indexOf(length),
                        enabled = !busy,
                    ) { length = WordPicker.PHRASE_LENGTHS[it] }
                }
            }
            ErrorText(error)
        },
    ) {
        Button(
            onClick = { onImport(words.joinToString(" ")) },
            enabled = !busy && words.all { it.isNotEmpty() },
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Import and store") }
        StoreNote()
    }
}

@Composable
fun SetupDoneScreen(vm: AppViewModel) {
    val address = vm.account?.addresses?.firstOrNull()
    Page(null, onBack = null, header = { PageHeader("Key set ready", vm.selected?.name ?: "Key set") }) {
        IllustratedLine(
            R.drawable.bunker_keys_bunkered,
            "A key inside the bunker",
            "Your keys stay bunkered.",
            "\u201c${vm.selected?.name ?: "Key set"}\u201d is stored encrypted on this phone.",
        )
        if (address != null) {
            Spacer(Modifier.height(16.dp))
            Kicker("Account 0")
            QrFrame { QrCode(address) }
            Spacer(Modifier.height(Dimens.S3))
            AddressText(address)
        }
        Spacer(Modifier.height(20.dp))
        Button(onClick = { vm.navigate(Screen.KeySets) }, modifier = Modifier.fillMaxWidth()) { Text("Done") }
    }
}
