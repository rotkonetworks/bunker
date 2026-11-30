package net.rotko.bunker.ui

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.BuildConfig

/**
 * How to set a phone up for Bunker and use it, section by section. The same
 * text is docs/using.md; change both together.
 */
val GUIDE: List<Pair<String, List<String>>> = listOf(
    "What this is for" to listOf(
        "Bunker keeps keys on a phone that never talks to a network. Requests come in through the camera and signatures go out on the screen.",
        "No setup makes the risk zero. The steps below close every way we know of for a key to leave the phone. The last section lists what they do not cover.",
    ),
    "1. The phone" to listOf(
        "Use a phone that does nothing else. Factory reset it before you start.",
        "No SIM card. During setup, skip Wi-Fi and do not sign in to any account.",
        "Set a screen lock with a PIN or passphrase. Bunker's keys are tied to it: removing the lock or changing fingerprints locks the key sets out, and you then need your written backup.",
        "Turn on airplane mode, and turn off Wi-Fi, Bluetooth and NFC one by one. Airplane mode alone can leave some of them on.",
        "The badge at the top must read SEALED in green before any key is made.",
    ),
    "2. Installing without going online" to listOf(
        "On another computer, download the release and verify it: the signature over SHA256SUMS, the checksum of the APK, and the APK's signing certificate. The README's \"Verify a release\" has the commands and the values to compare.",
        "Move the APK to the phone by cable, never over a network. Either copy it with USB file transfer or a USB stick and open it in the Files app, or use adb install.",
        "adb needs USB debugging. Turn it off again right after, and choose \"Revoke USB debugging authorisations\" in Developer options. Bunker logs USB debugging whenever it finds it on.",
        "Install before any key exists. Install updates the same way. An update signed by anyone else will not install over the app.",
        "Use a release build for real funds. A debug build lets a computer with USB debugging read the app's files (the encrypted wallets and this log).",
    ),
    "3. Keys" to listOf(
        "Make the key set on this phone, after it is sealed and the badge is green.",
        "Write the recovery phrase or shares on paper. Do not photograph them, type them into another device, or store them in a password manager.",
        "Run \"Check my backup\" once the paper is written.",
        "A phrase that has ever been typed into an online device is not a cold key. Importing it here does not make it one.",
    ),
    "4. Connecting and signing" to listOf(
        "Pair with \"Connect a wallet or website\". \"One address\" gives a website a single address; \"Whole key set\" lets a wallet work out all of them.",
        "For every request, read the review on this phone: who is paid, how much, and what the call does. The phone decodes the request itself. Trust it over what the website or wallet shows.",
        "If Bunker refuses a request, it could not show all of it. Do not look for a way around; nothing was signed.",
        "Check every address in full, against a source you trust and not the screen that made the request. Look-alike addresses are made to match at the start and the end.",
    ),
    "5. The badge and the event log" to listOf(
        "Green SEALED: every radio and USB debugging are off now, and Bunker has never found it otherwise while a key set was on the phone. Being online before the first key set exists (installing by cable, setting the phone up) is recorded but does not count.",
        "Yellow WAS EXPOSED: sealed now, but the event log holds an exposure. Acknowledging it or clearing the log does not turn the badge green again.",
        "Red EXPOSED: a radio or USB debugging is on now.",
        "Tap the badge to open the log. Bunker can only see the radios while it is open, so open it before and after anything unusual happens to the phone.",
        "While the badge is red, adding a key set, showing the recovery phrase and approving a signature stop at a warning. Turn the radios off and go on, or type EXPOSED to go on anyway. Every override is written to the log and flagged.",
        "If the phone was exposed and you cannot say why, treat its keys as known to someone else: set up a clean phone, make a new key set there, and move the funds to it.",
    ),
    "6. What this does not cover" to listOf(
        "A phone whose system software was tampered with before or after you set it up.",
        "Someone who holds the unlocked phone, or who watches the screen or the paper while the phrase is shown.",
        "Approving a request without reading it. A compromised website can ask for anything; only the review stands between it and your funds.",
        "Exposure while Bunker is closed. The log records what Bunker saw, not everything that happened.",
        "Bugs in Bunker. It is early software and has not been audited.",
    ),
)

@Composable
fun GuideScreen(vm: AppViewModel) = GuideContent(debugBuild = BuildConfig.DEBUG, onBack = { vm.back() })

@Composable
fun GuideContent(debugBuild: Boolean, onBack: () -> Unit) {
    Page("Setup and use", onBack = onBack) {
        if (debugBuild) {
            Callout(
                "This is a debug build",
                listOf(
                    "A computer with USB debugging can read this app's files: the encrypted wallets and the event log. " +
                        "Use it for testing only. For real funds, install a verified release build.",
                ),
                CalloutTone.Caution,
            )
            Spacer(Modifier.height(Dimens.S2))
        }
        GUIDE.forEachIndexed { i, (title, items) ->
            SectionHeader(title, top = if (i == 0 && !debugBuild) Dimens.S2 else Dimens.S8)
            Spacer(Modifier.height(Dimens.S2))
            items.forEach { item ->
                Row(Modifier.padding(vertical = Dimens.S2)) {
                    Text("—", color = Tokens.Yellow, style = MaterialTheme.typography.bodyMedium)
                    Spacer(Modifier.width(Dimens.S3))
                    Text(item, color = Tokens.Text, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
        Spacer(Modifier.height(Dimens.S6))
    }
}
