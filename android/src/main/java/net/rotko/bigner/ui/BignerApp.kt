package net.rotko.bigner.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import net.rotko.bigner.AirGapStatus
import net.rotko.bigner.BuildConfig
import net.rotko.bigner.Core

enum class Screen { Home, Create, Import, Scan, Settings }

@Composable
fun BignerApp() {
    var screen by rememberSaveable { mutableStateOf(Screen.Home) }
    BackHandler(enabled = screen != Screen.Home) { screen = Screen.Home }

    Surface(color = Tokens.Background, contentColor = Tokens.Text, modifier = Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().safeDrawingPadding()) {
            when (screen) {
                Screen.Home -> HomeScreen(onNavigate = { screen = it })
                Screen.Create -> StubScreen("Create account", "Generating a new seed phrase is not built yet.") { screen = Screen.Home }
                Screen.Import -> StubScreen("Import account", "Importing an existing seed phrase is not built yet.") { screen = Screen.Home }
                Screen.Scan -> StubScreen("Scan", "Scanning transaction QR codes from MetaMask or Rabby is not built yet.") { screen = Screen.Home }
                Screen.Settings -> SettingsScreen { screen = Screen.Home }
            }
        }
    }
}

@Composable
private fun HomeScreen(onNavigate: (Screen) -> Unit) {
    Column(Modifier.fillMaxSize().padding(20.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Bigner", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.Bold, color = Tokens.Yellow)
                Text("Cold signer for BNB Smart Chain", style = MaterialTheme.typography.bodyMedium, color = Tokens.TextMuted)
            }
            TextButton(onClick = { onNavigate(Screen.Settings) }) { Text("About") }
        }
        Spacer(Modifier.height(16.dp))
        AirGapBanner()
        Spacer(Modifier.height(24.dp))

        Column(
            Modifier
                .fillMaxWidth()
                .weight(1f)
                .border(1.dp, Tokens.Outline, RoundedCornerShape(12.dp))
                .padding(20.dp),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text("No accounts yet", style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(8.dp))
            Text(
                "Create a new seed phrase or import one you already have.",
                style = MaterialTheme.typography.bodyMedium,
                color = Tokens.TextMuted,
            )
            Spacer(Modifier.height(20.dp))
            Button(onClick = { onNavigate(Screen.Create) }, modifier = Modifier.fillMaxWidth()) { Text("Create account") }
            Spacer(Modifier.height(8.dp))
            OutlinedButton(onClick = { onNavigate(Screen.Import) }, modifier = Modifier.fillMaxWidth()) { Text("Import account") }
        }

        Spacer(Modifier.height(16.dp))
        Button(onClick = { onNavigate(Screen.Scan) }, modifier = Modifier.fillMaxWidth().height(52.dp)) { Text("Scan") }
    }
}

/** Re-reads the radios every second while visible; no broadcasts, no permissions. */
@Composable
private fun AirGapBanner() {
    val context = LocalContext.current
    var status by remember { mutableStateOf(AirGapStatus.read(context)) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(1_000)
            status = AirGapStatus.read(context)
        }
    }

    val ok = status.isAirGapped
    Column(
        Modifier
            .fillMaxWidth()
            .background(if (ok) Tokens.Surface else Tokens.ErrorContainer, RoundedCornerShape(12.dp))
            .border(1.dp, if (ok) Tokens.Outline else Tokens.Error, RoundedCornerShape(12.dp))
            .padding(14.dp),
    ) {
        if (ok) {
            Text("Air-gapped", color = Tokens.Ok, fontWeight = FontWeight.SemiBold)
            Text("Airplane mode on; Wi-Fi, Bluetooth and NFC off.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
        } else {
            Text("Not air-gapped", color = Tokens.Error, fontWeight = FontWeight.SemiBold)
            status.problems.forEach {
                Text("- $it", color = Tokens.Text, style = MaterialTheme.typography.bodySmall)
            }
            Text(
                "Turn on airplane mode and switch off every radio before using a seed.",
                color = Tokens.TextMuted,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}

@Composable
private fun StubScreen(title: String, body: String, onBack: () -> Unit) {
    Column(Modifier.fillMaxSize().padding(20.dp)) {
        TextButton(onClick = onBack) { Text("Back") }
        Spacer(Modifier.height(8.dp))
        Text(title, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(12.dp))
        Text(body, color = Tokens.TextMuted)
    }
}

@Composable
private fun SettingsScreen(onBack: () -> Unit) {
    val core = remember { Core.version() }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp)) {
        TextButton(onClick = onBack) { Text("Back") }
        Spacer(Modifier.height(8.dp))
        Text("About", style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(16.dp))
        InfoRow("App", BuildConfig.VERSION_NAME)
        InfoRow("Core", core.getOrElse { "failed to load: ${it.message}" }, error = core.isFailure)
        Spacer(Modifier.height(20.dp))
        Text(
            "Bigner is an offline signer for BNB Smart Chain. It is an independent " +
                "project and is not affiliated with BNB Chain.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodyMedium,
        )
        Spacer(Modifier.height(8.dp))
        Text("Licensed under Apache-2.0.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun InfoRow(label: String, value: String, error: Boolean = false) {
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
        Text(label, color = Tokens.TextMuted, modifier = Modifier.weight(1f))
        Box(Modifier.weight(2f)) {
            Text(value, color = if (error) Tokens.Error else Tokens.Text, fontFamily = FontFamily.Monospace)
        }
    }
}
