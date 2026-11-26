package net.rotko.bunker.ui

import android.os.Build
import android.view.View
import androidx.annotation.MainThread
import androidx.annotation.RequiresApi
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import java.util.WeakHashMap

/*
 * Secret text (recovery words, share words, passphrases) is drawn only
 * inside SecretContent. FLAG_SECURE stops screenshots but not the
 * accessibility tree: any accessibility service, and `uiautomator dump`,
 * reads every Text node. SecretContent removes its subtree from the
 * semantics tree, so the words never become accessibility nodes; the
 * headings, warnings and buttons around it stay accessible.
 *
 * Audit: every secret on screen must sit under a SecretContent.
 *   grep -rn "SecretContent" android/src/main
 */

/** What a screen reader hears in place of hidden secret text. */
const val SECRET_DESCRIPTION = "Hidden from accessibility services"

/** [SECRET_DESCRIPTION] for the end of a sentence: "Typed letters, hidden from ...". */
const val SECRET_DESCRIPTION_LC = "hidden from accessibility services"

/**
 * Draws [content] with no accessibility semantics of its own: its texts and
 * descriptions are replaced by [description]. While any SecretContent is on
 * screen, API 34+ also marks the hosting view accessibility-data-sensitive,
 * so only services declaring isAccessibilityTool may query it at all.
 */
@Composable
fun SecretContent(
    modifier: Modifier = Modifier,
    description: String = SECRET_DESCRIPTION,
    content: @Composable () -> Unit,
) {
    MarkViewDataSensitive()
    Box(modifier.clearAndSetSemantics { contentDescription = description }) { content() }
}

/** Holds the hosting view accessibility-data-sensitive while in composition (API 34+). */
@Composable
private fun MarkViewDataSensitive() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return
    val view = LocalView.current
    DisposableEffect(view) {
        SensitiveViews.acquire(view)
        onDispose { SensitiveViews.release(view) }
    }
}

/**
 * Reference count per view: a screen has several SecretContent blocks, and
 * the first one leaving must not clear the flag while others are still shown.
 * Composition effects run on the main thread.
 */
@RequiresApi(Build.VERSION_CODES.UPSIDE_DOWN_CAKE)
internal object SensitiveViews {
    private val holders = WeakHashMap<View, Int>()

    @MainThread
    fun acquire(view: View) {
        val n = holders[view] ?: 0
        holders[view] = n + 1
        if (n == 0) view.setAccessibilityDataSensitive(View.ACCESSIBILITY_DATA_SENSITIVE_YES)
    }

    @MainThread
    fun release(view: View) {
        val n = holders[view] ?: return
        if (n > 1) {
            holders[view] = n - 1
        } else {
            holders.remove(view)
            view.setAccessibilityDataSensitive(View.ACCESSIBILITY_DATA_SENSITIVE_AUTO)
        }
    }
}
