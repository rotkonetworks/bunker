package net.rotko.bunker.ui

import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.rotko.bunker.WordPicker

private val KEY_ROWS = listOf("qwertyuiop", "asdfghjkl", "zxcvbnm")

/**
 * Bunker's own keyboard for recovery phrase words: letter keys (only those
 * that lead to a BIP39 word are enabled) and the matching words to pick.
 * No text field, so no IME, autofill or clipboard ever sees a word.
 * The letters typed so far live in plain `remember`, never saved state.
 * The typed letters and the suggested words narrow down to the secret word,
 * so both are [SecretContent]. The letter keys stay accessible, but which
 * ones are enabled depends on the typed letters, so that is drawn only:
 * to accessibility every letter key is always enabled (a tap on a dimmed
 * one does nothing).
 */
@Composable
fun WordKeyboard(picker: WordPicker, enabled: Boolean, onWord: (String) -> Unit) {
    var prefix by remember { mutableStateOf("") }
    val letters = remember(prefix) { picker.nextLetters(prefix) }
    val suggestions = remember(prefix) { picker.matches(prefix) }

    Column(Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            SecretContent(
                Modifier.weight(1f),
                description = if (prefix.isEmpty()) "Tap the first letters" else "Typed letters, $SECRET_DESCRIPTION_LC",
            ) {
                Text(
                    prefix.ifEmpty { "Tap the first letters" },
                    fontFamily = FontFamily.Monospace,
                    fontWeight = if (prefix.isEmpty()) FontWeight.Normal else FontWeight.SemiBold,
                    color = if (prefix.isEmpty()) Tokens.TextMuted else Tokens.Text,
                )
            }
            Key("⌫", enabled && prefix.isNotEmpty(), Modifier.width(56.dp), a11yEnabled = enabled) { prefix = prefix.dropLast(1) }
        }
        Spacer(Modifier.height(8.dp))
        // Suggestions, two per row.
        suggestions.chunked(2).forEachIndexed { row, pair ->
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.padding(bottom = 6.dp)) {
                pair.forEachIndexed { col, word ->
                    val n = row * 2 + col + 1
                    Key(word, enabled, Modifier.weight(1f), highlight = true, secret = "Suggested word $n, $SECRET_DESCRIPTION_LC") {
                        prefix = ""
                        onWord(word)
                    }
                }
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        Spacer(Modifier.height(4.dp))
        KEY_ROWS.forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.padding(bottom = 4.dp)) {
                row.forEach { c ->
                    Key(c.toString(), enabled && c in letters, Modifier.weight(1f), a11yEnabled = enabled) { prefix += c }
                }
                // Keep the shorter rows' keys the same width as the top row's.
                repeat(KEY_ROWS[0].length - row.length) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
private fun Key(
    label: String,
    enabled: Boolean,
    modifier: Modifier,
    highlight: Boolean = false,
    /** When set, [label] is secret and accessibility hears this instead. */
    secret: String? = null,
    /** The enabled state accessibility sees, when [enabled] would reveal a secret. */
    a11yEnabled: Boolean = enabled,
    onClick: () -> Unit,
) {
    Box(
        modifier
            .height(44.dp)
            .border(1.dp, if (enabled && highlight) Tokens.Yellow else Tokens.Outline, RoundedCornerShape(6.dp))
            .clickable(enabled = a11yEnabled) { if (enabled) onClick() },
        contentAlignment = Alignment.Center,
    ) {
        val text = @Composable {
            Text(
                label,
                fontFamily = FontFamily.Monospace,
                style = MaterialTheme.typography.bodyLarge,
                color = if (enabled) Tokens.Text else Tokens.TextMuted.copy(alpha = 0.4f),
            )
        }
        if (secret != null) SecretContent(description = secret, content = text) else text()
    }
}

/**
 * Phrase slots: tap one to (re)fill it with the keyboard. The slot labels
 * stay accessible; the words in them are [SecretContent].
 */
@Composable
fun WordSlots(labels: List<String>, words: List<String>, selected: Int, onSelect: (Int) -> Unit) {
    val half = (labels.size + 1) / 2
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(0 until half, half until labels.size).forEach { range ->
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                range.forEach { i ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .border(1.dp, if (i == selected) Tokens.Yellow else Tokens.Outline, RoundedCornerShape(6.dp))
                            .clickable { onSelect(i) }
                            .padding(horizontal = 8.dp, vertical = 6.dp),
                    ) {
                        Text(labels[i], color = Tokens.TextMuted, fontFamily = FontFamily.Monospace, modifier = Modifier.width(36.dp))
                        SecretContent(description = if (words[i].isEmpty()) "empty" else "filled, $SECRET_DESCRIPTION_LC") {
                            Text(words[i], fontFamily = FontFamily.Monospace, fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
        }
    }
}
