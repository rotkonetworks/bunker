package net.rotko.bigner.ui

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.rotko.bigner.AppViewModel
import net.rotko.bigner.Authenticator
import net.rotko.bigner.Screen
import net.rotko.bigner.WordCheck

/**
 * Keyboard settings for secret words: Password type so the IME does not
 * learn or suggest them, no autocorrect, no capitals.
 */
private val SecretKeyboard = KeyboardOptions(
    capitalization = KeyboardCapitalization.None,
    autoCorrectEnabled = false,
    keyboardType = KeyboardType.Password,
    imeAction = ImeAction.Next,
)

@Composable
fun CreateWordsScreen(vm: AppViewModel) {
    Page("Your recovery phrase", onBack = { vm.back() }) {
        AlertBox(
            "Write these ${vm.newWords.size} words down",
            listOf(
                "On paper, in order. Never type them into a computer or take a photo.",
                "Anyone with these words can take your funds. If you lose them, nobody can recover them.",
            ),
        )
        Spacer(Modifier.height(16.dp))
        WordGrid(vm.newWords)
        Spacer(Modifier.height(20.dp))
        Button(onClick = { vm.startConfirm() }, modifier = Modifier.fillMaxWidth()) { Text("I wrote them down") }
    }
}

@Composable
fun CreateConfirmScreen(vm: AppViewModel, auth: Authenticator) {
    val positions = vm.confirmPositions
    // Plain remember: typed words never go into saved instance state.
    val answers = remember(positions) { mutableStateListOf(*Array(positions.size) { "" }) }
    var wrong by remember(positions) { mutableStateOf<List<Int>>(emptyList()) }

    Page("Check your backup", onBack = { vm.back() }) {
        Text("Type these words from your paper backup.", color = Tokens.TextMuted)
        Spacer(Modifier.height(16.dp))
        positions.forEachIndexed { i, pos ->
            OutlinedTextField(
                value = answers[i],
                onValueChange = { answers[i] = it; wrong = wrong - pos },
                label = { Text("Word #${pos + 1}") },
                singleLine = true,
                isError = pos in wrong,
                supportingText = if (pos in wrong) ({ Text("Does not match word #${pos + 1}") }) else null,
                keyboardOptions = SecretKeyboard,
                textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace),
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(8.dp))
        }
        Spacer(Modifier.height(12.dp))
        Button(
            onClick = { wrong = vm.confirmAndStore(answers.toList(), auth) },
            enabled = !vm.busy && answers.all { it.isNotBlank() },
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

@Composable
fun ImportScreen(vm: AppViewModel, auth: Authenticator) {
    var text by remember { mutableStateOf("") }
    val count = WordCheck.words(text).size

    Page("Import account", onBack = { vm.back() }) {
        Text(
            "Type your 12, 15, 18, 21 or 24 word recovery phrase, separated by spaces.",
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(16.dp))
        OutlinedTextField(
            value = text,
            onValueChange = { text = it },
            label = { Text("Recovery phrase") },
            minLines = 4,
            keyboardOptions = SecretKeyboard.copy(imeAction = ImeAction.Done),
            textStyle = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace),
            supportingText = { Text("$count words") },
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(12.dp))
        Button(
            onClick = { vm.importPhrase(text, auth) },
            enabled = !vm.busy && count > 0,
            modifier = Modifier.fillMaxWidth(),
        ) { Text("Import and store") }
        Text(
            "Storing asks for your fingerprint or screen lock.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
        )
        ErrorText(vm.error)
    }
}

@Composable
fun SetupDoneScreen(vm: AppViewModel) {
    val address = vm.account?.addresses?.firstOrNull()
    Page("Account ready", onBack = null) {
        Text("Your recovery phrase is stored encrypted on this phone.", color = Tokens.TextMuted)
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
        Button(onClick = { vm.navigate(Screen.Home) }, modifier = Modifier.fillMaxWidth()) { Text("Done") }
    }
}
