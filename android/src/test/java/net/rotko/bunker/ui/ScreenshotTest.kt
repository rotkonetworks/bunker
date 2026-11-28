package net.rotko.bunker.ui

import android.content.pm.ActivityInfo
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import com.github.takahirom.roborazzi.captureRoboImage
import net.rotko.bunker.AirGapStatus
import net.rotko.bunker.WordPicker
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every main screen, drawn on the JVM from fake state (see [Fixtures]) at
 * 412 x 915 dp. The phone itself blocks screenshots (FLAG_SECURE), so this is
 * how the UI is looked at during design work.
 *
 * Each test always composes its screen, so `testDebugUnitTest` catches a
 * screen that crashes. PNGs are written only on request:
 *   ./gradlew :android:testDebugUnitTest --tests '*ScreenshotTest*' -Proborazzi.record=true
 * into android/build/outputs/roborazzi/. Nothing is compared, so font
 * rendering differences between machines cannot fail CI.
 *
 * `_full` variants use a tall window so a whole scrolling screen fits in one
 * image; `_large_font` variants render at 1.3x font scale.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w412dp-h915dp-xhdpi")
class ScreenshotTest {
    val rule = createAndroidComposeRule<ComponentActivity>()

    /** The host activity, registered as in SecretContentTest (no ui-test-manifest in the APK). */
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

    private fun tall() = RuntimeEnvironment.setQualifiers("+h2600dp")

    private fun largeFont() = RuntimeEnvironment.setFontScale(1.3f)

    /** Draws [content] as the app does: theme, air-gap state, testnet strip, bottom bar. */
    private fun show(
        name: String,
        tab: Tab? = null,
        testnet: Boolean = false,
        airGap: AirGapStatus = Fixtures.sealed,
        before: () -> Unit = {},
        content: @Composable () -> Unit,
    ) {
        rule.setContent {
            BunkerTheme {
                CompositionLocalProvider(LocalAirGapStatus provides airGap) {
                    BunkerFrame(testnet = testnet, tab = tab, onTab = {}, content = content)
                }
            }
        }
        before()
        rule.waitForIdle()
        rule.onRoot().captureRoboImage("$name.png")
    }

    // ---- key sets ----------------------------------------------------------------------

    @Test fun keySetsEmpty() = show("01_keysets_empty", Tab.KeySets) {
        KeySetsContent(emptyList(), null, null, {}, {})
    }

    @Test fun keySetsOne() = show("02_keysets_one", Tab.KeySets) {
        KeySetsContent(listOf(Fixtures.main), null, null, {}, {})
    }

    @Test fun keySetsThree() = show("03_keysets_three", Tab.KeySets) {
        KeySetsContent(listOf(Fixtures.main, Fixtures.vault, Fixtures.notLoaded), null, null, {}, {})
    }

    @Test fun keySetsExposed() = show("03b_keysets_exposed", Tab.KeySets, airGap = Fixtures.exposed) {
        KeySetsContent(listOf(Fixtures.main, Fixtures.vault, Fixtures.lockedOut), null, null, {}, {})
    }

    @Test fun keySetsLargeFont() {
        largeFont()
        show("03c_keysets_large_font", Tab.KeySets) {
            KeySetsContent(listOf(Fixtures.main, Fixtures.vault, Fixtures.notLoaded), null, null, {}, {})
        }
    }

    @Test fun keySetDetail() = show("04_keyset_detail", Tab.KeySets) { detail() }

    @Test fun keySetDetailFull() {
        tall()
        show("04b_keyset_detail_full", Tab.KeySets) { detail() }
    }

    @Composable
    private fun detail() = KeySetDetailContent(
        Fixtures.main, "StrongBox", busy = false, error = null,
        onBack = {}, onUnlock = {}, onPair = {}, onReveal = {}, onCheckBackup = {}, onRename = { _, _ -> true }, onDelete = {},
    )

    @Test fun addKeySet() = show("05_add_keyset") { AddKeySetContent("Savings", null, {}, { _, _ -> }) }

    // ---- secrets (fake words) -------------------------------------------------------------

    @Test fun createWords() = show("06_create_words") {
        CreateWordsContent(Fixtures.fakePhrase, shown = true, {}, {}, {}, {})
    }

    @Test fun createWordsHidden() = show("06b_create_words_hidden") {
        CreateWordsContent(Fixtures.fakePhrase, shown = false, {}, {}, {}, {})
    }

    @Test fun importKeyboard() {
        // Tall: the keyboard sits below the 24 slots, and a tap must land on screen.
        RuntimeEnvironment.setQualifiers("+h1500dp")
        val picker = WordPicker(Fixtures.fakeWordlist)
        show("07_import_keyboard_full", before = {
            // Type "ba" so the keyboard shows its suggestions.
            rule.onAllNodesWithText("b").onFirst().performClick()
            rule.onAllNodesWithText("a").onFirst().performClick()
        }) {
            ImportContent(picker, busy = false, error = null, onBack = {}, onImport = {})
        }
    }

    @Test fun slip39Setup() = show("08_slip39_setup") { Slip39SetupContent(false, null, {}, { _, _, _ -> }) }

    @Test fun slip39Passphrase() {
        RuntimeEnvironment.setQualifiers("+h1700dp")
        show("08c_slip39_passphrase_full", before = {
            rule.onNode(isToggleable()).performClick()
            rule.onAllNodesWithText("q").onFirst().performClick()
            rule.onAllNodesWithText("w").onFirst().performClick()
        }) { Slip39SetupContent(false, null, {}, { _, _, _ -> }) }
    }

    @Test fun deleteKeySet() {
        tall()
        show("19_delete_keyset_full") { DeleteKeySetContent(Fixtures.main, false, null, {}, {}) }
    }

    @Test fun wipe() = show("20_wipe") { WipeContent({}, {}) }

    @Test fun pairing() {
        tall()
        show("21_pairing_full", Tab.KeySets) { PairingContent(Fixtures.main) {} }
    }

    @Test fun slip39SetupFull() {
        tall()
        show("08b_slip39_setup_full") { Slip39SetupContent(false, null, {}, { _, _, _ -> }) }
    }

    // ---- signing ---------------------------------------------------------------------------

    @Composable
    private fun fakeCamera(modifier: Modifier) = Box(modifier.background(Tokens.Surface))

    @Test fun scan() = show("09_scan", Tab.Scan) {
        ScanContent(true, false, {}, ScanState.Waiting, {}, {}) { fakeCamera(it) }
    }

    @Test fun scanProgress() = show("09b_scan_progress", Tab.Scan) {
        ScanContent(true, false, {}, ScanState.Progress(7, 12), {}, {}) { fakeCamera(it) }
    }

    @Test fun scanRefused() = show("09c_scan_refused", Tab.Scan) {
        ScanContent(true, false, {}, ScanState.Refused("Not a transaction request: ur:crypto-account."), {}, {}) { fakeCamera(it) }
    }

    @Composable
    private fun review(
        review: uniffi.bunker_core.TxReview?,
        refusal: String? = null,
        fix: Boolean? = null,
    ) = ReviewContent(review, refusal, fix, Fixtures.mainRef, false, null, {}, {}, {}, {})

    @Test fun reviewTransfer() = show("10_review_transfer") { review(Fixtures.transfer) }

    @Test fun reviewTransferFull() {
        tall()
        show("10b_review_transfer_full") { review(Fixtures.transfer) }
    }

    @Test fun reviewTransferLargeFont() {
        largeFont()
        show("10c_review_transfer_large_font") { review(Fixtures.transfer) }
    }

    @Test fun reviewSwap() = show("11_review_swap") { review(Fixtures.simpleSwap) }

    @Test fun reviewSwapFull() {
        tall()
        show("11b_review_swap_full") { review(Fixtures.simpleSwap) }
    }

    @Test fun reviewSwapSteps() = show("11c_review_swap_steps") { review(Fixtures.swap) }

    @Test fun reviewSwapStepsFull() {
        RuntimeEnvironment.setQualifiers("+h4200dp")
        show("11d_review_swap_steps_full") { review(Fixtures.swap) }
    }

    @Test fun reviewPermit() = show("12_review_permit") { review(Fixtures.permit) }

    @Test fun reviewPermitFull() {
        tall()
        show("12b_review_permit_full") { review(Fixtures.permit) }
    }

    @Test fun reviewTestnet() = show("13_review_testnet", testnet = true) { review(Fixtures.testnetSwap) }

    @Test fun reviewRefusal() = show("14_review_refusal") { review(null, Fixtures.refusal) }

    @Test fun reviewTestnetPrompt() = show("15_review_testnet_prompt") { review(null, Fixtures.testnetRefusal, fix = true) }

    @Test fun signed() = show("16_signed") {
        SignedContent(qr = { QrCode(Fixtures.signatureUr, it) }, onDone = {})
    }

    // ---- settings ----------------------------------------------------------------------------

    @Composable
    private fun settings() = SettingsContent(
        testnet = false,
        onTestnet = {},
        tokenLists = { TokenListSettingsContent(true, mapOf(56L to Fixtures.tokenList), emptyList(), {}, {}) },
        keySetCount = 2,
        canWipe = true,
        onWipe = {},
        error = null,
        appVersion = "0.1.2",
        core = Result.success("bunker_core 0.1.2"),
    )

    @Test fun settingsScreen() = show("17_settings", Tab.Settings) { settings() }

    @Test fun about() {
        tall()
        show("18_settings_about_full", Tab.Settings) { settings() }
    }
}
