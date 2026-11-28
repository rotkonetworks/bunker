package net.rotko.bunker.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.material3.TextButton as M3TextButton

/*
 * Bunker's buttons, after the site's .btn: square, a 2 dp border, bold
 * label, at least 52 dp tall. Primary is yellow with a hard offset shadow
 * that the button sinks into when pressed; ghost is the border only;
 * danger is the primary in red. Material's buttons are not used (their
 * shape is a pill that the theme cannot change).
 */

private enum class ButtonKind { Primary, Ghost, Danger, GhostDanger }

@Composable
private fun BunkerButton(
    kind: ButtonKind,
    onClick: () -> Unit,
    modifier: Modifier,
    enabled: Boolean,
    content: @Composable RowScope.() -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val (fill, ink, border, shadow) = when {
        !enabled -> listOf(Tokens.Plate, Tokens.TextDisabled, Tokens.Line, Color.Transparent)
        kind == ButtonKind.Primary -> listOf(Tokens.Yellow, Tokens.Ink, Tokens.Yellow, Tokens.YellowShadow)
        kind == ButtonKind.Danger -> listOf(Tokens.Danger, Tokens.Ink, Tokens.Danger, Tokens.DangerShadow)
        kind == ButtonKind.GhostDanger -> listOf(Color.Transparent, Tokens.Danger, Tokens.Danger, Color.Transparent)
        else -> listOf(Color.Transparent, Tokens.Text, Tokens.Yellow, Color.Transparent)
    }
    val raised = shadow != Color.Transparent
    // Pressed: the button moves into its shadow, as on the site.
    val shift: Dp = if (raised && pressed) 2.dp else 0.dp
    val shadowOffset: Dp = if (pressed) Dimens.ShadowOffset - 2.dp else Dimens.ShadowOffset
    Box(
        modifier
            .heightIn(min = Dimens.Button)
            .offset(shift, shift)
            .drawBehind {
                if (raised) {
                    val o = (shadowOffset - shift).toPx()
                    drawRect(shadow, topLeft = Offset(o, o), size = size)
                }
            }
            .background(fill, BunkerShapes.Square)
            .border(Dimens.Rule, border, BunkerShapes.Square)
            .clickable(
                interactionSource = interaction,
                indication = if (kind == ButtonKind.Ghost || kind == ButtonKind.GhostDanger) androidx.compose.material3.ripple() else null,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            )
            .padding(horizontal = Dimens.S5, vertical = Dimens.S3),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides ink) {
            ProvideTextStyle(MaterialTheme.typography.labelLarge.copy(color = ink)) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(Dimens.S2, Alignment.CenterHorizontally),
                    verticalAlignment = Alignment.CenterVertically,
                    content = content,
                )
            }
        }
    }
}

/** Primary action: yellow, ink label, hard shadow. One per screen. */
@Composable
fun Button(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) =
    BunkerButton(ButtonKind.Primary, onClick, modifier, enabled, content)

/** Secondary action: yellow border, paper label, no fill ("ghost"). */
@Composable
fun OutlinedButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) =
    BunkerButton(ButtonKind.Ghost, onClick, modifier, enabled, content)

/** Destructive action: red fill, ink label (7.1:1), dark red shadow. */
@Composable
fun DangerButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) =
    BunkerButton(ButtonKind.Danger, onClick, modifier, enabled, content)

/** A destructive secondary action: red border and label, no fill. */
@Composable
fun DangerOutlinedButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) =
    BunkerButton(ButtonKind.GhostDanger, onClick, modifier, enabled, content)

/** A text-only action (Show / Hide): yellow label, square, 48 dp touch target. */
@Composable
fun TextButton(onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable RowScope.() -> Unit) =
    M3TextButton(
        onClick = onClick,
        modifier = modifier.heightIn(min = Dimens.Touch),
        enabled = enabled,
        shape = BunkerShapes.Square,
        content = content,
    )

/**
 * On/off switch drawn square: a 2 dp frame with a square knob, yellow when
 * on. Toggleable with the Switch role, so accessibility reads it as a switch.
 */
@Composable
fun Switch(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier) {
    Box(
        modifier
            .size(width = 56.dp, height = Dimens.Touch)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onCheckedChange),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .size(width = 52.dp, height = 28.dp)
                .background(if (checked) Tokens.Yellow else Tokens.Ink, BunkerShapes.Square)
                .border(Dimens.Rule, if (checked) Tokens.Yellow else Tokens.TextMuted, BunkerShapes.Square)
                .padding(4.dp),
            contentAlignment = if (checked) Alignment.CenterEnd else Alignment.CenterStart,
        ) {
            Box(Modifier.size(20.dp).background(if (checked) Tokens.Ink else Tokens.TextMuted, BunkerShapes.Square))
        }
    }
}

/** A square progress bar: yellow fill on a plate, no rounded caps. */
@Composable
fun ProgressBar(progress: Float, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(8.dp).background(Tokens.Plate)) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(progress.coerceIn(0f, 1f)).background(Tokens.Yellow))
    }
}

/** Indeterminate progress, square ends (Material's, with its caps and gap removed). */
@Composable
fun BusyBar(modifier: Modifier = Modifier) {
    androidx.compose.material3.LinearProgressIndicator(
        modifier = modifier.fillMaxWidth().height(8.dp),
        color = Tokens.Yellow,
        trackColor = Tokens.Plate,
        strokeCap = androidx.compose.ui.graphics.StrokeCap.Butt,
        gapSize = 0.dp,
    )
}
