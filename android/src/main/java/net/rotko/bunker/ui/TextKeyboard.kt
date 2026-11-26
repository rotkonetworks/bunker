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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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

private val LETTER_ROWS = listOf("qwertyuiop", "asdfghjkl", "zxcvbnm")
// Digits and the 32 ASCII punctuation characters: with the letters and the
// space bar, every printable ASCII character (32-126) and nothing else.
private val SYMBOL_ROWS = listOf("1234567890", "!@#$%^&*()", "-_=+[]{}\\|", ";:'\",.<>/?", "`~")

/** Longest passphrase the keyboard takes. */
const val MAX_PASSPHRASE = 100

/**
 * Bunker's own keyboard for passphrases (SLIP-39, Banana Split): printable
 * ASCII only, no text field, so no system keyboard, autofill or clipboard
 * sees it. Hidden as dots until "Show" is tapped. The caller keeps [value]
 * in plain `remember`, never in saved state. The echo and its length are
 * [SecretContent]: even the dots tell an accessibility service the length.
 */
@Composable
fun PassphraseKeyboard(value: String, enabled: Boolean, onChange: (String) -> Unit) {
    var shown by remember { mutableStateOf(false) }
    var shift by remember { mutableStateOf(false) }
    var symbols by remember { mutableStateOf(false) }

    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier
                .fillMaxWidth()
                .border(1.dp, Tokens.Outline, RoundedCornerShape(6.dp))
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SecretContent(Modifier.weight(1f), description = "Passphrase, $SECRET_DESCRIPTION_LC") {
                Text(
                    when {
                        value.isEmpty() -> "(empty)"
                        shown -> value.replace(' ', '␣') // visible space
                        else -> "•".repeat(value.length)
                    },
                    fontFamily = FontFamily.Monospace,
                    fontWeight = if (value.isEmpty()) FontWeight.Normal else FontWeight.SemiBold,
                    color = if (value.isEmpty()) Tokens.TextMuted else Tokens.Text,
                )
            }
            TextButton(onClick = { shown = !shown }) { Text(if (shown) "Hide" else "Show") }
        }
        SecretContent(description = "Passphrase length, $SECRET_DESCRIPTION_LC") {
            Text("${value.length} characters", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
        }
        Spacer(Modifier.height(8.dp))
        val canType = enabled && value.length < MAX_PASSPHRASE
        val rows = if (symbols) SYMBOL_ROWS else LETTER_ROWS
        rows.forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.padding(bottom = 4.dp)) {
                row.forEach { c ->
                    val ch = if (!symbols && shift) c.uppercaseChar() else c
                    TextKey(ch.toString(), canType, Modifier.weight(1f)) {
                        onChange(value + ch)
                        shift = false
                    }
                }
                repeat(10 - row.length) { Spacer(Modifier.weight(1f)) }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            TextKey(if (symbols) "abc" else "?123", enabled, Modifier.weight(1.5f)) { symbols = !symbols }
            if (!symbols) {
                TextKey(if (shift) "SHIFT" else "shift", enabled, Modifier.weight(1.5f), highlight = shift) { shift = !shift }
            }
            TextKey("space", canType, Modifier.weight(3f)) { onChange("$value ") }
            TextKey("⌫", enabled && value.isNotEmpty(), Modifier.weight(1.5f)) { onChange(value.dropLast(1)) }
        }
    }
}

@Composable
private fun TextKey(label: String, enabled: Boolean, modifier: Modifier, highlight: Boolean = false, onClick: () -> Unit) {
    Box(
        modifier
            .height(42.dp)
            .border(1.dp, if (highlight) Tokens.Yellow else Tokens.Outline, RoundedCornerShape(6.dp))
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            fontFamily = FontFamily.Monospace,
            style = MaterialTheme.typography.bodyLarge,
            color = if (enabled) Tokens.Text else Tokens.TextMuted.copy(alpha = 0.4f),
        )
    }
}
