package net.rotko.bunker.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import kotlinx.coroutines.delay
import net.rotko.bunker.Qr

/** Frame interval for animated UR codes. */
const val UR_FRAME_MS = 200L

/**
 * Dark modules on a light quiet zone even in the dark theme: many scanners
 * cannot read inverted codes. One pixel per module, scaled without filtering.
 */
private fun qrBitmap(text: String): ImageBitmap {
    val matrix = Qr.encode(text)
    val dark = Tokens.Background.toArgb()
    val light = Tokens.Text.toArgb()
    val w = matrix.width
    val h = matrix.height
    val pixels = IntArray(w * h) { i -> if (matrix.get(i % w, i / w)) dark else light }
    return Bitmap.createBitmap(pixels, w, h, Bitmap.Config.ARGB_8888).asImageBitmap()
}

/** A static QR of [text], exactly as given (case preserved). */
@Composable
fun QrCode(text: String, modifier: Modifier = Modifier) {
    val bitmap = remember(text) { qrBitmap(text) }
    Image(
        bitmap = bitmap,
        contentDescription = "QR code",
        filterQuality = FilterQuality.None,
        modifier = modifier.fillMaxWidth().aspectRatio(1f),
    )
}

/** Cycles a fixed list of UR parts (upper-cased for alphanumeric mode). */
@Composable
fun AnimatedUrParts(parts: List<String>, modifier: Modifier = Modifier) {
    var index by remember(parts) { mutableStateOf(0) }
    if (parts.size > 1) {
        LaunchedEffect(parts) {
            while (true) {
                delay(UR_FRAME_MS)
                index = (index + 1) % parts.size
            }
        }
    }
    QrCode(Qr.urForQr(parts[index.coerceIn(parts.indices)]), modifier)
}

/**
 * Pulls parts from [nextPart] (a UR fountain encoder) every frame when
 * [animated]. A null part (encoder already released) keeps the last one.
 */
@Composable
fun AnimatedUrSource(key: Any, animated: Boolean, nextPart: () -> String?, modifier: Modifier = Modifier) {
    var part by remember(key) { mutableStateOf(nextPart()) }
    if (animated) {
        LaunchedEffect(key) {
            while (true) {
                delay(UR_FRAME_MS)
                nextPart()?.let { part = it }
            }
        }
    }
    part?.let { QrCode(Qr.urForQr(it), modifier) }
}
