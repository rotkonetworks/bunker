package net.rotko.bunker.ui

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import net.rotko.bunker.AppViewModel
import net.rotko.bunker.ImportDecision
import net.rotko.bunker.Screen
import net.rotko.bunker.StoredTokenList
import uniffi.bunker_core.TokenListInfo
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

private val ISSUED = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm 'UTC'").withZone(ZoneOffset.UTC)

private fun issued(info: TokenListInfo): String =
    runCatching { ISSUED.format(Instant.ofEpochSecond(info.issuedAt.toLong())) }.getOrElse { "${info.issuedAt} (unix seconds)" }

private fun chainLabel(chainId: Long): String = when (chainId) {
    56L -> "BNB Smart Chain (chain 56)"
    97L -> "BSC testnet (chain 97)"
    else -> "chain $chainId"
}

@Composable
private fun TokenListFacts(info: TokenListInfo) {
    InfoRow("List", "#${info.sequence}", mono = false)
    InfoRow("Issued", issued(info), mono = false)
    InfoRow("Tokens", info.count.toString(), mono = false)
    InfoRow("For", chainLabel(info.chainId.toLong()), mono = false)
}

/** The confirmation screen after a ur:bunker-token-list scan. */
@Composable
fun TokenListImportScreen(vm: AppViewModel) {
    val pending = vm.pendingTokenList
    val refusal = vm.tokenListRefusal
    Page("Import token list", onBack = { vm.back() }) {
        when {
            refusal != null -> {
                AlertBox("Bunker will not import this list", listOf(refusal))
                Spacer(Modifier.height(16.dp))
                Button(onClick = { vm.back() }, modifier = Modifier.fillMaxWidth()) { Text("Back") }
            }
            pending == null -> {
                Text("Checking the token list signature...", color = Tokens.TextMuted)
                ErrorText(vm.error)
            }
            else -> {
                val info = pending.info
                Text(
                    "This list is signed with the token list key built into this app. Its symbols and decimals " +
                        "are shown on reviews, marked \"token list #${info.sequence}\".",
                    color = Tokens.TextMuted,
                )
                Spacer(Modifier.height(16.dp))
                Card { TokenListFacts(info) }
                Spacer(Modifier.height(12.dp))
                if (info.ignored.isNotEmpty()) {
                    AlertBox("Entries Bunker will ignore", info.ignored)
                    Spacer(Modifier.height(12.dp))
                }
                when (val d = pending.decision) {
                    is ImportDecision.Accept -> {
                        Text(
                            if (d.replaces != null) "Replaces list #${d.replaces}." else "No list is stored for this chain yet.",
                            fontWeight = FontWeight.SemiBold,
                        )
                        Spacer(Modifier.height(20.dp))
                        Button(onClick = { vm.importTokenList() }, enabled = !vm.busy, modifier = Modifier.fillMaxWidth().height(52.dp)) {
                            Text("Import")
                        }
                    }
                    is ImportDecision.Rollback -> AlertBox(
                        "Older than the list already accepted",
                        listOf(
                            "This is list #${info.sequence}, but list #${d.highest} was already accepted for this chain. " +
                                "An older list could bring back entries the newer one corrected, so it is refused. " +
                                "Only Wipe resets this.",
                        ),
                    )
                    ImportDecision.StateUnknown -> AlertBox(
                        "Cannot check the list's age",
                        listOf("The token list record failed its integrity check. Wipe Bunker to reset it."),
                    )
                }
                ErrorText(vm.error)
                Spacer(Modifier.height(8.dp))
                OutlinedButton(onClick = { vm.back() }, modifier = Modifier.fillMaxWidth()) { Text("Cancel") }
            }
        }
    }
}

/** The token list part of Settings. */
@Composable
fun TokenListSettings(vm: AppViewModel) = TokenListSettingsContent(
    enabled = vm.tokenListsEnabled,
    lists = vm.tokenLists,
    problems = vm.tokenListProblems,
    onScan = { vm.navigate(Screen.Scan) },
    onRemove = { vm.removeTokenList(it) },
)

@Composable
fun TokenListSettingsContent(
    enabled: Boolean,
    lists: Map<Long, StoredTokenList>,
    problems: List<String>,
    onScan: () -> Unit,
    onRemove: (Long) -> Unit,
) {
    if (!enabled) {
        Text(
            "This build has no token list key, so it cannot import token lists. It shows only its built-in tokens.",
            color = Tokens.TextMuted,
        )
    } else {
        if (lists.isEmpty()) {
            Text("No token list. Bunker shows only its built-in tokens.", color = Tokens.TextMuted)
            Spacer(Modifier.height(8.dp))
        }
        lists.toSortedMap().forEach { (chain, list) -> StoredList(list) { onRemove(chain) } }
        OutlinedButton(onClick = onScan, modifier = Modifier.fillMaxWidth()) {
            Text("Scan a token list")
        }
    }
    if (problems.isNotEmpty()) {
        Spacer(Modifier.height(8.dp))
        AlertBox(null, problems)
    }
}

@Composable
private fun StoredList(list: StoredTokenList, onRemove: () -> Unit) {
    Card { TokenListFacts(list.info) }
    Spacer(Modifier.height(8.dp))
    OutlinedButton(
        onClick = onRemove,
        colors = ButtonDefaults.outlinedButtonColors(contentColor = Tokens.Error),
        modifier = Modifier.fillMaxWidth(),
    ) { Text("Remove token list") }
    Text(
        "Removing keeps the record of list #${list.info.sequence}, so an older list stays refused.",
        color = Tokens.TextMuted,
        style = MaterialTheme.typography.bodySmall,
    )
    Spacer(Modifier.height(12.dp))
}
