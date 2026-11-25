package net.rotko.bigner.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/**
 * Every colour the app draws with. Base values come from BNB Chain's brand
 * page (#F0B90B yellow, #0B0E11 near-black, white); the rest are derived
 * shades. No other file constructs a Color.
 */
object Tokens {
    val Yellow = Color(0xFFF0B90B)
    val YellowPressed = Color(0xFFC99A09)
    val YellowMuted = Color(0xFF3A3016)

    val Background = Color(0xFF0B0E11)
    val Surface = Color(0xFF14181D)
    val SurfaceRaised = Color(0xFF1E2329)
    val Outline = Color(0xFF2B3139)

    val Text = Color(0xFFFFFFFF)
    val TextMuted = Color(0xFF9AA0A8)
    val OnYellow = Color(0xFF0B0E11)

    val Error = Color(0xFFF6465D)
    val ErrorContainer = Color(0xFF3B1A20)
    val Ok = Color(0xFF2EBD85)
}

private val BignerScheme = darkColorScheme(
    primary = Tokens.Yellow,
    onPrimary = Tokens.OnYellow,
    primaryContainer = Tokens.YellowMuted,
    onPrimaryContainer = Tokens.Yellow,
    secondary = Tokens.Yellow,
    onSecondary = Tokens.OnYellow,
    background = Tokens.Background,
    onBackground = Tokens.Text,
    surface = Tokens.Background,
    onSurface = Tokens.Text,
    surfaceVariant = Tokens.Surface,
    onSurfaceVariant = Tokens.TextMuted,
    surfaceContainer = Tokens.Surface,
    surfaceContainerHigh = Tokens.SurfaceRaised,
    outline = Tokens.Outline,
    outlineVariant = Tokens.Outline,
    error = Tokens.Error,
    onError = Tokens.Text,
    errorContainer = Tokens.ErrorContainer,
    onErrorContainer = Tokens.Error,
)

/** Dark-only: a signer has no reason to follow the system light theme. */
@Composable
fun BignerTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = BignerScheme, content = content)
}
