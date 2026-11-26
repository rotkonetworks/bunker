package net.rotko.bunker.ui

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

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

    /** Hairline between list rows and above the bottom bar. */
    val Divider = Outline
}

/**
 * Corner radii. Square, or nearly: 0 dp for rows, cards, banners, buttons,
 * fields, dialogs and QR frames, 2 dp at most for small controls. No other
 * file constructs a corner shape.
 */
object BunkerShapes {
    val Square = RoundedCornerShape(0.dp)
    /** The most rounding anything gets: keyboard keys and chips. */
    val Small = RoundedCornerShape(2.dp)
}

/** Spacing and sizes, so every screen has the same density. */
object Dimens {
    val Gutter = 16.dp
    val RowVertical = 14.dp
    val TopBar = 56.dp
    val BottomBar = 64.dp
    val Button = 48.dp
    val Hairline = 1.dp
}

private fun type(size: Int, weight: FontWeight = FontWeight.Normal, line: Double = 1.35) =
    TextStyle(fontSize = size.sp, fontWeight = weight, lineHeight = line.em)

/**
 * Bunker's type scale on the system font stack (no bundled fonts): titles
 * 30/24/21/17 sp, labels 16/14/12, body 16/14/12. Size and muted colour
 * carry the levels; weight stays at regular to semibold.
 */
private val BunkerTypography = Typography(
    headlineLarge = type(30, FontWeight.SemiBold, 1.2),
    headlineMedium = type(30, FontWeight.SemiBold, 1.2),
    headlineSmall = type(24, FontWeight.SemiBold, 1.25),
    titleLarge = type(21, FontWeight.SemiBold, 1.25),
    titleMedium = type(17, FontWeight.Medium, 1.3),
    titleSmall = type(16, FontWeight.Medium),
    bodyLarge = type(16),
    bodyMedium = type(14),
    bodySmall = type(12),
    labelLarge = type(16, FontWeight.Medium, 1.2),
    labelMedium = type(14, FontWeight.Medium, 1.2),
    labelSmall = type(12, FontWeight.Medium, 1.2),
)

/** Material's own shape slots, squared: fields, menus and dialogs read them. */
private val BunkerMaterialShapes = Shapes(
    extraSmall = BunkerShapes.Square,
    small = BunkerShapes.Square,
    medium = BunkerShapes.Square,
    large = BunkerShapes.Square,
    extraLarge = BunkerShapes.Square,
)

private val BunkerScheme = darkColorScheme(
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
fun BunkerTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = BunkerScheme, typography = BunkerTypography, shapes = BunkerMaterialShapes, content = content)
}
