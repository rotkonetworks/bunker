package net.rotko.bunker.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.PublicAccount
import net.rotko.bunker.R
import net.rotko.bunker.Screen
import net.rotko.bunker.SeedState

@Composable
fun BunkerApp(vm: AppViewModel, auth: Authenticator) {
    BackHandler(enabled = vm.screen != Screen.Home) { vm.back() }

    Surface(color = Tokens.Background, contentColor = Tokens.Text, modifier = Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().safeDrawingPadding()) {
            if (vm.testnet) TestnetBadge()
            if (vm.blindWindow != null) BlindSigningBar(vm)
            Box(Modifier.weight(1f)) {
                when (vm.screen) {
                    Screen.Home -> HomeScreen(vm, auth)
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
                    Screen.Settings -> SettingsScreen(vm, auth)
                    Screen.Reveal -> RevealScreen(vm)
                    Screen.Wipe -> WipeScreen(vm)
                    Screen.TokenListImport -> TokenListImportScreen(vm)
                    Screen.BlindSigning -> BlindSigningScreen(vm, auth)
                }
            }
        }
    }
}

@Composable
private fun HomeScreen(vm: AppViewModel, auth: Authenticator) {
    Column(Modifier.fillMaxSize().padding(20.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Image(
                    painterResource(R.drawable.bunker_lockup),
                    contentDescription = "Bunker",
                    contentScale = ContentScale.Fit,
                    alignment = Alignment.CenterStart,
                    modifier = Modifier.width(144.dp).height(28.dp), // 268 x 52 scaled
                )
                Spacer(Modifier.height(6.dp))
                Text("Cold signer for BNB Smart Chain", style = MaterialTheme.typography.bodyMedium, color = Tokens.TextMuted)
            }
            TextButton(onClick = { vm.navigate(Screen.Settings) }) { Text("Settings") }
        }
        Spacer(Modifier.height(16.dp))

        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            // One reading of the radios for the header and the banner.
            val airGap = rememberAirGapStatus()
            if (vm.seedState != SeedState.None) {
                Illustration(
                    if (airGap.isAirGapped) R.drawable.bunker_header_sealed else R.drawable.bunker_header_exposed,
                    if (airGap.isAirGapped) "Bunker sealed" else "Bunker exposed",
                    height = 80.dp,
                )
                Spacer(Modifier.height(12.dp))
            }
            AirGapBanner(airGap, keysStored = vm.seedState == SeedState.Ready)
            Spacer(Modifier.height(16.dp))
            val account = vm.account
            when {
                vm.seedState == SeedState.None -> NoAccount(vm)
                vm.seedState == SeedState.Invalidated -> {
                    AlertBox(
                        "Recovery phrase locked out",
                        listOf(vm.error ?: "The keystore key was invalidated. Wipe Bunker and import your recovery phrase again."),
                    )
                    Spacer(Modifier.height(12.dp))
                    OutlinedButton(onClick = { vm.navigate(Screen.Wipe) }, modifier = Modifier.fillMaxWidth()) { Text("Wipe") }
                }
                account == null -> {
                    Card {
                        Text("Account not loaded", style = MaterialTheme.typography.titleMedium)
                        Spacer(Modifier.height(8.dp))
                        Text("Unlock once to derive your addresses and pairing code.", color = Tokens.TextMuted)
                        Spacer(Modifier.height(12.dp))
                        Button(onClick = { vm.rebuildAccount(auth) }, enabled = !vm.busy, modifier = Modifier.fillMaxWidth()) {
                            Text("Unlock")
                        }
                    }
                    ErrorText(vm.error)
                }
                else -> AccountCard(vm, account)
            }
            BlindSignatureCount(vm)
        }

        // Scanning needs the cached account (its xpub drives the review).
        if (vm.seedState == SeedState.Ready && vm.account != null) {
            Spacer(Modifier.height(16.dp))
            Button(onClick = { vm.navigate(Screen.Scan) }, modifier = Modifier.fillMaxWidth().height(52.dp)) { Text("Scan transaction") }
        }
    }
}

/** "N blind signatures since <date>" once there is one; a warning if the counter cannot be trusted. */
@Composable
private fun BlindSignatureCount(vm: AppViewModel) {
    val record = vm.blindRecord
    if (record == null) {
        Spacer(Modifier.height(12.dp))
        AlertBox(
            "Blind signature record damaged",
            listOf("The count of blind signatures failed its integrity check. Blind signing stays off until you wipe Bunker."),
        )
        return
    }
    val since = record.since ?: return
    if (record.count <= 0) return
    val date = remember(since) { java.text.DateFormat.getDateInstance(java.text.DateFormat.MEDIUM).format(java.util.Date(since)) }
    Spacer(Modifier.height(12.dp))
    Text(
        "${record.count} blind signature${if (record.count == 1L) "" else "s"} since $date",
        color = Tokens.Error,
        fontWeight = FontWeight.SemiBold,
        style = MaterialTheme.typography.bodyMedium,
    )
}

@Composable
private fun NoAccount(vm: AppViewModel) {
    Card {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            Illustration(R.drawable.bunker_keys_bunkered, "A key inside the bunker", height = 96.dp)
            Spacer(Modifier.height(12.dp))
            Text("Your keys stay bunkered.", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(8.dp))
            Text(
                "Create a new wallet, or import one from a recovery phrase, SLIP-39 shares or a Banana Split backup.",
                style = MaterialTheme.typography.bodyMedium,
                color = Tokens.TextMuted,
            )
            Spacer(Modifier.height(20.dp))
            Button(onClick = { vm.navigate(Screen.CreateChoice) }, modifier = Modifier.fillMaxWidth()) { Text("Create account") }
            Spacer(Modifier.height(8.dp))
            OutlinedButton(onClick = { vm.navigate(Screen.ImportChoice) }, modifier = Modifier.fillMaxWidth()) { Text("Import account") }
        }
    }
    ErrorText(vm.error)
}

@Composable
private fun AccountCard(vm: AppViewModel, account: PublicAccount) {
    var selected by rememberSaveable { mutableStateOf(0) }
    var showMore by rememberSaveable { mutableStateOf(false) }
    val index = selected.coerceIn(account.addresses.indices)
    val address = account.addresses[index]

    Card {
        Text("Account $index", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
        Text("m/44'/60'/0'/0/$index", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
        Spacer(Modifier.height(12.dp))
        QrCode(address)
        Spacer(Modifier.height(12.dp))
        Mono(address)
        Spacer(Modifier.height(4.dp))
        Text("Wallet fingerprint ${account.fingerprint}", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)

        Spacer(Modifier.height(8.dp))
        TextButton(onClick = { showMore = !showMore }) { Text(if (showMore) "Show less" else "Show more addresses") }
        if (showMore) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                account.addresses.forEachIndexed { i, a ->
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .border(1.dp, if (i == index) Tokens.Yellow else Tokens.Outline, RoundedCornerShape(8.dp))
                            .clickable { selected = i }
                            .padding(10.dp),
                    ) {
                        Text("Account $i", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
                        Mono(a)
                    }
                }
            }
        }
    }
    Spacer(Modifier.height(12.dp))
    OutlinedButton(onClick = { vm.navigate(Screen.Pairing) }, modifier = Modifier.fillMaxWidth()) {
        Text("Connect to MetaMask / Rabby")
    }
}

@Composable
private fun PairingScreen(vm: AppViewModel) {
    val account = vm.account
    Page("Connect wallet", onBack = { vm.back() }) {
        if (account == null) {
            Text("Unlock your account on the home screen first.", color = Tokens.TextMuted)
            return@Page
        }
        Text("Show this code to your hot wallet. It holds only public keys.", color = Tokens.TextMuted)
        Spacer(Modifier.height(16.dp))
        AnimatedUrParts(account.exportParts)
        Spacer(Modifier.height(16.dp))
        Card {
            Text("MetaMask", fontWeight = FontWeight.SemiBold)
            Text("Account menu → Add hardware wallet → QR-based, then scan this code.", color = Tokens.TextMuted)
            Spacer(Modifier.height(10.dp))
            Text("Rabby", fontWeight = FontWeight.SemiBold)
            Text("Add address → Hardware wallet → a QR-based wallet, then scan this code.", color = Tokens.TextMuted)
            Spacer(Modifier.height(10.dp))
            Text(
                "Pick the addresses you want; each one maps to an account index here. Wallet fingerprint ${account.fingerprint}.",
                color = Tokens.TextMuted,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}
