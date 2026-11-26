package net.rotko.bunker.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameMillis
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import net.rotko.bunker.AirGapStatus
import net.rotko.bunker.R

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

/**
 * Numbered words in two columns, 1-12 left and 13-24 right. Secret: the
 * grid is hidden from accessibility services (see [SecretContent]).
 */
@Composable
fun WordGrid(words: List<String>) {
    val half = (words.size + 1) / 2
    SecretContent(description = "${words.size} words, $SECRET_DESCRIPTION_LC") {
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
}

@Composable
fun TestnetBadge() {
    Box(Modifier.fillMaxWidth().background(Tokens.Error).padding(vertical = 4.dp), contentAlignment = Alignment.Center) {
        Text("TESTNET (chain 97)", color = Tokens.Text, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.labelLarge)
    }
}

/** App-wide while blind signing is on, with the time left; ends it on time. */
@Composable
fun BlindSigningBar(vm: net.rotko.bunker.AppViewModel) {
    var remaining by remember { mutableStateOf(vm.blindRemainingMs()) }
    LaunchedEffect(vm.blindWindow) {
        while (true) {
            vm.tickBlind()
            remaining = vm.blindRemainingMs()
            if (vm.blindWindow == null) break
            delay(1000)
        }
    }
    val seconds = (remaining + 999) / 1000
    Box(Modifier.fillMaxWidth().background(Tokens.Error).padding(vertical = 6.dp, horizontal = 12.dp), contentAlignment = Alignment.Center) {
        Text(
            "Blind signing ON \u2014 turns off after one signature (%d:%02d)".format(seconds / 60, seconds % 60),
            color = Tokens.Text,
            fontWeight = FontWeight.Bold,
            style = MaterialTheme.typography.labelLarge,
        )
    }
}

/**
 * A button that fires only after a continuous press of [holdMillis]; a tap
 * or a shorter press does nothing. Fills with [Tokens.Error] while held.
 */
@Composable
fun HoldToConfirmButton(
    text: String,
    enabled: Boolean,
    onConfirmed: () -> Unit,
    modifier: Modifier = Modifier,
    holdMillis: Long = 3000,
) {
    var progress by remember { mutableStateOf(0f) }
    val scope = rememberCoroutineScope()
    val confirm by rememberUpdatedState(onConfirmed)
    Box(
        modifier
            .height(52.dp)
            .background(Tokens.ErrorContainer, RoundedCornerShape(26.dp))
            .border(1.dp, Tokens.Error, RoundedCornerShape(26.dp))
            .clip(RoundedCornerShape(26.dp))
            .semantics { contentDescription = "$text. Press and hold for ${holdMillis / 1000} seconds." }
            .pointerInput(enabled) {
                if (!enabled) return@pointerInput
                awaitEachGesture {
                    awaitFirstDown()
                    val job = scope.launch {
                        val start = withFrameMillis { it }
                        while (true) {
                            val t = withFrameMillis { it }
                            progress = ((t - start).toFloat() / holdMillis).coerceIn(0f, 1f)
                            if (t - start >= holdMillis) {
                                confirm()
                                break
                            }
                        }
                    }
                    waitForUpOrCancellation()
                    job.cancel()
                    progress = 0f
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.matchParentSize()) {
            Box(Modifier.fillMaxHeight().fillMaxWidth(progress).background(Tokens.Error))
        }
        Text(
            if (progress > 0f) "Keep holding\u2026" else text,
            color = if (enabled) Tokens.Text else Tokens.TextMuted,
            fontWeight = FontWeight.Bold,
        )
    }
}

/** Top of a chain 97 review: not mainnet, not real funds. */
@Composable
fun TestnetReviewBanner() {
    Box(
        Modifier
            .fillMaxWidth()
            .background(Tokens.Error, RoundedCornerShape(12.dp))
            .padding(14.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            "TESTNET \u2014 BNB Smart Chain Testnet (chain 97). Not real funds.",
            color = Tokens.Text,
            fontWeight = FontWeight.Bold,
            style = MaterialTheme.typography.titleMedium,
        )
    }
}

/** Re-reads the radios every second while visible; no broadcasts, no permissions. */
@Composable
fun rememberAirGapStatus(): AirGapStatus {
    val context = LocalContext.current
    var status by remember { mutableStateOf(AirGapStatus.read(context)) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(1_000)
            status = AirGapStatus.read(context)
        }
    }
    return status
}

/**
 * The air-gap state, worded as exactly what [AirGapStatus] reads. "Keys
 * bunkered" only when a recovery phrase is stored ([keysStored]); with none
 * there are no keys to speak of.
 */
@Composable
fun AirGapBanner(status: AirGapStatus, keysStored: Boolean) {
    val ok = status.isAirGapped
    Row(
        Modifier
            .fillMaxWidth()
            .background(if (ok) Tokens.Surface else Tokens.ErrorContainer, RoundedCornerShape(12.dp))
            .border(1.dp, if (ok) Tokens.Outline else Tokens.Error, RoundedCornerShape(12.dp))
            .padding(14.dp),
    ) {
        Image(
            painterResource(if (ok) R.drawable.bunker_ic_sealed else R.drawable.bunker_ic_exposed),
            contentDescription = if (ok) "Sealed" else "Exposed",
            modifier = Modifier.size(24.dp),
        )
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            if (ok) {
                if (keysStored) Text("Keys bunkered", color = Tokens.Ok, fontWeight = FontWeight.SemiBold)
                Text(
                    "Bunker sealed — airplane mode on; Wi-Fi, Bluetooth and NFC off.",
                    color = if (keysStored) Tokens.TextMuted else Tokens.Ok,
                    style = MaterialTheme.typography.bodySmall,
                )
            } else {
                // The problems verbatim: an unreadable radio stays "unknown".
                Text("Exposed: " + status.problems.joinToString(", "), color = Tokens.Error, fontWeight = FontWeight.SemiBold)
                Text(
                    "Turn on airplane mode and switch off every radio before using a seed.",
                    color = Tokens.TextMuted,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

/**
 * A small illustration beside a headline and an optional line of body text.
 * Takes less height than an illustration above the text.
 */
@Composable
fun IllustratedLine(id: Int, description: String?, headline: String, body: String?) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Image(
            painterResource(id),
            contentDescription = description,
            contentScale = ContentScale.Fit,
            modifier = Modifier.width(96.dp).height(64.dp),
        )
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(headline, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            if (body != null) Text(body, color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/**
 * A brand illustration at a fixed height, drawn in its own colours (never a
 * tinted Icon). Kept small so review content and QR codes stay dominant.
 */
@Composable
fun Illustration(id: Int, description: String?, height: Dp, modifier: Modifier = Modifier) {
    Image(
        painterResource(id),
        contentDescription = description,
        contentScale = ContentScale.Fit,
        modifier = modifier.fillMaxWidth().height(height),
    )
}
