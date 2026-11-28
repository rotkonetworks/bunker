package net.rotko.bunker.ui

import android.content.pm.ActivityInfo
import android.graphics.Rect
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import net.rotko.bunker.WordPicker
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * What an accessibility service (or `uiautomator dump`) can read from the
 * screens that show secrets. Each test renders the shared composables the
 * secret screens draw with (WordGrid: create, reveal, SLIP-39 shares;
 * WordSlots + WordKeyboard: confirm, import, backup checks, share entry;
 * PassphraseKeyboard: SLIP-39 and Banana Split passphrases) and reads two
 * trees:
 *  - the Compose semantics tree, every property of every node;
 *  - the AccessibilityNodeInfo nodes the ComposeView's node provider hands
 *    out, which is what uiautomator and accessibility services receive.
 * Every fake secret word starts with "zq", which no UI text contains.
 */
@RunWith(RobolectricTestRunner::class)
// Tall screen: every key stays on screen, so performClick lands on it.
@Config(sdk = [35], qualifiers = "w411dp-h1600dp")
class SecretContentTest {
    val rule = createAndroidComposeRule<ComponentActivity>()

    /**
     * The host activity, registered with Robolectric's package manager
     * instead of the ui-test-manifest artifact, which would add an
     * activity to the debug APK.
     */
    private val hostActivity = object : ExternalResource() {
        override fun before() {
            val app = RuntimeEnvironment.getApplication()
            val info = ActivityInfo().apply {
                name = ComponentActivity::class.java.name
                packageName = app.packageName
            }
            shadowOf(app.packageManager).addOrUpdateActivity(info)
        }
    }

    @get:Rule
    val rules: RuleChain = RuleChain.outerRule(hostActivity).around(rule)

    private val marker = "zq"

    /** 2048 sorted a-z words, all starting with "zq", for a WordPicker. */
    private val fakeWords: List<String> = buildList {
        for (a in 'a'..'z') for (b in 'a'..'z') for (c in 'a'..'z') add("zq$a$b$c")
    }.take(WordPicker.WORD_COUNT)

    private val phrase = fakeWords.filterIndexed { i, _ -> i % 85 == 3 }.take(24)

    // ---- the tree readers ------------------------------------------------------------

    /**
     * Every property of every node of the merged semantics tree, as text: the
     * tree accessibility is built from. (The unmerged tree is a test-only view
     * that still lists the children of clearAndSetSemantics.)
     */
    private fun semanticsStrings(): List<String> {
        val out = mutableListOf<String>()
        fun walk(node: SemanticsNode) {
            for ((key, value) in node.config) out += "${key.name}=$value"
            node.children.forEach(::walk)
        }
        walk(rule.onRoot(useUnmergedTree = false).fetchSemanticsNode())
        return out
    }

    private fun composeView(): View {
        fun find(v: View): View? {
            if (v.javaClass.name == "androidx.compose.ui.platform.AndroidComposeView") return v
            if (v is ViewGroup) for (i in 0 until v.childCount) find(v.getChildAt(i))?.let { return it }
            return null
        }
        return requireNotNull(find(rule.activity.window.decorView)) { "no AndroidComposeView" }
    }

    /**
     * Every AccessibilityNodeInfo the ComposeView's provider returns. Virtual
     * view ids are semantics ids; every id up to well past the largest one in
     * the tree is asked for, so a node hidden from the semantics walk but
     * still served by the provider is caught too.
     */
    private fun accessibilityNodes(): List<AccessibilityNodeInfo> {
        rule.waitForIdle()
        val view = composeView()
        val provider = requireNotNull(view.accessibilityNodeProvider) { "no accessibility node provider" }
        var maxId = 0
        fun walk(node: SemanticsNode) {
            maxId = maxOf(maxId, node.id)
            node.children.forEach(::walk)
        }
        walk(rule.onRoot(useUnmergedTree = true).fetchSemanticsNode())
        val nodes = (listOf(View.NO_ID) + (0..maxId + 10_000)).mapNotNull { id ->
            rule.runOnUiThread { provider.createAccessibilityNodeInfo(id) }
        }
        // Unknown ids come back as empty, invisible nodes; real ones are visible.
        assertTrue("the provider served no nodes", nodes.count { it.isVisibleToUser } > 1)
        return nodes
    }

    private fun accessibilityStrings(): List<String> = accessibilityNodes().flatMap { info ->
        val extras = info.extras
        listOfNotNull(
            info.text, info.contentDescription, info.hintText, info.stateDescription,
            info.tooltipText, info.paneTitle, info.error, info.containerTitle,
        ).map { it.toString() } +
            info.toString() +
            extras.keySet().map { k -> "$k=${@Suppress("DEPRECATION") extras.get(k)}" }
    }

    private fun readable(): List<String> = semanticsStrings() + accessibilityStrings()

    private fun assertNoSecret(vararg secrets: String) {
        fun leaks(found: List<String>) =
            found.filter { s -> s.contains(marker) || secrets.any { it.isNotEmpty() && s.contains(it) } }
        val a11y = leaks(accessibilityStrings())
        val sem = leaks(semanticsStrings())
        assertTrue("secret text in AccessibilityNodeInfo: $a11y", a11y.isEmpty())
        assertTrue("secret text in the merged semantics tree: $sem", sem.isEmpty())
    }

    private fun assertReadable(text: String) {
        assertTrue("\"$text\" should stay accessible", readable().any { it.contains(text) })
    }

    // ---- negative control: the readers do see unprotected words ------------------------

    @Test
    fun readersSeeWordsThatAreNotWrapped() {
        rule.setContent { Column { phrase.forEach { Text(it) } } }
        assertTrue(semanticsStrings().any { it.contains(phrase[5]) })
        assertTrue(accessibilityStrings().any { it.contains(phrase[5]) })
    }

    // ---- recovery words: create, reveal, SLIP-39 shares ---------------------------------

    @Test
    fun wordGridHidesEveryWordButNotTheScreenAround() {
        rule.setContent {
            Column {
                Text("Your recovery phrase")
                AlertBox("Write these 24 words down", listOf("On paper, in order."))
                WordGrid(phrase)
                Button(onClick = {}) { Text("Hide the words") }
            }
        }
        assertNoSecret(*phrase.toTypedArray())
        assertReadable("Your recovery phrase")
        assertReadable("Write these 24 words down")
        assertReadable("Hide the words")
        assertReadable("24 words, $SECRET_DESCRIPTION_LC")
    }

    @Test
    fun slip39ShareGridIsHiddenToo() {
        val share = fakeWords.filterIndexed { i, _ -> i % 61 == 7 }.take(33)
        rule.setContent { WordGrid(share) }
        assertNoSecret(*share.toTypedArray())
        assertReadable("33 words, $SECRET_DESCRIPTION_LC")
    }

    // ---- word keyboard and slots: confirm, import, check, share entry -------------------

    @Test
    fun wordKeyboardHidesTypedLettersSuggestionsAndPickedWords() {
        val picker = WordPicker(fakeWords)
        val answers = mutableStateListOf("", "", "")
        var slot by mutableStateOf(0)
        rule.setContent {
            Column {
                Text("Check your backup")
                WordSlots(listOf("#3", "#9", "#17"), answers, slot) { slot = it }
                WordKeyboard(picker, enabled = true) { word ->
                    answers[slot] = word
                    slot = (slot + 1) % answers.size
                }
                Button(onClick = {}) { Text("Check and store") }
            }
        }
        assertNoSecret()
        assertReadable("Tap the first letters")

        // Type "zqb": the typed letters and the eight suggestions are on screen.
        listOf("z", "q", "b").forEach { rule.onNodeWithText(it).performClick() }
        rule.waitForIdle()
        assertNoSecret("zqb")
        assertReadable("Typed letters, $SECRET_DESCRIPTION_LC")
        assertReadable("Suggested word 1, $SECRET_DESCRIPTION_LC")

        // Pick the third suggestion; it lands in slot #3.
        rule.onAllNodesWithContentDescription("Suggested word 3", substring = true)[0].performClick()
        rule.waitForIdle()
        assertEquals("zqbac", answers[0])
        assertNoSecret("zqbac")
        assertReadable("#3")
        assertReadable("filled, $SECRET_DESCRIPTION_LC")
        assertReadable("Check and store")
        // Letter keys stay usable by screen-reader users.
        assertReadable("Tap the first letters")
    }

    @Test
    fun letterKeysLookTheSameToAccessibilityWhateverWasTyped() {
        val picker = WordPicker(fakeWords)
        var picked = ""
        rule.setContent { WordKeyboard(picker, enabled = true) { picked = it } }

        /**
         * Every visible node with its place, text, state and actions. Which
         * letter keys are enabled follows from the typed letters, so this
         * must not change with them (suggestions are hidden; their number
         * is the same here).
         */
        fun snapshot(): List<String> {
            val bounds = Rect()
            return accessibilityNodes().filter { it.isVisibleToUser }.map {
                it.getBoundsInScreen(bounds)
                "$bounds text=${it.text} desc=${it.contentDescription} enabled=${it.isEnabled} " +
                    "clickable=${it.isClickable} actions=${it.actionList.map { a -> a.id }.sorted()}"
            }.sorted()
        }
        fun clickableKeys() = accessibilityNodes().filter { it.isVisibleToUser && it.isClickable }

        // "zqa" leaves every letter possible; "zqd" (20 words) only "a".
        listOf("z", "q", "a").forEach { rule.onNodeWithText(it).performClick() }
        val afterZqa = snapshot()
        rule.onNodeWithText("⌫").performClick()
        rule.onNodeWithText("d").performClick()
        val afterZqd = snapshot()
        assertEquals(afterZqa, afterZqd)
        // 26 letters, backspace and the suggestions in view (one row, four
        // wide; the other four scroll sideways): all enabled to accessibility.
        assertEquals(26 + 1 + 4, clickableKeys().size)
        assertTrue(clickableKeys().all { it.isEnabled })

        // A dimmed key still does nothing: after "zqd" only "a" continues.
        rule.onNodeWithText("b").performClick()
        rule.onNodeWithText("a").performClick()
        rule.onAllNodesWithContentDescription("Suggested word 1", substring = true)[0].performClick()
        assertEquals("zqdaa", picked)
        assertNoSecret()
    }

    // ---- passphrase keyboard: SLIP-39 create/restore, Banana Split ----------------------

    @Test
    fun passphraseKeyboardHidesTheEchoAndItsLength() {
        var value by mutableStateOf("")
        rule.setContent {
            Column {
                Text("Passphrase")
                PassphraseKeyboard(value, enabled = true) { value = it }
            }
        }
        listOf("v", "x", "j", "k").forEach { rule.onNodeWithText(it).performClick() }
        rule.waitForIdle()
        assertEquals("vxjk", value)
        assertNoSecret("vxjk", "••••", "4 characters")

        rule.onNodeWithText("Show").performClick()
        rule.waitForIdle()
        assertNoSecret("vxjk", "4 characters")
        assertReadable("Passphrase, $SECRET_DESCRIPTION_LC")
        assertReadable("Hide")
    }

    // ---- API 34+: the hosting view is accessibility-data-sensitive while a secret shows ----

    @Test
    fun hostViewIsDataSensitiveOnlyWhileASecretIsShown() {
        var shown by mutableStateOf(true)
        var second by mutableStateOf(true)
        rule.setContent {
            Column {
                Text("Recovery phrase")
                if (shown) WordGrid(phrase)
                if (second) SecretContent { Text("zqsecond") }
            }
        }
        rule.waitForIdle()
        val view = composeView()
        assertTrue(view.isAccessibilityDataSensitive)

        // One of two secrets leaves: still sensitive.
        second = false
        rule.waitForIdle()
        assertTrue(view.isAccessibilityDataSensitive)

        shown = false
        rule.waitForIdle()
        assertFalse(view.isAccessibilityDataSensitive)
    }
}
