package net.rotko.bunker.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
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
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import net.rotko.bunker.AirGapStatus
import net.rotko.bunker.R

// ---- page frame ------------------------------------------------------------------------

/**
 * A screen: the top bar over a scrolling column. [header] (a [PageHeader])
 * runs edge to edge on concrete; [content] sits on the side gutter.
 * Without [onBack] the top bar shows the Bunker lockup.
 */
@Composable
fun Page(
    title: String?,
    onBack: (() -> Unit)?,
    actions: @Composable RowScope.() -> Unit = {},
    header: (@Composable ColumnScope.() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        TopBar(title, onBack, actions)
        Column(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState()),
        ) {
            if (header != null) Column(Modifier.fillMaxWidth(), content = header)
            Column(
                Modifier.fillMaxWidth().padding(horizontal = Dimens.Gutter, vertical = Dimens.Gutter),
                content = content,
            )
        }
    }
}

/**
 * Title bar, after the site's nav: Back (or the Bunker lockup on a tab's
 * first screen), the title, [actions], the air-gap chip, and a 2 dp rule.
 */
@Composable
fun TopBar(title: String?, onBack: (() -> Unit)?, actions: @Composable RowScope.() -> Unit = {}) {
    Column(Modifier.fillMaxWidth().background(Tokens.Ink)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = Dimens.TopBar).padding(end = Dimens.S3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onBack != null) {
                IconButton(BunkerIcons.Back, "Back", onBack)
            } else {
                Spacer(Modifier.width(Dimens.Gutter))
                Image(
                    painterResource(if (title == null) R.drawable.bunker_lockup else R.drawable.bunker_mark),
                    contentDescription = "Bunker",
                    modifier = if (title == null) Modifier.height(26.dp).width(134.dp) else Modifier.height(24.dp).width(22.dp),
                )
                Spacer(Modifier.width(Dimens.S3))
            }
            if (title != null) {
                Text(
                    title,
                    style = MaterialTheme.typography.titleLarge,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).semantics { heading() },
                )
            } else {
                Spacer(Modifier.weight(1f))
            }
            actions()
            Spacer(Modifier.width(Dimens.S1))
            AirGapChip(LocalAirGapStatus.current)
        }
        Rule()
    }
}

/**
 * The top of a tab's screen, like a section of the website: a kicker, a
 * bold headline and an optional lead line, on concrete, edge to edge.
 */
@Composable
fun PageHeader(kicker: String, title: String, lead: String? = null, trailing: (@Composable () -> Unit)? = null) {
    Column(Modifier.fillMaxWidth().concrete()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = Dimens.Gutter, vertical = Dimens.S6),
            verticalAlignment = Alignment.Bottom,
        ) {
            Column(Modifier.weight(1f)) {
                Kicker(kicker)
                Text(title, style = MaterialTheme.typography.headlineMedium, modifier = Modifier.semantics { heading() })
                if (lead != null) {
                    Spacer(Modifier.height(Dimens.S2))
                    Text(lead, color = Tokens.TextMuted, style = MaterialTheme.typography.bodyLarge)
                }
            }
            if (trailing != null) {
                Spacer(Modifier.width(Dimens.S3))
                trailing()
            }
        }
        Rule()
    }
}

/** A 48 dp square touch target around a 24 dp line icon. */
@Composable
fun IconButton(icon: ImageVector, description: String, onClick: () -> Unit, tint: Color = Tokens.Text) {
    Box(
        Modifier.size(Dimens.Touch).clickable(onClickLabel = description, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = description, tint = tint, modifier = Modifier.size(24.dp))
    }
}

/**
 * What the badge needs besides the radios: whether the event log holds any
 * exposure ([past]), and how to open the log (null where leaving the screen
 * would drop work in progress, such as entering a phrase).
 */
class ExposureRecord(val past: Boolean, val onOpen: (() -> Unit)?)

val LocalExposureRecord = compositionLocalOf { ExposureRecord(past = false, onOpen = null) }

/**
 * The air-gap state as a badge (the site's .badge): mono capitals in a 2 dp
 * frame with the brand icon. Three states:
 * - red EXPOSED: a radio is on now, exactly what [AirGapStatus] reads;
 * - yellow WAS EXPOSED: sealed now, but the event log holds an exposure;
 * - green SEALED: sealed now and never found otherwise.
 * Tapping it opens the event log.
 */
@Composable
fun AirGapChip(status: AirGapStatus, record: ExposureRecord = LocalExposureRecord.current) {
    val ok = status.isAirGapped
    val color = when {
        !ok -> Tokens.Danger
        record.past -> Tokens.Yellow
        else -> Tokens.Ok
    }
    val label = when {
        !ok -> "EXPOSED"
        record.past -> "WAS EXPOSED"
        else -> "SEALED"
    }
    Row(
        Modifier
            .heightIn(min = 32.dp)
            .then(
                record.onOpen?.let { open ->
                    Modifier.clickable(onClickLabel = "Open the event log", role = Role.Button, onClick = open)
                } ?: Modifier,
            )
            .border(Dimens.Rule, color, BunkerShapes.Square)
            .padding(horizontal = Dimens.S2, vertical = Dimens.S1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Image(
            painterResource(if (ok) R.drawable.bunker_ic_sealed else R.drawable.bunker_ic_exposed),
            contentDescription = null,
            modifier = Modifier.size(18.dp),
            colorFilter = if (ok && record.past) ColorFilter.tint(Tokens.Yellow) else null,
        )
        Spacer(Modifier.width(6.dp))
        Text(label, color = color, style = MaterialTheme.typography.labelSmall)
    }
}

/** The bottom navigation's three tabs. */
enum class Tab(val label: String) { KeySets("Key sets"), Scan("Scan"), Settings("Settings") }

/**
 * Bottom navigation: Key sets, Scan, Settings. The current tab has a yellow
 * bar along its top edge (the kicker's bar) and a yellow label.
 */
@Composable
fun BottomBar(selected: Tab?, onSelect: (Tab) -> Unit) {
    Column(Modifier.fillMaxWidth().background(Tokens.Ink)) {
        Rule()
        Row(Modifier.fillMaxWidth().heightIn(min = Dimens.BottomBar).selectableGroup()) {
            Tab.entries.forEach { tab ->
                val on = tab == selected
                val color = if (on) Tokens.Yellow else Tokens.TextMuted
                Column(
                    Modifier
                        .weight(1f)
                        .heightIn(min = Dimens.BottomBar)
                        .selectable(selected = on, role = Role.Tab, onClick = { onSelect(tab) }),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(Modifier.fillMaxWidth().height(4.dp).background(if (on) Tokens.Yellow else Color.Transparent))
                    Spacer(Modifier.height(10.dp))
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
                    Spacer(Modifier.height(Dimens.S1))
                    Text(tab.label.uppercase(), color = color, style = MaterialTheme.typography.labelSmall)
                    Spacer(Modifier.height(10.dp))
                }
            }
        }
    }
}

// ---- rules, stripes, surfaces ------------------------------------------------------------

/** 1 dp line between list rows. */
@Composable
fun Hairline(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(Dimens.Hairline).background(Tokens.Line))
}

/** 2 dp rule under the top bar and section headers. */
@Composable
fun Rule(modifier: Modifier = Modifier, color: Color = Tokens.Line) {
    Box(modifier.fillMaxWidth().height(Dimens.Rule).background(color))
}

/**
 * The site's hazard tape: yellow and ink bands at 45 degrees. Marks a
 * threshold: the line before Approve, the top of a destructive screen.
 */
@Composable
fun HazardStripe(modifier: Modifier = Modifier, color: Color = Tokens.Yellow) {
    Canvas(modifier.fillMaxWidth().height(Dimens.Hazard).clipToBounds()) {
        drawRect(Tokens.Ink)
        val band = 12.dp.toPx()
        val h = size.height
        var x = -h
        while (x < size.width + h) {
            val p = Path().apply {
                moveTo(x, h)
                lineTo(x + band, h)
                lineTo(x + band + h, 0f)
                lineTo(x + h, 0f)
                close()
            }
            drawPath(p, color)
            x += band * 2
        }
    }
}

/**
 * Poured concrete (the site's .concrete): the concrete tone with two soft
 * grids of specks and a slight darkening toward the bottom. Decoration only.
 */
fun Modifier.concrete(): Modifier = drawBehind {
    drawRect(Tokens.Concrete)
    fun specks(step: Float, offset: Float, alpha: Float) {
        val r = 0.6.dp.toPx()
        var y = offset
        while (y < size.height) {
            var x = offset
            while (x < size.width) {
                drawCircle(Color.White.copy(alpha = alpha), r, Offset(x, y))
                x += step
            }
            y += step
        }
    }
    specks(7.dp.toPx(), 1.4.dp.toPx(), 0.035f)
    specks(11.dp.toPx(), 7.7.dp.toPx(), 0.03f)
    drawRect(Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.02f), Color.Black.copy(alpha = 0.25f))))
}

private fun DrawScope.bolts() {
    val r = 3.dp.toPx()
    val inset = 9.dp.toPx()
    drawCircle(Tokens.Bolt, r, Offset(inset, inset))
    drawCircle(Tokens.Bolt, r, Offset(size.width - inset, inset))
}

/**
 * A steel plate (the site's .plate): plate tone, 2 dp border and two bolt
 * heads in the top corners. For one block that belongs together.
 */
@Composable
fun Plate(modifier: Modifier = Modifier, padding: Dp = Dimens.S4, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier
            .fillMaxWidth()
            .background(Tokens.Plate, BunkerShapes.Square)
            .border(Dimens.Rule, Tokens.Line, BunkerShapes.Square)
            .drawBehind { bolts() }
            .padding(horizontal = padding, vertical = padding + 4.dp),
        content = content,
    )
}

/** A group of content between hairlines; flat, no box. */
@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(modifier.fillMaxWidth()) {
        Hairline()
        Column(Modifier.fillMaxWidth().padding(vertical = Dimens.RowVertical), content = content)
        Hairline()
    }
}

// ---- type helpers ---------------------------------------------------------------------------

/** The site's kicker: a short yellow bar, then mono capitals. */
@Composable
fun Kicker(text: String, color: Color = Tokens.Yellow, modifier: Modifier = Modifier) {
    Row(modifier.padding(bottom = Dimens.S2), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(20.dp).height(4.dp).background(color))
        Spacer(Modifier.width(Dimens.S2))
        Text(text.uppercase(), color = color, style = MaterialTheme.typography.labelMedium)
    }
}

/** Section title above a group of rows: a kicker, then a 2 dp rule. */
@Composable
fun SectionHeader(text: String, title: String? = null, top: Dp = Dimens.S8) {
    Spacer(Modifier.height(top))
    Column(Modifier.semantics(mergeDescendants = true) { heading() }) {
        Kicker(text)
        if (title != null) {
            Text(title, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.padding(bottom = Dimens.S3))
        }
    }
    Rule()
}

/** Field label: mono capitals, muted. */
@Composable
fun FieldLabel(text: String, modifier: Modifier = Modifier, color: Color = Tokens.TextMuted, caps: Boolean = true) {
    Text(if (caps) text.uppercase() else text, color = color, style = MaterialTheme.typography.labelSmall, modifier = modifier)
}

@Composable
fun Mono(text: String, modifier: Modifier = Modifier, style: TextStyle = MonoStyles.Large, color: Color = Tokens.Text) {
    Text(text, style = style, color = color, modifier = modifier)
}

private val HEX_ADDRESS = Regex("^0x[0-9a-fA-F]{40}$")

/**
 * An address in groups of four (0x 9F3c 2A71 ...), alternating paper and
 * muted so the eye can compare group by group, broken after the fifth
 * group: two rows of twenty characters. Every character is shown. Anything
 * that is not a bare 40-hex address is returned unchanged.
 */
fun chunkedAddress(address: String): AnnotatedString {
    if (!HEX_ADDRESS.matches(address)) return AnnotatedString(address)
    val groups = address.drop(2).chunked(4)
    return buildAnnotatedString {
        withStyle(SpanStyle(color = Tokens.TextMuted)) { append("0x ") }
        groups.forEachIndexed { i, g ->
            if (i == 5) append("\n   ") else if (i > 0) append(" ")
            withStyle(SpanStyle(color = if (i % 2 == 0) Tokens.Text else Tokens.TextMuted)) { append(g) }
        }
    }
}

/** An EVM address, chunked as [chunkedAddress], in mono. */
@Composable
fun AddressText(address: String, modifier: Modifier = Modifier, style: TextStyle = MonoStyles.Large) {
    Text(chunkedAddress(address), style = style, color = Tokens.Text, modifier = modifier)
}

// ---- rows, chips, callouts -----------------------------------------------------------------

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
                .heightIn(min = 56.dp)
                .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
                .padding(vertical = Dimens.RowVertical),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            content()
            if (chevron) {
                Spacer(Modifier.width(Dimens.S2))
                Icon(BunkerIcons.Chevron, contentDescription = null, tint = Tokens.Yellow, modifier = Modifier.size(20.dp))
            }
        }
        Hairline()
    }
}

/** A chip's colours: filled ones (the site's .chip-yes / -wip / -no) take ink text. */
enum class ChipTone { Neutral, Ok, Caution, Danger, Outline }

/** A short label: mono capitals, square, filled or framed. */
@Composable
fun Chip(text: String, tone: ChipTone = ChipTone.Neutral) {
    val (fill, ink) = when (tone) {
        ChipTone.Neutral -> Tokens.Text to Tokens.Ink
        ChipTone.Ok -> Tokens.Ok to Tokens.Ink
        ChipTone.Caution -> Tokens.Yellow to Tokens.Ink
        ChipTone.Danger -> Tokens.Danger to Tokens.Ink
        ChipTone.Outline -> Color.Transparent to Tokens.TextMuted
    }
    Text(
        text.uppercase(),
        color = ink,
        style = MaterialTheme.typography.labelSmall,
        maxLines = 1,
        modifier = Modifier
            .background(fill, BunkerShapes.Square)
            .then(if (tone == ChipTone.Outline) Modifier.border(Dimens.Hairline, Tokens.TextMuted, BunkerShapes.Square) else Modifier)
            .padding(horizontal = 7.dp, vertical = 3.dp),
    )
}

/** Callout colours: red for refusals and risks, yellow for cautions, plain for notes. */
enum class CalloutTone { Danger, Caution, Info }

/**
 * A callout (the site's .warn): a thick bar on the left, a tinted fill, an
 * icon and the lines. Danger is red on deep red (12.3:1), caution is paper
 * on dark yellow with a yellow bar.
 */
@Composable
fun Callout(
    title: String?,
    lines: List<String>,
    tone: CalloutTone = CalloutTone.Danger,
    modifier: Modifier = Modifier,
) {
    val (fill, bar, ink) = when (tone) {
        CalloutTone.Danger -> Triple(Tokens.DangerContainer, Tokens.Danger, Tokens.OnDangerContainer)
        CalloutTone.Caution -> Triple(Tokens.CautionContainer, Tokens.Yellow, Tokens.Text)
        CalloutTone.Info -> Triple(Tokens.Plate, Tokens.TextMuted, Tokens.Text)
    }
    Row(
        modifier
            .fillMaxWidth()
            .background(fill, BunkerShapes.Square)
            .drawBehind { drawRect(bar, size = Size(Dimens.CalloutBar.toPx(), size.height)) }
            .padding(start = Dimens.CalloutBar + Dimens.S3, end = Dimens.S4, top = Dimens.S3, bottom = Dimens.S3),
    ) {
        Icon(
            if (tone == CalloutTone.Info) BunkerIcons.Info else BunkerIcons.Warning,
            contentDescription = null,
            tint = bar,
            modifier = Modifier.padding(top = 1.dp).size(22.dp),
        )
        Spacer(Modifier.width(Dimens.S3))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Dimens.S2)) {
            if (title != null) {
                Text(title, color = if (tone == CalloutTone.Danger) Tokens.Danger else ink, style = MaterialTheme.typography.titleSmall)
            }
            lines.forEach { Text(it, color = ink, style = MaterialTheme.typography.bodyMedium) }
        }
    }
}

/** Errors and refusals: the danger callout. */
@Composable
fun AlertBox(title: String?, lines: List<String>) = Callout(title, lines, CalloutTone.Danger)

@Composable
fun ErrorText(message: String?) {
    if (message == null) return
    Spacer(Modifier.height(Dimens.S3))
    AlertBox(null, listOf(message))
}

/** Label left, value right (the site's dl in the phone mock). */
@Composable
fun InfoRow(label: String, value: String, error: Boolean = false, mono: Boolean = true) {
    Row(Modifier.fillMaxWidth().padding(vertical = Dimens.S2), verticalAlignment = Alignment.Top) {
        Text(label, color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f).padding(end = Dimens.S3))
        Text(
            value,
            color = if (error) Tokens.Danger else Tokens.Text,
            style = if (mono) MonoStyles.Medium else MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Bold),
            modifier = Modifier.weight(2f),
        )
    }
}

// ---- secrets -------------------------------------------------------------------------------

/**
 * Numbered words in two columns, 1-12 left and 13-24 right, in a ruled grid
 * of plates. Secret: the grid is hidden from accessibility services (see
 * [SecretContent]).
 */
@Composable
fun WordGrid(words: List<String>) {
    val half = (words.size + 1) / 2
    SecretContent(description = "${words.size} words, $SECRET_DESCRIPTION_LC") {
        Row(
            Modifier
                .fillMaxWidth()
                .background(Tokens.Line)
                .border(Dimens.Rule, Tokens.Line, BunkerShapes.Square)
                .padding(Dimens.Rule),
            horizontalArrangement = Arrangement.spacedBy(Dimens.Rule),
        ) {
            listOf(0 until half, half until words.size).forEach { range ->
                Column(Modifier.weight(1f)) {
                    range.forEach { i ->
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .heightIn(min = 44.dp)
                                .background(if (i % 2 == 0) Tokens.Plate else Tokens.Concrete),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                (i + 1).toString().padStart(2, '0'),
                                color = Tokens.Yellow,
                                style = MonoStyles.Small.copy(fontWeight = FontWeight.Bold),
                                modifier = Modifier.padding(start = Dimens.S3).width(30.dp),
                            )
                            Text(words[i], style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(end = Dimens.S2))
                        }
                    }
                }
            }
        }
    }
}

// ---- testnet and air gap ------------------------------------------------------------------

/** The strip above every screen while Testnet is on: ink on red, 7.1:1. */
@Composable
fun TestnetBadge() {
    Box(
        Modifier.fillMaxWidth().background(Tokens.Danger).padding(vertical = Dimens.S1),
        contentAlignment = Alignment.Center,
    ) {
        Text("TESTNET · CHAIN 97", color = Tokens.Ink, style = MaterialTheme.typography.labelMedium)
    }
}

/** Top of a chain 97 review: not mainnet, not real funds. */
@Composable
fun TestnetReviewBanner() {
    Column(Modifier.fillMaxWidth()) {
        HazardStripe(color = Tokens.Danger)
        Callout("Testnet", listOf("BNB Smart Chain Testnet (chain 97). Not real funds."), CalloutTone.Danger)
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
            .background(if (ok) Tokens.Ink else Tokens.DangerContainer, BunkerShapes.Square)
            .border(Dimens.Rule, if (ok) Tokens.Line else Tokens.Danger, BunkerShapes.Square)
            .padding(Dimens.S4),
    ) {
        Image(
            painterResource(if (ok) R.drawable.bunker_ic_sealed else R.drawable.bunker_ic_exposed),
            contentDescription = if (ok) "Sealed" else "Exposed",
            modifier = Modifier.size(28.dp),
        )
        Spacer(Modifier.width(Dimens.S3))
        Column(Modifier.weight(1f)) {
            if (ok) {
                if (keysStored) Text("Keys bunkered", color = Tokens.Ok, style = MaterialTheme.typography.titleSmall)
                Text(
                    "Bunker sealed — airplane mode on; Wi-Fi, Bluetooth and NFC off.",
                    color = if (keysStored) Tokens.TextMuted else Tokens.Ok,
                    style = MaterialTheme.typography.bodyMedium,
                )
            } else {
                // The problems verbatim: an unreadable radio stays "unknown".
                Text("Exposed: " + status.problems.joinToString(", "), color = Tokens.Danger, style = MaterialTheme.typography.titleSmall)
                Text(
                    "Turn on airplane mode and switch off every radio before using a seed.",
                    color = Tokens.OnDangerContainer,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
    }
}

// ---- illustrations, QR frame, empty states -------------------------------------------------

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
        Spacer(Modifier.width(Dimens.S3))
        Column(Modifier.weight(1f)) {
            Text(headline, style = MaterialTheme.typography.titleMedium)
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

/**
 * Yellow corner brackets around [content] (a QR code or the camera): the
 * viewfinder of the Scan icon, at full size. The white quiet zone is the
 * QR's own; the brackets sit 8 dp outside it.
 */
@Composable
fun QrFrame(modifier: Modifier = Modifier, color: Color = Tokens.Yellow, content: @Composable () -> Unit) {
    Box(
        modifier
            .fillMaxWidth()
            .drawBehind {
                val arm = 28.dp.toPx()
                val w = 4.dp.toPx()
                fun corner(x: Float, y: Float, dx: Float, dy: Float) {
                    drawRect(color, Offset(if (dx > 0) x else x - arm, if (dy > 0) y else y - w), Size(arm, w))
                    drawRect(color, Offset(if (dx > 0) x else x - w, if (dy > 0) y else y - arm), Size(w, arm))
                }
                corner(0f, 0f, 1f, 1f)
                corner(size.width, 0f, -1f, 1f)
                corner(0f, size.height, 1f, -1f)
                corner(size.width, size.height, -1f, -1f)
            }
            .padding(Dimens.S3),
        contentAlignment = Alignment.Center,
    ) { content() }
}

