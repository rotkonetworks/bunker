package net.rotko.bunker.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import net.rotko.bunker.AirGapStatus

/** Scrolling page with an optional Back button and a title. */
@Composable
fun Page(title: String?, onBack: (() -> Unit)?, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp)) {
        if (onBack != null) {
            TextButton(onClick = onBack) { Text("Back") }
            Spacer(Modifier.height(8.dp))
        }
        if (title != null) {
            Text(title, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(16.dp))
        }
        content()
    }
}

@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier
            .fillMaxWidth()
            .background(Tokens.Surface, RoundedCornerShape(12.dp))
            .border(1.dp, Tokens.Outline, RoundedCornerShape(12.dp))
            .padding(16.dp),
        content = content,
    )
}

/** Errors and warnings: the strongest colour the theme has. */
@Composable
fun AlertBox(title: String?, lines: List<String>) {
    Column(
        Modifier
            .fillMaxWidth()
            .background(Tokens.ErrorContainer, RoundedCornerShape(12.dp))
            .border(1.dp, Tokens.Error, RoundedCornerShape(12.dp))
            .padding(14.dp),
    ) {
        if (title != null) Text(title, color = Tokens.Error, fontWeight = FontWeight.SemiBold)
        lines.forEach { Text(it, color = Tokens.Text, style = MaterialTheme.typography.bodyMedium) }
    }
}

@Composable
fun ErrorText(message: String?) {
    if (message == null) return
    Spacer(Modifier.height(12.dp))
    AlertBox(null, listOf(message))
}

@Composable
fun Mono(text: String, modifier: Modifier = Modifier) {
    Text(text, fontFamily = FontFamily.Monospace, color = Tokens.Text, modifier = modifier)
}

@Composable
fun InfoRow(label: String, value: String, error: Boolean = false, mono: Boolean = true) {
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
        Text(label, color = Tokens.TextMuted, modifier = Modifier.weight(1f))
        Box(Modifier.weight(2f)) {
            Text(
                value,
                color = if (error) Tokens.Error else Tokens.Text,
                fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default,
            )
        }
    }
}

/** Numbered words in two columns, 1-12 left and 13-24 right. */
@Composable
fun WordGrid(words: List<String>) {
    val half = (words.size + 1) / 2
    Card {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            listOf(0 until half, half until words.size).forEach { range ->
                Column(Modifier.weight(1f)) {
                    range.forEach { i ->
                        Row(Modifier.padding(vertical = 4.dp)) {
                            Text("${i + 1}.", color = Tokens.TextMuted, fontFamily = FontFamily.Monospace, modifier = Modifier.width(36.dp))
                            Text(words[i], fontFamily = FontFamily.Monospace, fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun TestnetBadge() {
    Box(Modifier.fillMaxWidth().background(Tokens.Error).padding(vertical = 4.dp), contentAlignment = Alignment.Center) {
        Text("TESTNET (chain 97)", color = Tokens.Text, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.labelLarge)
    }
}

/** Re-reads the radios every second while visible; no broadcasts, no permissions. */
@Composable
fun AirGapBanner() {
    val context = LocalContext.current
    var status by remember { mutableStateOf(AirGapStatus.read(context)) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(1_000)
            status = AirGapStatus.read(context)
        }
    }

    val ok = status.isAirGapped
    Column(
        Modifier
            .fillMaxWidth()
            .background(if (ok) Tokens.Surface else Tokens.ErrorContainer, RoundedCornerShape(12.dp))
            .border(1.dp, if (ok) Tokens.Outline else Tokens.Error, RoundedCornerShape(12.dp))
            .padding(14.dp),
    ) {
        if (ok) {
            Text("Air-gapped", color = Tokens.Ok, fontWeight = FontWeight.SemiBold)
            Text("Airplane mode on; Wi-Fi, Bluetooth and NFC off.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
        } else {
            Text("Not air-gapped", color = Tokens.Error, fontWeight = FontWeight.SemiBold)
            status.problems.forEach {
                Text("- $it", color = Tokens.Text, style = MaterialTheme.typography.bodySmall)
            }
            Text(
                "Turn on airplane mode and switch off every radio before using a seed.",
                color = Tokens.TextMuted,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}
