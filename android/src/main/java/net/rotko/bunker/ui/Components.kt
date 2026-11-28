package net.rotko.bunker.ui

import androidx.compose.foundation.Image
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Icon
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import net.rotko.bunker.AirGapStatus
import net.rotko.bunker.R

/**
 * A screen: the top bar (when there is a [title] or [onBack]) over a
 * scrolling column with the side gutter.
 */
@Composable
fun Page(
    title: String?,
    onBack: (() -> Unit)?,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        if (title != null || onBack != null) TopBar(title ?: "", onBack, actions)
        Column(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = Dimens.Gutter, vertical = Dimens.Gutter),
            content = content,
        )
    }
}

/**
 * Title bar: Back (when [onBack]), the title, [actions] and the air-gap
 * status on the right, a hairline below.
 */
@Composable
fun TopBar(title: String, onBack: (() -> Unit)?, actions: @Composable RowScope.() -> Unit = {}) {
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().height(Dimens.TopBar).padding(end = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onBack != null) {
                IconButton(BunkerIcons.Back, "Back", onBack)
            } else {
                Spacer(Modifier.width(Dimens.Gutter))
            }
            Text(
                title,
                style = MaterialTheme.typography.titleLarge,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            actions()
            Spacer(Modifier.width(4.dp))
            AirGapChip(LocalAirGapStatus.current)
        }
        Hairline()
    }
}

/** A 48 dp square touch target around a 24 dp line icon. */
@Composable
fun IconButton(icon: ImageVector, description: String, onClick: () -> Unit, tint: Color = Tokens.Text) {
    Box(
        Modifier.size(48.dp).clickable(onClickLabel = description, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = description, tint = tint, modifier = Modifier.size(24.dp))
    }
}

/** The air-gap state in a few characters, for the top bar. Exactly what [AirGapStatus] reads. */
@Composable
fun AirGapChip(status: AirGapStatus) {
    val ok = status.isAirGapped
    Row(
        Modifier
            .border(Dimens.Hairline, if (ok) Tokens.Ok else Tokens.Error, BunkerShapes.Small)
            .padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Image(
            painterResource(if (ok) R.drawable.bunker_ic_sealed else R.drawable.bunker_ic_exposed),
            contentDescription = null,
            modifier = Modifier.size(16.dp),
        )
        Spacer(Modifier.width(6.dp))
        Text(
            if (ok) "Sealed" else "Exposed",
            color = if (ok) Tokens.Ok else Tokens.Error,
            style = MaterialTheme.typography.labelSmall,
        )
    }
}

/** The bottom navigation's three tabs. */
enum class Tab(val label: String) { KeySets("Key sets"), Scan("Scan"), Settings("Settings") }

/** Bottom navigation: Key sets, Scan, Settings. [selected] null when no tab is current. */
@Composable
fun BottomBar(selected: Tab?, onSelect: (Tab) -> Unit) {
    Column(Modifier.fillMaxWidth().background(Tokens.Background)) {
        Hairline()
        Row(Modifier.fillMaxWidth().height(Dimens.BottomBar).selectableGroup()) {
            Tab.entries.forEach { tab ->
                val on = tab == selected
                val color = if (on) Tokens.Yellow else Tokens.TextMuted
                Column(
                    Modifier
                        .weight(1f)
                        .fillMaxSize()
                        .selectable(selected = on, role = Role.Tab, onClick = { onSelect(tab) }),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    // Selected: a square bar along the top edge, no pill.
                    Box(Modifier.fillMaxWidth(0.5f).height(2.dp).background(if (on) Tokens.Yellow else Color.Transparent))
                    Spacer(Modifier.weight(1f))
                    Icon(
                        when (tab) {
                            Tab.KeySets -> BunkerIcons.Keys
                            Tab.Scan -> BunkerIcons.Scan
                            Tab.Settings -> BunkerIcons.Settings
                        },
                        contentDescription = null,
                        tint = color,
                        modifier = Modifier.size(24.dp),
                    )
                    Spacer(Modifier.height(4.dp))
                    Text(tab.label, color = color, style = MaterialTheme.typography.labelSmall)
                    Spacer(Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
fun Hairline(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(Dimens.Hairline).background(Tokens.Divider))
}

/** Section title above a group of rows: small, muted, capitals. */
@Composable
fun SectionHeader(text: String) {
    Spacer(Modifier.height(20.dp))
    Text(
        text.uppercase(),
        color = Tokens.TextMuted,
        style = MaterialTheme.typography.labelSmall,
        modifier = Modifier.padding(bottom = 6.dp).semantics { heading() },
    )
    Hairline()
}

/**
 * A flat list row: content, an optional chevron when it opens something, a
 * hairline below. Rows sit on the page gutter; nothing is boxed.
 */
@Composable
fun ListRow(
    onClick: (() -> Unit)? = null,
    chevron: Boolean = onClick != null,
    content: @Composable RowScope.() -> Unit,
) {
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier
                .fillMaxWidth()
                .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
                .padding(vertical = Dimens.RowVertical),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            content()
            if (chevron) {
                Spacer(Modifier.width(8.dp))
                Icon(BunkerIcons.Chevron, contentDescription = null, tint = Tokens.TextMuted, modifier = Modifier.size(18.dp))
            }
        }
        Hairline()
    }
}

/** A label with a hairline frame: wallet kind, status. */
@Composable
fun Chip(text: String, color: Color = Tokens.TextMuted) {
    Text(
        text,
        color = color,
        style = MaterialTheme.typography.labelSmall,
        maxLines = 1,
        modifier = Modifier
            .border(Dimens.Hairline, color, BunkerShapes.Small)
            .padding(horizontal = 6.dp, vertical = 2.dp),
    )
}

/** A group of content between hairlines; flat, no box. */
@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth()) {
        Hairline()
        Column(Modifier.fillMaxWidth().padding(vertical = 14.dp), content = content)
        Hairline()
    }
}

/** Errors and warnings: the strongest colour the theme has. */
@Composable
fun AlertBox(title: String?, lines: List<String>) {
    Column(
        Modifier
            .fillMaxWidth()
            .background(Tokens.ErrorContainer, BunkerShapes.Square)
            .border(Dimens.Hairline, Tokens.Error, BunkerShapes.Square)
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

/** Top of a chain 97 review: not mainnet, not real funds. */
@Composable
fun TestnetReviewBanner() {
    Box(
        Modifier
            .fillMaxWidth()
            .background(Tokens.Error, BunkerShapes.Square)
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

/**
 * The air-gap state every screen shows, read once at the root by
 * [rememberAirGapStatus]. The default (every radio unknown) reads as Exposed.
 */
val LocalAirGapStatus = compositionLocalOf { AirGapStatus(null, null, null, null) }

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
            .background(if (ok) Tokens.Surface else Tokens.ErrorContainer, BunkerShapes.Square)
            .border(Dimens.Hairline, if (ok) Tokens.Outline else Tokens.Error, BunkerShapes.Square)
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
