package net.rotko.bunker.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.Alignment
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.clickable
import androidx.compose.foundation.Image
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.Authenticator
import net.rotko.bunker.KeySetRef
import net.rotko.bunker.R
import net.rotko.bunker.Screen
import uniffi.bunker_core.BunkerException
import uniffi.bunker_core.FieldKind
import uniffi.bunker_core.ReviewField
import uniffi.bunker_core.ReviewKind
import uniffi.bunker_core.ScannedUr
import uniffi.bunker_core.TxReview
import uniffi.bunker_core.UrDecoder

/** What the scan screen shows. Written only on the main thread. */
internal sealed interface ScanState {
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

    if (!granted) {
        ScanContent(false, asked, { launcher.launch(Manifest.permission.CAMERA) }, ScanState.Waiting, {}, { vm.back() }) {}
        return
    }
    val mainExecutor = remember { ContextCompat.getMainExecutor(context) }
    val session = remember { ScanSession { mainExecutor.execute(it) } }
    DisposableEffect(session) { onDispose { session.close() } }
    val scanned = session.result
    LaunchedEffect(scanned) { if (scanned != null) vm.onScanned(scanned.urType, scanned.cbor) }
    ScanContent(true, asked, {}, session.state, { session.restart() }, { vm.back() }) { modifier ->
        QrScanner(onText = session::feed, modifier = modifier)
    }
}

/** The scan screen around [camera], from state only. */
@Composable
internal fun ScanContent(
    granted: Boolean,
    asked: Boolean,
    onAllow: () -> Unit,
    state: ScanState,
    onRestart: () -> Unit,
    onBack: () -> Unit,
    camera: @Composable (Modifier) -> Unit,
) {
    Page(
        "Scan",
        onBack = onBack,
        header = {
            PageHeader(
                kicker = "Scan",
                title = "Pass the transaction through the slot.",
                trailing = {
                    Image(
                        painterResource(R.drawable.bunker_scan),
                        contentDescription = "A QR code passing through the bunker door",
                        modifier = Modifier.width(84.dp).height(56.dp),
                    )
                },
            )
        },
    ) {
        if (!granted) {
            Text(
                if (asked) "Bunker needs the camera to read transaction QR codes. Allow it to scan." else "Waiting for camera permission.",
                color = Tokens.TextMuted,
            )
            Spacer(Modifier.height(Dimens.S4))
            Button(onClick = onAllow, modifier = Modifier.fillMaxWidth()) {
                Text("Allow camera")
            }
            return@Page
        }

        Text(
            "Point the camera at the QR code your wallet or website shows, or at a signed token list.",
            color = Tokens.TextMuted,
            style = MaterialTheme.typography.bodyLarge,
        )
        Spacer(Modifier.height(Dimens.S4))
        QrFrame {
            camera(Modifier.fillMaxWidth().aspectRatio(1f).clip(BunkerShapes.Square))
        }
        Spacer(Modifier.height(Dimens.S4))
        when (val s = state) {
            ScanState.Waiting -> FieldLabel("Looking for a code\u2026")
            is ScanState.Progress -> {
                val total = s.total.coerceAtLeast(1)
                FieldLabel("Received ${s.received.coerceAtMost(total)} of $total parts", color = Tokens.Text)
                Spacer(Modifier.height(Dimens.S2))
                ProgressBar((s.received.toFloat() / total).coerceIn(0f, 1f))
            }
            is ScanState.Refused -> {
                AlertBox("Cannot use this code", listOf(s.message))
                Spacer(Modifier.height(Dimens.S4))
                Button(onClick = onRestart, modifier = Modifier.fillMaxWidth()) { Text("Scan again") }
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
    ReviewContent(
        review = review,
        refusal = refusal,
        testnetFix = vm.reviewTestnetFix,
        keySet = vm.reviewKeySet,
        busy = vm.busy,
        error = vm.error,
        onApprove = { vm.approve(auth) },
        onReject = { vm.reject() },
        onRetry = { vm.loadReview() },
        onSwitchTestnet = { vm.switchTestnetAndReview(it) },
    )
}

/** The review, from state only: what is drawn here is exactly [review], nothing else. */
@Composable
fun ReviewContent(
    review: TxReview?,
    refusal: String?,
    testnetFix: Boolean?,
    keySet: KeySetRef?,
    busy: Boolean,
    error: String?,
    onApprove: () -> Unit,
    onReject: () -> Unit,
    onRetry: () -> Unit,
    onSwitchTestnet: (Boolean) -> Unit,
) {
    val header: (@Composable ColumnScope.() -> Unit)? = when {
        refusal != null -> {
            {
                PageHeader(
                    kicker = "Review",
                    title = if (testnetFix == null) "Bunker will not sign this" else "Wrong network setting",
                )
            }
        }
        review != null -> { { ReviewHeader(review, keySet) } }
        else -> null
    }
    Page("Review", onBack = onReject, header = header) {
        when {
            refusal != null -> {
                val fix = testnetFix
                Callout(
                    null,
                    listOf(refusal),
                    if (fix == null) CalloutTone.Danger else CalloutTone.Caution,
                )
                Spacer(Modifier.height(Dimens.S6))
                if (fix != null) {
                    // Same scanned bytes, reviewed again under the other setting.
                    Button(
                        onClick = { onSwitchTestnet(fix) },
                        enabled = !busy,
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(if (fix) "Turn on Testnet" else "Turn off Testnet") }
                    Spacer(Modifier.height(Dimens.S4))
                    OutlinedButton(onClick = onReject, modifier = Modifier.fillMaxWidth()) { Text("Back") }
                } else {
                    Button(onClick = onReject, modifier = Modifier.fillMaxWidth()) { Text("Back") }
                }
            }
            review == null -> {
                FieldLabel("Checking the request\u2026")
                Spacer(Modifier.height(Dimens.S4))
                Button(onClick = onRetry, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
                    Text("Retry")
                }
                ErrorText(error)
                Spacer(Modifier.height(Dimens.S4))
                OutlinedButton(onClick = onReject, modifier = Modifier.fillMaxWidth()) { Text("Reject") }
            }
            else -> ReviewBody(review, busy, error, onApprove, onReject)
        }
    }
}

/**
 * The top of a review, on concrete: the testnet banner and the off-chain
 * notice first (above the title, in the strongest colour), then the chain,
 * the action title and which key set signs.
 */
@Composable
private fun ColumnScope.ReviewHeader(review: TxReview, keySet: KeySetRef?) {
    Column(Modifier.fillMaxWidth().concrete()) {
        // Chain 97: the testnet banner above everything else.
        if (review.isTestnet) TestnetReviewBanner()
        Column(Modifier.fillMaxWidth().padding(horizontal = Dimens.Gutter, vertical = Dimens.S5)) {
            // Typed data and messages are not transactions: say so first,
            // above the title, in the strongest colour.
            review.notice?.let { notice ->
                Callout(
                    when (review.kind) {
                        ReviewKind.MESSAGE -> "Message signature, not a transaction"
                        else -> "Off-chain signature, not a transaction"
                    },
                    listOf(notice),
                )
                Spacer(Modifier.height(Dimens.S5))
            }
            // "BNB Smart Chain (56)", "BNB Smart Chain Testnet (97)"; a
            // message that names no chain has chain id 0 and says so.
            Kicker(if (review.chainId == 0UL) review.chainName else "${review.chainName} (${review.chainId})")
            Text(
                review.title,
                style = MaterialTheme.typography.headlineLarge,
                modifier = Modifier.semantics { heading() },
            )
            // Which stored wallet signs: picked by the request's fingerprint.
            keySet?.let { ks ->
                Spacer(Modifier.height(Dimens.S5))
                Plate(padding = Dimens.S4) {
                    FieldLabel("Signing with")
                    Spacer(Modifier.height(Dimens.S1))
                    Text(ks.name, style = MaterialTheme.typography.titleLarge)
                    Text(
                        "${ks.fingerprint} \u00b7 account #${review.accountIndex}",
                        color = Tokens.Yellow,
                        style = MonoStyles.Medium,
                    )
                }
            }
        }
        Rule()
    }
}

@Composable
private fun ReviewBody(review: TxReview, busy: Boolean, error: String?, onApprove: () -> Unit, onReject: () -> Unit) {
    if (review.warnings.isNotEmpty()) {
        Kicker(
            if (review.warnings.size == 1) "1 warning" else "${review.warnings.size} warnings",
            color = Tokens.Danger,
        )
        Column(verticalArrangement = Arrangement.spacedBy(Dimens.S2)) {
            review.warnings.forEach { Callout(null, listOf(it)) }
        }
        Spacer(Modifier.height(Dimens.S6))
    }

    Kicker("What it does")
    Rule()
    FieldRow("From \u00b7 Account ${review.accountIndex}", review.fromAddress, FieldKind.ADDRESS)
    review.fields.forEach { FieldRow(it.label, it.value, it.kind) }
    FieldRow(if (review.kind == ReviewKind.TRANSACTION) "Transaction type" else "Signature type", review.txType, FieldKind.RAW)

    // Every contract call argument (or typed-data member) is on this
    // screen: what the fields above do not show is listed here, raw, by
    // name. Open on every new review; a tap folds it away.
    if (review.details.isNotEmpty()) {
        var open by remember(review) { mutableStateOf(true) }
        Spacer(Modifier.height(Dimens.S6))
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = Dimens.Touch)
                .clickable(onClickLabel = if (open) "Fold the details" else "Show the details") { open = !open },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Kicker("More details (${review.details.size})", modifier = Modifier.weight(1f).padding(top = Dimens.S2))
            Icon(
                if (open) BunkerIcons.ChevronUp else BunkerIcons.ChevronDown,
                contentDescription = null,
                tint = Tokens.Yellow,
                modifier = Modifier.size(24.dp),
            )
        }
        Rule()
        if (open) {
            Text(
                when (review.kind) {
                    ReviewKind.TRANSACTION -> "Other arguments of this call, as raw values."
                    ReviewKind.TYPED_DATA -> "Other members of the message and its domain, as raw values."
                    ReviewKind.MESSAGE -> "About the message."
                },
                color = Tokens.TextMuted,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(top = Dimens.S3, bottom = Dimens.S1),
            )
            review.details.forEach { DetailView(it) }
        }
    }

    Spacer(Modifier.height(Dimens.S6))
    FieldLabel("Signing hash")
    Spacer(Modifier.height(Dimens.S1))
    Text(review.signingHash, color = Tokens.TextMuted, style = MonoStyles.Small)
    review.requestId?.let {
        Spacer(Modifier.height(Dimens.S2))
        FieldLabel("Request")
        Text(it, color = Tokens.TextMuted, style = MonoStyles.Small)
    }

    ErrorText(error)
    Spacer(Modifier.height(Dimens.S6))
    HazardStripe()
    Spacer(Modifier.height(Dimens.S5))
    Row(horizontalArrangement = Arrangement.spacedBy(Dimens.S4)) {
        OutlinedButton(onClick = onReject, modifier = Modifier.weight(1f).heightIn(min = 60.dp)) { Text("Reject") }
        Button(onClick = onApprove, enabled = !busy, modifier = Modifier.weight(1f).heightIn(min = 60.dp)) {
            Text("Approve")
        }
    }
    Spacer(Modifier.height(Dimens.S1))
}

@Composable
private fun DetailView(field: ReviewField) {
    Column(Modifier.fillMaxWidth().padding(vertical = Dimens.S2)) {
        Text(field.label, color = Tokens.TextMuted, style = MonoStyles.Small.copy(fontWeight = FontWeight.Bold))
        Text(field.value, color = Tokens.Text, style = MonoStyles.Small)
    }
    Hairline()
}

/**
 * One reviewed field: the label above the value. Every address is shown in
 * full, in groups of four (see [chunkedAddress]); a value that is a name
 * and an address ("PancakeSwap Smart Router 0x...") keeps the name on its
 * own line, and a note after the address ("(this account)") on the next.
 * Amounts are large and yellow (smaller when long, never cut).
 */
@Composable
private fun FieldRow(label: String, value: String, kind: FieldKind) {
    val parts = splitAddress(value)
    val amount = kind == FieldKind.AMOUNT || kind == FieldKind.TOKEN_AMOUNT
    Column(Modifier.fillMaxWidth().padding(vertical = Dimens.S3)) {
        // The core's label as written (it may be an ABI or EIP-712 name).
        FieldLabel(label, caps = false)
        Spacer(Modifier.height(Dimens.S1))
        if (parts == null) {
            FieldValue(value, amount)
        } else {
            parts.name?.let { FieldValue(it, amount) }
            AddressText(parts.address)
            parts.note?.let { Text(it, color = Tokens.TextMuted, style = MaterialTheme.typography.bodyLarge) }
        }
    }
    Hairline()
}

@Composable
private fun FieldValue(text: String, amount: Boolean) {
    if (amount) {
        Text(
            text,
            style = if (text.length <= 22) MaterialTheme.typography.headlineMedium else MaterialTheme.typography.titleLarge,
            color = Tokens.Yellow,
        )
    } else {
        Text(text, color = Tokens.Text, style = MaterialTheme.typography.bodyLarge)
    }
}

/** A value split around its one address: "[name] 0x... [(note)]". */
internal class AddressParts(val name: String?, val address: String, val note: String?)

private val ADDRESS_IN_VALUE = Regex("0x[0-9a-fA-F]{40}(?![0-9a-fA-F])")
private val NAME_ADDRESS_NOTE = Regex("^(?:(.*\\S)\\s+)?(0x[0-9a-fA-F]{40})(?:\\s+(\\(.*\\)))?$")

/**
 * Splits [value] when it holds exactly one address, at the end or followed
 * only by a bracketed note. Anything else (two addresses, an address inside
 * a sentence) returns null and is shown as written.
 */
internal fun splitAddress(value: String): AddressParts? {
    if (ADDRESS_IN_VALUE.findAll(value).count() != 1) return null
    val m = NAME_ADDRESS_NOTE.matchEntire(value) ?: return null
    return AddressParts(m.groupValues[1].ifEmpty { null }, m.groupValues[2], m.groupValues[3].ifEmpty { null })
}

@Composable
fun SignedScreen(vm: AppViewModel) {
    val encoder = vm.signature
    SignedContent(
        qr = encoder?.let { enc ->
            { modifier: Modifier ->
                val animated = remember(enc) { enc.partCount() > 1u }
                // Done closes the encoder before this screen leaves composition;
                // a frame tick in between must not touch the freed object.
                AnimatedUrSource(key = enc, animated = animated, nextPart = { runCatching { enc.nextPart() }.getOrNull() }, modifier = modifier)
            }
        },
        onDone = { vm.navigate(Screen.KeySets) },
    )
}

/** The signature QR ([qr], null when there is none) and Done. */
@Composable
fun SignedContent(qr: (@Composable (Modifier) -> Unit)?, onDone: () -> Unit) {
    Page(
        null,
        onBack = null,
        header = if (qr == null) null else {
            {
                Column(Modifier.fillMaxWidth().concrete()) {
                    Row(
                        Modifier.fillMaxWidth().padding(horizontal = Dimens.Gutter, vertical = Dimens.S6),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(
                                "SIGNED.",
                                style = MaterialTheme.typography.displayLarge,
                                color = Tokens.Yellow,
                                modifier = Modifier.semantics { heading() },
                            )
                            Spacer(Modifier.height(Dimens.S2))
                            Text("Hand it back.", style = MaterialTheme.typography.titleLarge)
                        }
                        Image(
                            painterResource(R.drawable.bunker_signed),
                            contentDescription = "A signed QR code coming out of the bunker",
                            modifier = Modifier.width(96.dp).height(64.dp),
                        )
                    }
                    Rule()
                }
            }
        },
    ) {
        if (qr == null) {
            Text("Nothing to show.", color = Tokens.TextMuted)
        } else {
            Text("Scan this with the wallet or website that asked.", color = Tokens.TextMuted, style = MaterialTheme.typography.bodyLarge)
            Spacer(Modifier.height(Dimens.S4))
            QrFrame { qr(Modifier) }
        }
        Spacer(Modifier.height(Dimens.S6))
        Button(onClick = onDone, modifier = Modifier.fillMaxWidth()) { Text("Done") }
    }
}
