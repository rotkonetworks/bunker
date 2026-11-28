package net.rotko.bunker.ui

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import net.rotko.bunker.R

/*
 * The design tokens: the one place colours, type, spacing and shapes are
 * defined. They follow bunker.rotko.net (docs/design.md): near-black ink,
 * BNB yellow, warm "paper" text, poured-concrete tones, square corners,
 * hairlines and hazard stripes. No other file constructs a Color, a
 * corner shape or a font.
 */

/**
 * Colours, with the website's names in brackets. Contrast against [Ink]
 * (WCAG): Text 16.8, TextMuted 10.9, Yellow 10.7, Danger 7.1, Ok 10.5; ink on
 * Yellow, Danger or Ok 10.7 / 7.1 / 10.5. Body text is AAA everywhere.
 */
object Tokens {
    /** BNB Chain yellow (bnb): primary actions, kickers, amounts, focus. */
    val Yellow = Color(0xFFF0B90B)
    /** Hard offset shadow under the primary button (site: #6B5200). */
    val YellowShadow = Color(0xFF6B5200)
    /** Behind a yellow-barred caution callout. */
    val CautionContainer = Color(0xFF2A2410)

    /** Page background (ink). Also the text colour on yellow, danger and ok fills. */
    val Ink = Color(0xFF0B0E11)
    /** Poured-concrete sections: page headers, the top of a review (ink2). */
    val Concrete = Color(0xFF14181D)
    /** Steel plates: the signing-with block, QR plates, keyboard keys (ink3). */
    val Plate = Color(0xFF1E242B)
    /** Borders and hairlines (line). */
    val Line = Color(0xFF2E353D)
    /** Bolt heads in a plate's corners. */
    val Bolt = Color(0xFF4A525C)

    /** Body text (paper): warm off-white, never pure white. */
    val Text = Color(0xFFF3EFE4)
    /** Secondary text (muted), 10.9:1 on ink. */
    val TextMuted = Color(0xFFC8C2B4)
    /** Disabled keys and buttons only (exempt from contrast rules). */
    val TextDisabled = Color(0xFF6B7079)

    /** Errors, Exposed, Wipe (danger). */
    val Danger = Color(0xFFFF6B7D)
    /** Behind a danger callout (warn). */
    val DangerContainer = Color(0xFF3A1219)
    /** Text in a danger callout, 12.3:1 on [DangerContainer]. */
    val OnDangerContainer = Color(0xFFFFD5DB)
    /** Hard offset shadow under the danger button. */
    val DangerShadow = Color(0xFF6E1A26)

    /** Sealed, checks that passed (ok). */
    val Ok = Color(0xFF5BD68A)

    /** QR codes are black on pure white, whatever the theme. */
    val QrPaper = Color(0xFFFFFFFF)

    // Older names, kept so every screen reads the same tokens.
    val Background = Ink
    val Surface = Concrete
    val OnYellow = Ink
    val Error = Danger
    val ErrorContainer = DangerContainer
    val Divider = Line
}

/** Square corners everywhere: rows, plates, buttons, fields, chips, keys, dialogs. */
object BunkerShapes {
    val Square = RoundedCornerShape(0.dp)
}

/** Spacing on a 4 dp grid, and fixed sizes. */
object Dimens {
    val S1 = 4.dp
    val S2 = 8.dp
    val S3 = 12.dp
    val S4 = 16.dp
    val S5 = 20.dp
    val S6 = 24.dp
    val S8 = 32.dp
    val S10 = 40.dp

    /** Side gutter of every page. */
    val Gutter = 16.dp
    val RowVertical = 14.dp
    val TopBar = 56.dp
    val BottomBar = 64.dp
    /** Buttons: 52 dp (the site's 3.25 rem). */
    val Button = 52.dp
    /** Minimum touch target. */
    val Touch = 48.dp
    /** Between list rows. */
    val Hairline = 1.dp
    /** Plate borders, the top bar and bottom bar rules, button borders. */
    val Rule = 2.dp
    /** The hard shadow under primary and danger buttons. */
    val ShadowOffset = 4.dp
    /** The bar left of a callout. */
    val CalloutBar = 5.dp
    /** Height of a hazard-stripe divider. */
    val Hazard = 12.dp
}

/** Bundled typefaces (SIL OFL 1.1, see NOTICE). */
object BunkerFonts {
    /** Atkinson Hyperlegible: all UI text. Ships 400 and 700 only. */
    val Sans = FontFamily(
        Font(R.font.atkinson_hyperlegible_regular, FontWeight.Normal),
        Font(R.font.atkinson_hyperlegible_bold, FontWeight.Bold),
    )
    /** JetBrains Mono: addresses, hashes, kickers, chips, keyboard keys. */
    val Mono = FontFamily(
        Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
        Font(R.font.jetbrains_mono_bold, FontWeight.Bold),
    )
    /** Big Shoulders Stencil Display Black: one hero line per screen at most, as on the site. */
    val Stencil = FontFamily(Font(R.font.big_shoulders_stencil_display_black, FontWeight.Black))
}

private fun sans(size: Int, weight: FontWeight = FontWeight.Normal, line: Double = 1.45, tracking: TextUnit = 0.sp) =
    TextStyle(fontFamily = BunkerFonts.Sans, fontSize = size.sp, fontWeight = weight, lineHeight = line.em, letterSpacing = tracking)

/**
 * Bunker's type scale (sp, so it follows the system font size). Headings
 * are Atkinson bold with the site's tight leading and -0.01 em tracking;
 * body is regular at 1.45. Only two weights exist: regular and bold.
 */
private val BunkerTypography = Typography(
    displayLarge = TextStyle(fontFamily = BunkerFonts.Stencil, fontWeight = FontWeight.Black, fontSize = 56.sp, lineHeight = 0.95.em, letterSpacing = 0.01.em),
    displayMedium = TextStyle(fontFamily = BunkerFonts.Stencil, fontWeight = FontWeight.Black, fontSize = 44.sp, lineHeight = 0.95.em, letterSpacing = 0.01.em),
    displaySmall = TextStyle(fontFamily = BunkerFonts.Stencil, fontWeight = FontWeight.Black, fontSize = 36.sp, lineHeight = 0.95.em, letterSpacing = 0.01.em),
    headlineLarge = sans(32, FontWeight.Bold, 1.15, (-0.01).em),
    headlineMedium = sans(28, FontWeight.Bold, 1.15, (-0.01).em),
    headlineSmall = sans(24, FontWeight.Bold, 1.15, (-0.01).em),
    titleLarge = sans(20, FontWeight.Bold, 1.2),
    titleMedium = sans(18, FontWeight.Bold, 1.25),
    titleSmall = sans(16, FontWeight.Bold, 1.3),
    bodyLarge = sans(17),
    bodyMedium = sans(15),
    bodySmall = sans(13, line = 1.4),
    labelLarge = sans(17, FontWeight.Bold, 1.2),
    labelMedium = TextStyle(fontFamily = BunkerFonts.Mono, fontWeight = FontWeight.Bold, fontSize = 13.sp, lineHeight = 1.3.em, letterSpacing = 0.08.em),
    labelSmall = TextStyle(fontFamily = BunkerFonts.Mono, fontWeight = FontWeight.Bold, fontSize = 12.sp, lineHeight = 1.3.em, letterSpacing = 0.06.em),
)

/** Monospace text styles for values: addresses, hashes, fingerprints. */
object MonoStyles {
    val Large = TextStyle(fontFamily = BunkerFonts.Mono, fontSize = 17.sp, lineHeight = 1.45.em)
    val Medium = TextStyle(fontFamily = BunkerFonts.Mono, fontSize = 15.sp, lineHeight = 1.45.em)
    val Small = TextStyle(fontFamily = BunkerFonts.Mono, fontSize = 13.sp, lineHeight = 1.45.em)
}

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
    onPrimary = Tokens.Ink,
    primaryContainer = Tokens.CautionContainer,
    onPrimaryContainer = Tokens.Yellow,
    secondary = Tokens.Yellow,
    onSecondary = Tokens.Ink,
    background = Tokens.Ink,
    onBackground = Tokens.Text,
    surface = Tokens.Ink,
    onSurface = Tokens.Text,
    surfaceVariant = Tokens.Plate,
    onSurfaceVariant = Tokens.TextMuted,
    surfaceContainer = Tokens.Concrete,
    surfaceContainerHigh = Tokens.Plate,
    surfaceContainerHighest = Tokens.Plate,
    outline = Tokens.Line,
    outlineVariant = Tokens.Line,
    error = Tokens.Danger,
    onError = Tokens.Ink,
    errorContainer = Tokens.DangerContainer,
    onErrorContainer = Tokens.OnDangerContainer,
)

/** Dark-only: a signer has no reason to follow the system light theme. */
@Composable
fun BunkerTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = BunkerScheme, typography = BunkerTypography, shapes = BunkerMaterialShapes, content = content)
}
