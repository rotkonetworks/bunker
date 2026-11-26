package net.rotko.bunker.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.R
import net.rotko.bunker.Screen
import uniffi.bunker_core.BunkerException
import uniffi.bunker_core.FieldKind
import uniffi.bunker_core.ReviewField
import uniffi.bunker_core.ReviewKind
import uniffi.bunker_core.ScannedUr
import uniffi.bunker_core.UrDecoder

/** What the scan screen shows. Written only on the main thread. */
private sealed interface ScanState {
    data object Waiting : ScanState
    data class Progress(val received: Int, val total: Int) : ScanState
    data class Refused(val message: String) : ScanState
}

/**
 * Feeds camera strings to one [UrDecoder]. The analyzer thread calls [feed];
 * results are posted to the main thread. After completion or a refusal it
 * ignores frames until [restart], so the message stays on screen.
 */
private class ScanSession(private val post: (Runnable) -> Unit) {
    private val decoder = UrDecoder()
    private val lock = Any()
    private var stopped = false
    private var closed = false
    /** Bumped by [restart]; posts from an older scan are dropped. */
    private var generation = 0

    var state by mutableStateOf<ScanState>(ScanState.Waiting)
        private set
    var result by mutableStateOf<ScannedUr?>(null)
        private set

    fun feed(text: String) {
        var gen = 0
        val update: () -> Unit = synchronized(lock) {
            if (stopped || closed) return
            gen = generation
            try {
                val progress = decoder.receive(text)
                if (progress.complete) {
                    val scanned = decoder.result()
                    stopped = true
                    if (scanned == null) {
                        { state = ScanState.Refused("The QR code did not decode to a request.") }
                    } else {
                        { result = scanned }
                    }
                } else {
                    val p = ScanState.Progress(progress.framesReceived.toInt(), progress.totalParts.toInt())
                    ({ state = p })
                }
            } catch (e: BunkerException) {
                stopped = true
                val message = e.message ?: "Not a transaction request."
                ({ state = ScanState.Refused(message) })
            }
        }
        post(Runnable { if (synchronized(lock) { gen == generation }) update() })
    }

    /** Main thread only. */
    fun restart() {
        synchronized(lock) {
            if (closed) return
            decoder.reset()
            stopped = false
            generation++
        }
        state = ScanState.Waiting
    }

    fun close() {
        synchronized(lock) {
            closed = true
            decoder.close()
        }
    }
}

@Composable
fun ScanScreen(vm: AppViewModel) {
    val context = LocalContext.current
    var granted by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    var asked by remember { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        granted = it
        asked = true
    }
    LaunchedEffect(Unit) { if (!granted) launcher.launch(Manifest.permission.CAMERA) }

    Page("Scan transaction", onBack = { vm.back() }) {
        if (!granted) {
            Text(
                if (asked) "Bunker needs the camera to read transaction QR codes. Allow it to scan." else "Waiting for camera permission.",
                color = Tokens.TextMuted,
            )
            Spacer(Modifier.height(12.dp))
            Button(onClick = { launcher.launch(Manifest.permission.CAMERA) }, modifier = Modifier.fillMaxWidth()) {
                Text("Allow camera")
            }
            return@Page
        }

        val mainExecutor = remember { ContextCompat.getMainExecutor(context) }
        val session = remember { ScanSession { mainExecutor.execute(it) } }
        DisposableEffect(session) { onDispose { session.close() } }
        val scanned = session.result
        LaunchedEffect(scanned) { if (scanned != null) vm.onScanned(scanned.urType, scanned.cbor) }

        IllustratedLine(
            R.drawable.bunker_scan,
            "A QR code passing through the bunker door",
            "Pass the transaction through the slot.",
            "Point the camera at the QR code in MetaMask or Rabby, or at a signed token list.",
        )
        Spacer(Modifier.height(12.dp))
        QrScanner(
            onText = session::feed,
            modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(12.dp)),
        )
        Spacer(Modifier.height(12.dp))
        when (val s = session.state) {
            ScanState.Waiting -> Text("Looking for a code...", color = Tokens.TextMuted)
            is ScanState.Progress -> {
                val total = s.total.coerceAtLeast(1)
                Text("Received ${s.received.coerceAtMost(total)} of $total parts", color = Tokens.Text)
                Spacer(Modifier.height(6.dp))
                LinearProgressIndicator(
                    progress = { (s.received.toFloat() / total).coerceIn(0f, 1f) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            is ScanState.Refused -> {
                AlertBox("Cannot use this code", listOf(s.message))
                Spacer(Modifier.height(12.dp))
                Button(onClick = { session.restart() }, modifier = Modifier.fillMaxWidth()) { Text("Scan again") }
            }
        }
    }
}

@Composable
fun ReviewScreen(vm: AppViewModel, auth: Authenticator) {
    val review = vm.review
    val refusal = vm.reviewRefusal

    // The review needs only the cached account xpub: no prompt here. Only
    // Approve unlocks the phrase.
    LaunchedEffect(Unit) {
        if (review == null && refusal == null) vm.loadReview()
    }

    Page("Review", onBack = { vm.reject() }) {
        when {
            refusal != null -> {
                val fix = vm.reviewTestnetFix
                AlertBox(if (fix == null) "Bunker will not sign this" else "Wrong network setting", listOf(refusal))
                // Only for "no handler can show this", and only a pointer:
                // no button here turns blind signing on.
                if (vm.reviewBlindEligible && !vm.blindActive()) {
                    Spacer(Modifier.height(8.dp))
                    Text(
                        "Advanced: blind signing can be enabled in Settings.",
                        color = Tokens.TextMuted,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
                Spacer(Modifier.height(16.dp))
                if (fix != null) {
                    // Same scanned bytes, reviewed again under the other setting.
                    Button(
                        onClick = { vm.switchTestnetAndReview(fix) },
                        enabled = !vm.busy,
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(if (fix) "Turn on Testnet" else "Turn off Testnet") }
                    Spacer(Modifier.height(8.dp))
                    OutlinedButton(onClick = { vm.reject() }, modifier = Modifier.fillMaxWidth()) { Text("Back") }
                } else {
                    Button(onClick = { vm.reject() }, modifier = Modifier.fillMaxWidth()) { Text("Back") }
                }
            }
            review == null -> {
                Text("Checking the request...", color = Tokens.TextMuted)
                Spacer(Modifier.height(12.dp))
                Button(onClick = { vm.loadReview() }, enabled = !vm.busy, modifier = Modifier.fillMaxWidth()) {
                    Text("Retry")
                }
                ErrorText(vm.error)
                Spacer(Modifier.height(8.dp))
                OutlinedButton(onClick = { vm.reject() }, modifier = Modifier.fillMaxWidth()) { Text("Reject") }
            }
            else -> {
                val blind = review.kind == ReviewKind.BLIND_TRANSACTION
                // Blind: a full-width red header above everything else.
                if (blind) {
                    BlindReviewHeader(review.notice)
                    Spacer(Modifier.height(16.dp))
                }
                // Chain 97: the testnet banner above everything else.
                if (review.isTestnet) {
                    TestnetReviewBanner()
                    Spacer(Modifier.height(16.dp))
                }
                // Typed data and messages are not transactions: say so first,
                // above the title, in the strongest colour.
                review.notice?.takeIf { !blind }?.let { notice ->
                    AlertBox(
                        when (review.kind) {
                            ReviewKind.MESSAGE -> "Message signature, not a transaction"
                            else -> "Off-chain signature, not a transaction"
                        },
                        listOf(notice),
                    )
                    Spacer(Modifier.height(16.dp))
                }
                Text(review.title, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Bold, color = Tokens.Yellow)
                Spacer(Modifier.height(4.dp))
                Text(
                    // "BNB Smart Chain (56)", "BNB Smart Chain Testnet (97)"; a
                    // message that names no chain has chain id 0 and says so.
                    if (review.chainId == 0UL) review.chainName else "${review.chainName} (${review.chainId})",
                    color = Tokens.TextMuted,
                )
                Spacer(Modifier.height(16.dp))

                if (review.warnings.isNotEmpty()) {
                    AlertBox("Warning", review.warnings)
                    Spacer(Modifier.height(16.dp))
                }

                Card {
                    FieldBlock("From", "Account ${review.accountIndex}", FieldKind.RAW)
                    Mono(review.fromAddress)
                    Spacer(Modifier.height(12.dp))
                    review.fields.forEach { FieldView(it) }
                    FieldBlock(
                        if (review.kind == ReviewKind.TRANSACTION || blind) "Transaction type" else "Signature type",
                        review.txType,
                        FieldKind.RAW,
                    )
                }
                // Every contract call argument (or typed-data member) is on
                // this screen: what the fields above do not show is listed
                // here, raw, by name. Always expanded, never behind a tap.
                if (review.details.isNotEmpty()) {
                    Spacer(Modifier.height(12.dp))
                    Card {
                        Text("More details", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                        Text(
                            when (review.kind) {
                                ReviewKind.TRANSACTION -> "Other arguments of this call, as raw values."
                                ReviewKind.TYPED_DATA -> "Other members of the message and its domain, as raw values."
                                ReviewKind.MESSAGE -> "About the message."
                                ReviewKind.BLIND_TRANSACTION -> "About the calldata."
                            },
                            color = Tokens.TextMuted,
                            style = MaterialTheme.typography.bodySmall,
                        )
                        Spacer(Modifier.height(12.dp))
                        review.details.forEach { DetailView(it) }
                    }
                }
                Spacer(Modifier.height(12.dp))
                Text("Signing hash", color = Tokens.TextMuted, style = MaterialTheme.typography.labelSmall)
                Text(review.signingHash, fontFamily = FontFamily.Monospace, color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
                review.requestId?.let {
                    Text("Request $it", fontFamily = FontFamily.Monospace, color = Tokens.TextMuted, style = MaterialTheme.typography.bodySmall)
                }

                ErrorText(vm.error)
                Spacer(Modifier.height(20.dp))
                if (blind) {
                    // Press and hold, never a tap; Reject is the easy button.
                    Button(onClick = { vm.reject() }, modifier = Modifier.fillMaxWidth().height(52.dp)) { Text("Reject") }
                    Spacer(Modifier.height(12.dp))
                    HoldToConfirmButton(
                        "Hold 3 s to sign blind",
                        enabled = !vm.busy,
                        onConfirmed = { vm.approve(auth) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else {
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        OutlinedButton(onClick = { vm.reject() }, modifier = Modifier.weight(1f).height(52.dp)) { Text("Reject") }
                        Button(onClick = { vm.approve(auth) }, enabled = !vm.busy, modifier = Modifier.weight(1f).height(52.dp)) {
                            Text("Approve")
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun BlindReviewHeader(notice: String?) {
    Column(
        Modifier
            .fillMaxWidth()
            .background(Tokens.Error, RoundedCornerShape(12.dp))
            .padding(16.dp),
    ) {
        Text("BLIND SIGNING", color = Tokens.Text, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.headlineSmall)
        Spacer(Modifier.height(6.dp))
        Text(
            notice ?: "Bunker cannot read this transaction.",
            color = Tokens.Text,
            fontWeight = FontWeight.SemiBold,
            style = MaterialTheme.typography.bodyLarge,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            "Compare the contract, the BNB amount and the calldata fingerprint with what the dApp shows. Reject if " +
                "anyone asked you to turn blind signing on.",
            color = Tokens.Text,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

@Composable
private fun FieldView(field: ReviewField) = FieldBlock(field.label, field.value, field.kind)

@Composable
private fun DetailView(field: ReviewField) {
    Column(Modifier.fillMaxWidth().padding(bottom = 10.dp)) {
        Text(field.label, color = Tokens.TextMuted, style = MaterialTheme.typography.labelMedium, fontFamily = FontFamily.Monospace)
        Text(field.value, color = Tokens.Text, style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
    }
}

@Composable
private fun FieldBlock(label: String, value: String, kind: FieldKind) {
    Column(Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
        Text(label, color = Tokens.TextMuted, style = MaterialTheme.typography.labelMedium)
        when (kind) {
            // Full address, wrapped, never elided.
            FieldKind.ADDRESS -> Mono(value)
            FieldKind.AMOUNT, FieldKind.TOKEN_AMOUNT ->
                Text(value, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, color = Tokens.Yellow)
            else -> Text(value, color = Tokens.Text)
        }
    }
}

@Composable
fun SignedScreen(vm: AppViewModel) {
    val encoder = vm.signature
    Page(null, onBack = null) {
        if (encoder == null) {
            Text("Nothing to show.", color = Tokens.TextMuted)
        } else {
            IllustratedLine(
                R.drawable.bunker_signed,
                "A signed QR code coming out of the bunker",
                "Signed. Hand it back.",
                "Scan this with MetaMask or Rabby.",
            )
            Spacer(Modifier.height(16.dp))
            val animated = remember(encoder) { encoder.partCount() > 1u }
            // Done closes the encoder before this screen leaves composition;
            // a frame tick in between must not touch the freed object.
            AnimatedUrSource(key = encoder, animated = animated, nextPart = { runCatching { encoder.nextPart() }.getOrNull() })
        }
        Spacer(Modifier.height(20.dp))
        Button(onClick = { vm.navigate(Screen.Home) }, modifier = Modifier.fillMaxWidth()) { Text("Done") }
    }
}
