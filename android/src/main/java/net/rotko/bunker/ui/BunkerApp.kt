package net.rotko.bunker.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.KeySet
import net.rotko.bunker.Screen

/** The tab a screen belongs to, or null for flow and secret screens, which get no bottom bar. */
private fun tabOf(screen: Screen): Tab? = when (screen) {
    Screen.KeySets, Screen.KeySetDetail, Screen.Pairing -> Tab.KeySets
    Screen.Scan -> Tab.Scan
    Screen.Settings -> Tab.Settings
    else -> null
}

@Composable
fun BunkerApp(vm: AppViewModel, auth: Authenticator) {
    BackHandler(enabled = vm.screen != Screen.KeySets) { vm.back() }

    CompositionLocalProvider(LocalAirGapStatus provides rememberAirGapStatus()) {
        BunkerFrame(testnet = vm.testnet, tab = tabOf(vm.screen), onTab = { tab ->
            vm.navigate(
                when (tab) {
                    Tab.KeySets -> Screen.KeySets
                    Tab.Scan -> Screen.Scan
                    Tab.Settings -> Screen.Settings
                },
            )
        }) {
            Screens(vm, auth)
        }
    }
}

/** Everything around a screen: the testnet strip, the screen, and the bottom bar when [tab] is set. */
@Composable
fun BunkerFrame(testnet: Boolean, tab: Tab?, onTab: (Tab) -> Unit, content: @Composable () -> Unit) {
    Surface(color = Tokens.Background, contentColor = Tokens.Text, modifier = Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().safeDrawingPadding()) {
            if (testnet) TestnetBadge()
            Box(Modifier.weight(1f)) { content() }
            tab?.let { current -> BottomBar(current, onTab) }
        }
    }
}

@Composable
private fun Screens(vm: AppViewModel, auth: Authenticator) {
    when (vm.screen) {
        Screen.KeySets -> KeySetsScreen(vm)
        Screen.KeySetDetail -> KeySetDetailScreen(vm, auth)
        Screen.AddKeySet -> AddKeySetScreen(vm)
        Screen.DeleteKeySet -> DeleteKeySetScreen(vm, auth)
        Screen.CreateChoice -> CreateChoiceScreen(vm)
        Screen.CreateWords -> CreateWordsScreen(vm)
        Screen.CreateConfirm -> CreateConfirmScreen(vm, auth)
        Screen.Slip39Setup -> Slip39SetupScreen(vm)
        Screen.Slip39Shares -> Slip39SharesScreen(vm)
        Screen.Slip39Confirm -> Slip39ConfirmScreen(vm, auth)
        Screen.ImportChoice -> ImportChoiceScreen(vm)
        Screen.Import -> ImportScreen(vm, auth)
        Screen.Slip39Restore -> Slip39RestoreScreen(vm)
        Screen.BananaRestore -> BananaRestoreScreen(vm)
        Screen.RestoreConfirm -> RestoreConfirmScreen(vm, auth)
        Screen.CheckBackup -> CheckBackupScreen(vm, auth)
        Screen.SetupDone -> SetupDoneScreen(vm)
        Screen.Pairing -> PairingScreen(vm)
        Screen.Scan -> ScanScreen(vm)
        Screen.Review -> ReviewScreen(vm, auth)
        Screen.Signed -> SignedScreen(vm)
        Screen.Settings -> SettingsScreen(vm)
        Screen.Reveal -> RevealScreen(vm)
        Screen.Wipe -> WipeScreen(vm)
        Screen.TokenListImport -> TokenListImportScreen(vm)
    }
}

@Composable
fun PairingScreen(vm: AppViewModel) = PairingContent(vm.selected, onBack = { vm.back() })

/** The pairing code of [set], from state only. */
@Composable
fun PairingContent(set: KeySet?, onBack: () -> Unit) {
    val account = set?.account
    Page("Connect wallet", onBack = onBack) {
        if (set == null || account == null) {
            Text("Unlock the key set in Key sets first.", color = Tokens.TextMuted)
            return@Page
        }
        Text("${set.name} · ${account.fingerprint}", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(4.dp))
        Text("Show this code to your hot wallet. It holds only public keys.", color = Tokens.TextMuted)
        Spacer(Modifier.height(16.dp))
        QrFrame { AnimatedUrParts(account.exportParts) }
        Spacer(Modifier.height(8.dp))
        SectionHeader("MetaMask")
        Text(
            "Account menu → Add hardware wallet → QR-based, then scan this code.",
            color = Tokens.TextMuted,
            modifier = Modifier.padding(vertical = 10.dp),
        )
        SectionHeader("Rabby")
        Text(
            "Add address → Hardware wallet → a QR-based wallet, then scan this code.",
            color = Tokens.TextMuted,
            modifier = Modifier.padding(vertical = 10.dp),
        )
        Hairline()
        Spacer(Modifier.height(10.dp))
        Text(
            "Pick the addresses you want; each one maps to an account index of this key set. " +
                "When you sign, Bunker picks the key set by this fingerprint: ${account.fingerprint}.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodySmall,
            fontWeight = FontWeight.Normal,
        )
    }
}
