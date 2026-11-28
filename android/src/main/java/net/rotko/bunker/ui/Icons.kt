package net.rotko.bunker.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.unit.dp

/**
 * The few line icons the chrome needs, drawn here on a 24-unit grid (no icon
 * library). Square caps and mitred joins, to match the square corners.
 * Tinted by the Icon that draws them.
 */
object BunkerIcons {
    private fun icon(name: String, block: PathBuilder.() -> Unit): ImageVector =
        ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).addPath(
            pathData = PathBuilder().apply(block).nodes,
            fill = null,
            stroke = SolidColor(Color.White),
            strokeLineWidth = 2f,
            strokeLineCap = StrokeCap.Square,
            strokeLineJoin = StrokeJoin.Miter,
        ).build()

    /** Key sets: a key. */
    val Keys: ImageVector = icon("keys") {
        // Bow (a square ring) and blade with two teeth.
        moveTo(3f, 8f); lineTo(9f, 8f); lineTo(9f, 14f); lineTo(3f, 14f); close()
        moveTo(9f, 11f); lineTo(21f, 11f)
        moveTo(17f, 11f); lineTo(17f, 15f)
        moveTo(20f, 11f); lineTo(20f, 14f)
    }

    /** Scan: viewfinder corners with a slot. */
    val Scan: ImageVector = icon("scan") {
        moveTo(3f, 8f); lineTo(3f, 3f); lineTo(8f, 3f)
        moveTo(16f, 3f); lineTo(21f, 3f); lineTo(21f, 8f)
        moveTo(21f, 16f); lineTo(21f, 21f); lineTo(16f, 21f)
        moveTo(8f, 21f); lineTo(3f, 21f); lineTo(3f, 16f)
        moveTo(7f, 12f); lineTo(17f, 12f)
    }

    /** Settings: three sliders. */
    val Settings: ImageVector = icon("settings") {
        moveTo(3f, 6f); lineTo(21f, 6f)
        moveTo(3f, 12f); lineTo(21f, 12f)
        moveTo(3f, 18f); lineTo(21f, 18f)
        moveTo(8f, 4f); lineTo(8f, 8f)
        moveTo(15f, 10f); lineTo(15f, 14f)
        moveTo(6f, 16f); lineTo(6f, 20f)
    }

    val Back: ImageVector = icon("back") {
        moveTo(15f, 5f); lineTo(8f, 12f); lineTo(15f, 19f)
    }

    val Add: ImageVector = icon("add") {
        moveTo(12f, 4f); lineTo(12f, 20f)
        moveTo(4f, 12f); lineTo(20f, 12f)
    }

    val Chevron: ImageVector = icon("chevron") {
        moveTo(9f, 5f); lineTo(16f, 12f); lineTo(9f, 19f)
    }

    val ChevronDown: ImageVector = icon("chevron-down") {
        moveTo(5f, 9f); lineTo(12f, 16f); lineTo(19f, 9f)
    }

    val ChevronUp: ImageVector = icon("chevron-up") {
        moveTo(5f, 15f); lineTo(12f, 8f); lineTo(19f, 15f)
    }

    /** Warning: a triangle with a bar and a dot. */
    val Warning: ImageVector = icon("warning") {
        moveTo(12f, 3f); lineTo(22f, 20f); lineTo(2f, 20f); close()
        moveTo(12f, 9f); lineTo(12f, 14f)
        moveTo(12f, 17f); lineTo(12f, 17.5f)
    }

    /** Information: a square with an i. */
    val Info: ImageVector = icon("info") {
        moveTo(3f, 3f); lineTo(21f, 3f); lineTo(21f, 21f); lineTo(3f, 21f); close()
        moveTo(12f, 10f); lineTo(12f, 17f)
        moveTo(12f, 7f); lineTo(12f, 7.5f)
    }

    val Check: ImageVector = icon("check") {
        moveTo(4f, 12f); lineTo(9f, 17f); lineTo(20f, 6f)
    }

    /** Backspace: a key cap pointing left with an x. */
    val Backspace: ImageVector = icon("backspace") {
        moveTo(8f, 5f); lineTo(21f, 5f); lineTo(21f, 19f); lineTo(8f, 19f); lineTo(2f, 12f); close()
        moveTo(11f, 9f); lineTo(17f, 15f)
        moveTo(17f, 9f); lineTo(11f, 15f)
    }
}
