package net.rotko.bunker.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.rotko.bunker.WordPicker

private val KEY_ROWS = listOf("qwertyuiop", "asdfghjkl", "zxcvbnm")

/** Suggestion chips visible at once; the rest of the row scrolls sideways. */
private const val VISIBLE_SUGGESTIONS = 4

/**
 * Bunker's own keyboard for recovery phrase words: the typed letters with
 * backspace, one row of suggestions (four visible, the rest scroll
 * sideways), and three rows of letter keys (only those that lead to a word
 * are enabled). No text field, so no IME, autofill or clipboard ever sees a
 * word. The letters typed so far live in plain `remember`, never saved state.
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
        Row(
            Modifier.fillMaxWidth().background(Tokens.Plate).border(Dimens.Rule, Tokens.Line, BunkerShapes.Square),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SecretContent(
                Modifier.weight(1f).padding(horizontal = Dimens.S3),
                description = if (prefix.isEmpty()) "Tap the first letters" else "Typed letters, $SECRET_DESCRIPTION_LC",
            ) {
                Text(
                    prefix.ifEmpty { "Tap the first letters" },
                    style = if (prefix.isEmpty()) MaterialTheme.typography.bodyLarge else MonoStyles.Large.copy(fontWeight = FontWeight.Bold),
                    color = if (prefix.isEmpty()) Tokens.TextMuted else Tokens.Yellow,
                )
            }
            Key("⌫", enabled && prefix.isNotEmpty(), Modifier.width(64.dp), a11yEnabled = enabled) { prefix = prefix.dropLast(1) }
        }
        Spacer(Modifier.height(Dimens.S2))
        // Suggestions: one row, four chips wide; more scroll sideways. The
        // row keeps its height when empty, so nothing below it moves.
        BoxWithConstraints(Modifier.fillMaxWidth().height(Dimens.Touch)) {
            val gap = 6.dp
            val chip = (maxWidth - gap * (VISIBLE_SUGGESTIONS - 1)) / VISIBLE_SUGGESTIONS
            val scroll = remember(prefix) { ScrollState(0) }
            Row(
                Modifier.fillMaxSize().horizontalScroll(scroll),
                horizontalArrangement = Arrangement.spacedBy(gap),
            ) {
                suggestions.forEachIndexed { i, word ->
                    Key(
                        word,
                        enabled,
                        Modifier.width(chip).fillMaxHeight(),
                        highlight = true,
                        secret = "Suggested word ${i + 1}, $SECRET_DESCRIPTION_LC",
                    ) {
                        prefix = ""
                        onWord(word)
                    }
                }
            }
        }
        Spacer(Modifier.height(Dimens.S2))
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
    // Square keys, 48 dp tall. Ten across leaves each letter key about
    // 36 dp wide on a 412 dp phone: the height keeps the target usable.
    Box(
        modifier
            .heightIn(min = Dimens.Touch)
            .background(
                when {
                    !enabled -> Tokens.Ink
                    highlight -> Tokens.Ink
                    else -> Tokens.Plate
                },
                BunkerShapes.Square,
            )
            .border(
                if (enabled && highlight) Dimens.Rule else Dimens.Hairline,
                if (enabled && highlight) Tokens.Yellow else Tokens.Line,
                BunkerShapes.Square,
            )
            .clickable(enabled = a11yEnabled) { if (enabled) onClick() },
        contentAlignment = Alignment.Center,
    ) {
        val text = @Composable {
            Text(
                label,
                style = if (highlight) MaterialTheme.typography.titleSmall else MonoStyles.Large.copy(fontWeight = FontWeight.Bold),
                color = if (enabled) Tokens.Text else Tokens.TextDisabled,
                maxLines = 1,
                overflow = TextOverflow.Clip,
                modifier = Modifier.padding(vertical = Dimens.S2),
            )
        }
        if (secret != null) SecretContent(description = secret, content = text) else text()
    }
}

/**
 * Phrase slots in a compact grid: three columns, numbered down each column
 * (1-8, 9-16, 17-24 for 24 words), 36 dp per row. Tap one to (re)fill it
 * with the keyboard. The selected slot is highlighted and brought into view
 * when the grid scrolls. The slot labels stay accessible; the words in them
 * are [SecretContent].
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun WordSlots(labels: List<String>, words: List<String>, selected: Int, onSelect: (Int) -> Unit) {
    val columns = 3
    val rows = (labels.size + columns - 1) / columns
    val active = remember { BringIntoViewRequester() }
    LaunchedEffect(selected) { runCatching { active.bringIntoView() } }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        for (r in 0 until rows) {
            Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                for (c in 0 until columns) {
                    val i = c * rows + r
                    if (i >= labels.size) {
                        Spacer(Modifier.weight(1f))
                        continue
                    }
                    val on = i == selected
                    Row(
                        Modifier
                            .weight(1f)
                            .height(36.dp)
                            .then(if (on) Modifier.bringIntoViewRequester(active) else Modifier)
                            .background(if (on) Tokens.CautionContainer else Tokens.Plate, BunkerShapes.Square)
                            .border(if (on) Dimens.Rule else Dimens.Hairline, if (on) Tokens.Yellow else Tokens.Line, BunkerShapes.Square)
                            .clickable { onSelect(i) }
                            .padding(horizontal = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            labels[i],
                            color = if (on) Tokens.Yellow else Tokens.TextMuted,
                            style = MonoStyles.Small.copy(fontWeight = FontWeight.Bold, fontSize = 12.sp),
                            maxLines = 1,
                            modifier = Modifier.widthIn(min = 26.dp),
                        )
                        Spacer(Modifier.width(4.dp))
                        SecretContent(description = if (words[i].isEmpty()) "empty" else "filled, $SECRET_DESCRIPTION_LC") {
                            Text(
                                words[i],
                                style = MonoStyles.Small.copy(fontWeight = FontWeight.Bold, fontSize = 14.sp),
                                maxLines = 1,
                                overflow = TextOverflow.Clip,
                            )
                        }
                    }
                }
            }
        }
    }
}

/**
 * A compact single-row choice (word counts): 40 dp tall, square cells,
 * the chosen one yellow. Radio-button semantics, one group.
 */
@Composable
fun Segmented(options: List<String>, selected: Int, enabled: Boolean, onSelect: (Int) -> Unit) {
    Row(
        Modifier.fillMaxWidth().height(40.dp).border(Dimens.Hairline, Tokens.Line, BunkerShapes.Square).selectableGroup(),
    ) {
        options.forEachIndexed { i, label ->
            val on = i == selected
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .background(if (on) Tokens.Yellow else Tokens.Ink)
                    .border(Dimens.Hairline, if (on) Tokens.Yellow else Tokens.Line, BunkerShapes.Square)
                    .selectable(selected = on, enabled = enabled, role = Role.RadioButton) { onSelect(i) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label,
                    color = if (on) Tokens.Ink else if (enabled) Tokens.Text else Tokens.TextDisabled,
                    style = MaterialTheme.typography.labelMedium,
                )
            }
        }
    }
}

/**
 * The word-entry screen, laid out to fit a phone without page scrolling:
 * the top bar, one line of [intro] and the [header] (count selector,
 * progress, errors), the slot grid (the only part that scrolls, and only
 * when it must), and, pinned to the bottom above the system insets, the
 * keyboard and [action].
 */
@Composable
fun WordEntryPage(
    title: String,
    onBack: () -> Unit,
    intro: String,
    labels: List<String>,
    words: List<String>,
    selected: Int,
    onSelect: (Int) -> Unit,
    picker: WordPicker,
    enabled: Boolean,
    onWord: (String) -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
    header: @Composable ColumnScope.() -> Unit = {},
    action: @Composable ColumnScope.() -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        TopBar(title, onBack, actions)
        Column(Modifier.fillMaxWidth().padding(start = Dimens.Gutter, end = Dimens.Gutter, top = Dimens.S3)) {
            Text(intro, color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            header()
        }
        Column(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = Dimens.Gutter, vertical = Dimens.S3),
        ) {
            WordSlots(labels, words, selected, onSelect)
        }
        Column(Modifier.fillMaxWidth().background(Tokens.Ink)) {
            Rule()
            Column(Modifier.fillMaxWidth().padding(horizontal = Dimens.Gutter, vertical = Dimens.S3)) {
                WordKeyboard(picker, enabled, onWord)
                Spacer(Modifier.height(Dimens.S2))
                action()
            }
        }
    }
}
