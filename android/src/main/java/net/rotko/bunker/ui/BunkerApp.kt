package net.rotko.bunker.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.KeySet
import net.rotko.bunker.Qr
import net.rotko.bunker.Screen

/** The tab a screen belongs to, or null for flow and secret screens, which get no bottom bar. */
private fun tabOf(screen: Screen): Tab? = when (screen) {
    Screen.KeySets, Screen.KeySetDetail, Screen.Pairing -> Tab.KeySets
    Screen.Scan -> Tab.Scan
    Screen.Settings, Screen.Log, Screen.Guide -> Tab.Settings
    else -> null
}

@Composable
fun BunkerApp(vm: AppViewModel, auth: Authenticator) {
    BackHandler(enabled = vm.screen != Screen.KeySets && vm.gate == null) { vm.back() }

    val airGap = rememberAirGapStatus()
    // every change of the radios while Bunker is open goes to the event log
    LaunchedEffect(airGap) { vm.onAirGap(airGap) }
    // The badge opens the log from the tab screens only: on a flow screen it would drop what is being entered.
    val record = ExposureRecord(
        past = vm.log.everExposed,
        onOpen = if (tabOf(vm.screen) != null && vm.screen != Screen.Log) ({ vm.navigate(Screen.Log) }) else null,
    )
    CompositionLocalProvider(LocalAirGapStatus provides airGap, LocalExposureRecord provides record) {
        BunkerFrame(testnet = vm.testnet, tab = tabOf(vm.screen), onTab = { tab ->
            vm.navigate(
                when (tab) {
                    Tab.KeySets -> Screen.KeySets
                    Tab.Scan -> Screen.Scan
                    Tab.Settings -> Screen.Settings
                },
            )
        }) {
            // The warning covers the screen it was raised on; that screen stays as it was underneath.
            if (vm.gate != null) GateScreen(vm) else Screens(vm, auth)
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
        Screen.Log -> LogScreen(vm)
        Screen.Guide -> GuideScreen(vm)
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

/**
 * The pairing codes of [set], from state only: the whole key set (what
 * MetaMask and Rabby need, and from which every address can be derived), or
 * one address, for a website that should learn nothing else. [addressCode]
 * builds the one-address code from the stored account key; no unlock.
 */
@Composable
fun PairingContent(
    set: KeySet?,
    onBack: () -> Unit,
    startWithOneAddress: Boolean = false,
    addressCode: (accountXpub: String, index: Int) -> String? = { xpub, i ->
        runCatching { uniffi.bunker_core.exportAddress(xpub, i.toUInt()) }.getOrNull()
    },
) {
    val account = set?.account
    Page("Connect", onBack = onBack) {
        if (set == null || account == null) {
            Text("Unlock the key set in Key sets first.", color = Tokens.TextMuted)
            return@Page
        }
        var oneAddress by rememberSaveable(set.id) { mutableStateOf(startWithOneAddress) }
        var index by rememberSaveable(set.id) { mutableStateOf(0) }
        Text("${set.name} · ${account.fingerprint}", style = MaterialTheme.typography.titleMedium)
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val whole: @Composable RowScope.() -> Unit = { Text("Whole key set") }
            val one: @Composable RowScope.() -> Unit = { Text("One address") }
            if (oneAddress) {
                OutlinedButton(onClick = { oneAddress = false }, modifier = Modifier.weight(1f), content = whole)
                Button(onClick = {}, modifier = Modifier.weight(1f), content = one)
            } else {
                Button(onClick = {}, modifier = Modifier.weight(1f), content = whole)
                OutlinedButton(onClick = { oneAddress = true }, modifier = Modifier.weight(1f), content = one)
            }
        }
        Spacer(Modifier.height(12.dp))
        if (oneAddress) {
            Text(
                "For a website. It learns this one address and can ask Bunker to sign for it. " +
                    "It cannot work out the key set's other addresses. The code holds a public key and this " +
                    "key set's fingerprint, so two sites that compare codes can tell they come from one key set.",
                color = Tokens.TextMuted,
            )
            Spacer(Modifier.height(16.dp))
            val code = remember(account.accountXpub, index) { addressCode(account.accountXpub, index) }
            if (code == null) {
                Text("This address's code could not be built.", color = Tokens.Danger)
            } else {
                QrFrame { QrCode(Qr.urForQr(code)) }
            }
            SectionHeader("Address")
            account.addresses.forEachIndexed { i, address ->
                ListRow(onClick = { index = i }, chevron = false) {
                    Column(Modifier.weight(1f)) {
                        Text("Account #$i", style = MaterialTheme.typography.titleSmall)
                        AddressText(address, style = MonoStyles.Small)
                    }
                    if (i == index) Text("SHOWN", color = Tokens.Yellow, style = MaterialTheme.typography.labelMedium)
                }
            }
            Spacer(Modifier.height(10.dp))
            Text(
                "MetaMask and Rabby need the whole key set's code and do not take this one.",
                color = Tokens.TextMuted,
                style = MaterialTheme.typography.bodySmall,
                fontWeight = FontWeight.Normal,
            )
            return@Page
        }
        Text(
            "For a wallet app or a website. It holds only public keys, but whoever scans it can " +
                "work out every address of this key set.",
            color = Tokens.TextMuted,
        )
        Spacer(Modifier.height(16.dp))
        QrFrame { AnimatedUrParts(account.exportParts) }
        Spacer(Modifier.height(8.dp))
        SectionHeader("A website")
        Text(
            "Choose Bunker or a QR wallet when it asks you to connect, then show it this code.",
            color = Tokens.TextMuted,
            modifier = Modifier.padding(vertical = 10.dp),
        )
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
