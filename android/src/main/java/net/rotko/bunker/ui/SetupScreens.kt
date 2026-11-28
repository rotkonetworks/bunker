package net.rotko.bunker.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
            Spacer(Modifier.height(8.dp))
            OutlinedButton(onClick = onHide, modifier = Modifier.fillMaxWidth()) { Text("Hide the words") }
        } else {
            // Hidden until asked for, and again whenever Bunker leaves the
            // screen (screen timeout, app switch).
            Card {
                Text("The words are hidden", style = MaterialTheme.typography.titleMedium)
                Spacer(Modifier.height(8.dp))
                Text("Make sure no one can see your screen.", color = Tokens.TextMuted)
                Spacer(Modifier.height(12.dp))
                Button(onClick = onShow, modifier = Modifier.fillMaxWidth()) { Text("Show the words") }
            }
        }
        Spacer(Modifier.height(20.dp))
        Button(onClick = onWritten, modifier = Modifier.fillMaxWidth()) { Text("I wrote them down") }
    }
}

@Composable
fun CreateConfirmScreen(vm: AppViewModel, auth: Authenticator) {
    val positions = vm.confirmPositions
    // Plain remember: picked words never go into saved instance state.
    val answers = remember(positions) { mutableStateListOf(*Array(positions.size) { "" }) }
    var slot by remember(positions) { mutableStateOf(0) }
    var wrong by remember(positions) { mutableStateOf<List<Int>>(emptyList()) }

    Page("Check your backup", onBack = { vm.back() }) {
        Text("Pick these words from your paper backup.", color = Tokens.TextMuted)
        Spacer(Modifier.height(16.dp))
        WordSlots(positions.map { "#${it + 1}" }, answers, slot) { slot = it }
        if (wrong.isNotEmpty()) {
            ErrorText("Does not match: " + wrong.joinToString(", ") { "word #${it + 1}" })
        }
        Spacer(Modifier.height(12.dp))
        WordKeyboard(vm.wordPicker, enabled = !vm.busy) { word ->
            answers[slot] = word
            wrong = wrong - positions[slot]
            slot = nextEmpty(answers, slot)
        }
        Spacer(Modifier.height(12.dp))
        Button(
            onClick = { wrong = vm.confirmAndStore(answers.toList(), auth) },
            enabled = !vm.busy && answers.all { it.isNotEmpty() },
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Check and store") }
        Text(
            "Storing asks for your fingerprint or screen lock. The phrase is encrypted with a key held in the phone's secure hardware.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )
        ErrorText(vm.error)
        Spacer(Modifier.height(8.dp))
        OutlinedButton(onClick = { vm.back() }, modifier = Modifier.fillMaxWidth()) { Text("Show the words again") }
    }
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

    Page("Import account", onBack = onBack) {
        Text(
            "Pick each word of your recovery phrase with Bunker's keyboard below. " +
                "The phone's keyboard and clipboard are not used.",
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            WordPicker.PHRASE_LENGTHS.forEach { n ->
                if (n == length) {
                    Button(onClick = {}, modifier = Modifier.weight(1f)) { Text("$n") }
                } else {
                    OutlinedButton(onClick = { length = n }, enabled = !busy, modifier = Modifier.weight(1f)) { Text("$n") }
                }
            }
        }
        Text("words", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
        Spacer(Modifier.height(12.dp))
        WordSlots(List(length) { "${it + 1}." }, words, slot) { slot = it }
        Spacer(Modifier.height(12.dp))
        Text("Word ${slot + 1}", fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.height(6.dp))
        WordKeyboard(picker, enabled = !busy) { word ->
            words[slot] = word
            slot = nextEmpty(words, slot)
        }
        Spacer(Modifier.height(12.dp))
        Button(
            onClick = { onImport(words.joinToString(" ")) },
            enabled = !busy && words.all { it.isNotEmpty() },
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Import and store") }
        Text(
            "Storing asks for your fingerprint or screen lock.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )
        ErrorText(error)
    }
}

@Composable
fun SetupDoneScreen(vm: AppViewModel) {
    val address = vm.account?.addresses?.firstOrNull()
    Page("Key set ready", onBack = null) {
        Image(
            painterResource(R.drawable.bunker_lockup),
            contentDescription = "Bunker",
            modifier = Modifier.width(124.dp).height(24.dp), // 268 x 52 scaled
        )
        Spacer(Modifier.height(16.dp))
        IllustratedLine(
            R.drawable.bunker_keys_bunkered,
            "A key inside the bunker",
            "Your keys stay bunkered.",
            "\u201c${vm.selected?.name ?: "Key set"}\u201d is stored encrypted on this phone.",
        )
        if (address != null) {
            Spacer(Modifier.height(16.dp))
            Card {
                Text("Account 0", fontWeight = FontWeight.SemiBold)
                Spacer(Modifier.height(12.dp))
                QrCode(address)
                Spacer(Modifier.height(12.dp))
                Mono(address)
            }
        }
        Spacer(Modifier.height(20.dp))
        Button(onClick = { vm.navigate(Screen.KeySets) }, modifier = Modifier.fillMaxWidth()) { Text("Done") }
    }
}
