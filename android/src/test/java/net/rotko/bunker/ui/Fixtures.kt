package net.rotko.bunker.ui

import net.rotko.bunker.AirGapStatus
import net.rotko.bunker.KeySet
import net.rotko.bunker.KeySetRef
import net.rotko.bunker.PublicAccount
import net.rotko.bunker.SeedState
import net.rotko.bunker.StoredTokenList
import net.rotko.bunker.WalletProfile
import net.rotko.bunker.WordPicker
import uniffi.bunker_core.FieldKind
import uniffi.bunker_core.ReviewField
import uniffi.bunker_core.ReviewKind
import uniffi.bunker_core.TokenListInfo
import uniffi.bunker_core.TxReview

/**
 * Fake state for the screenshot tests. Nothing here is a real seed or a
 * real account: the "words" are made-up syllables (not BIP39 words), the
 * addresses and fingerprints are invented. Field labels and value formats
 * are copied from what the core produces for real chain-56 calldata
 * (rust/core/tests/pancakeswap_vectors.txt), so long values wrap as they
 * would on the phone.
 */
object Fixtures {
    val sealed = AirGapStatus(airplaneMode = true, wifi = false, bluetooth = false, nfc = false)
    val exposed = AirGapStatus(airplaneMode = false, wifi = true, bluetooth = false, nfc = false)

    private const val ME = "0x9F3c2A71e0B54d8C6a1E7b2D40f5C93aE18b7D25"
    private val addresses = listOf(
        ME,
        "0x41dE8b07C2a95F3e6D18c4B7a0E2f95c3D7A61b8",
        "0xC07a3E5b91D24f8A6e0B3c7D52a9F1e84B6d2C03",
        "0x2B8e61D4f0A73c95E1b6D8a4C2f07E39d5A1B6c7",
        "0xE5a0C3d7B91f2E84a6D0c5B3e7F1a92D4c8B06e1",
    )

    private fun account(fp: String, first: String, wallet: WalletProfile) = PublicAccount(
        fingerprint = fp,
        addresses = listOf(first) + addresses.drop(1),
        exportParts = listOf("ur:crypto-hdkey/fake"),
        accountXpub = "[$fp/44'/60'/0']xpub-fake",
        wallet = wallet,
    )

    private val bip39 = WalletProfile(WalletProfile.Kind.BIP39, 24, "24-word recovery phrase")
    private val slip39 = WalletProfile(WalletProfile.Kind.SLIP39, 20, "SLIP-39 shares: any 2 of 3")

    val main = KeySet(1, "Main", account("3fa91c0e", ME, bip39), SeedState.Ready)
    val vault = KeySet(2, "Family vault", account("b7204d6a", "0x7Dc2E9a14B0f53e8A6c1D9b27F4e0A3c58B1d6E2", slip39), SeedState.Ready)
    val notLoaded = KeySet(3, "Old phone", null, SeedState.Ready)
    val lockedOut = KeySet(4, "Travel", account("0c5e8f21", "0x5aB3c7D1e9F02a4B6c8D0e2F4a6B8c0D2e4F6a8B", bip39), SeedState.Invalidated)

    val mainRef = KeySetRef(1, "Main", "3fa91c0e")

    /** 2048 sorted made-up words (consonant-vowel syllables), so WordPicker accepts them. None is a BIP39 word. */
    val fakeWordlist: List<String> = buildList {
        val c = "bdfgklmnprstvz"
        val v = "aeiou"
        outer@ for (a in c) for (b in v) for (d in c) for (e in v) {
            add("$a$b$d$e" + "n")
            if (size == WordPicker.WORD_COUNT) break@outer
        }
    }.sorted()

    /** 24 of the made-up words. Test data, not a seed. */
    val fakePhrase: List<String> = fakeWordlist.filterIndexed { i, _ -> i % 83 == 7 }.take(24)

    private fun f(label: String, value: String, kind: FieldKind = FieldKind.RAW) = ReviewField(label, value, kind)

    private fun review(
        title: String,
        fields: List<ReviewField>,
        details: List<ReviewField> = emptyList(),
        warnings: List<String> = emptyList(),
        chain: ULong = 56u,
        kind: ReviewKind = ReviewKind.TRANSACTION,
        notice: String? = null,
        txType: String = "EIP-1559",
    ) = TxReview(
        title = title,
        chainName = if (chain == 97uL) "BNB Smart Chain Testnet" else "BNB Smart Chain",
        chainId = chain,
        isTestnet = chain == 97uL,
        fromAddress = ME,
        accountIndex = 0u,
        txType = txType,
        fields = fields,
        details = details,
        warnings = warnings,
        signingHash = "0x6f1e0c2b9a47d35e8c1f04ab92d7e63c5b08f14a2e9d7c36b5a1f08e4d2c9b73",
        requestId = "5b1c2e8a-7d3f-4e09-9a61-0c4b8f2d7e15",
        kind = kind,
        notice = notice,
    )

    private val fees = listOf(
        f("Max network fee", "0.000063 BNB", FieldKind.AMOUNT),
        f("Gas limit", "21000"),
        f("Max fee per gas", "3 gwei"),
        f("Max priority fee", "1 gwei"),
        f("Nonce", "42"),
    )

    val transfer = review(
        "Send BNB",
        listOf(
            f("To", "0x1c102c5B76437Da2442eCEc76214B28660706d05", FieldKind.ADDRESS),
            f("Amount", "1.25 BNB", FieldKind.AMOUNT),
        ) + fees,
    )

    /** PancakeSwap Infinity Universal Router: Permit2 allowance + swap + transfer, as the core shows it. */
    val swap = review(
        "Permit2 allowance + Swap + Transfer from router",
        listOf(
            f("Protocol", "PancakeSwap"),
            f("Contract", "PancakeSwap Infinity Universal Router 0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB"),
            f("Deadline", "2026-11-26 12:05:46 UTC"),
            f("Step 1 of 3", "Permit2 allowance"),
            f("1. Token", "Unknown token 0x544028231562a43b106FbceCA722B65Cb5C861b0"),
            f("1. Allowance", "Unlimited", FieldKind.TOKEN_AMOUNT),
            f("1. Spender", "0xd9C500DfF816a1Da21A48A732d3498Bf09dc9AEB (this router)"),
            f("1. Allowance expires", "2026-11-27 12:05:46 UTC"),
            f("1. Signature valid until", "2026-11-27 12:05:46 UTC"),
            f("Step 2 of 3", "Swap"),
            f("2. Pay", "27026171000 raw units of unknown token 0x544028231562a43b106FbceCA722B65Cb5C861b0", FieldKind.TOKEN_AMOUNT),
            f("2. Receive at least", "27.097665244804973689 USDT", FieldKind.TOKEN_AMOUNT),
            f("2. Recipient", "$ME (this account)"),
            f("2. Paid from", "this account (through Permit2)"),
            f("2. Pools", "PancakeSwap v2"),
            f("Step 3 of 3", "Transfer from router"),
            f("3. Amount", "0 BNB", FieldKind.TOKEN_AMOUNT),
            f("3. From", "tokens held by the router"),
            f("3. Recipient", "0x3d7295cDafD0d65E27a63CAE1625f9f3DC1419ef"),
            f("BNB sent with call", "0 BNB", FieldKind.AMOUNT),
        ) + fees,
        details = listOf(
            f("Step 1: permitSingle.details.nonce", "5"),
            f(
                "Step 1: signature",
                "0x652cdb48d36c8330c690b3e32269516097aff143b855d756f8f8b11e390e76581ee50fcb5ff51c86894a9916b52f15d4479ab6e2e0e24cbf11b0b90fbde8d4931c (65 bytes)",
            ),
            f("Step 2: path", "unknown token 0x544028231562a43b106FbceCA722B65Cb5C861b0 -> USDT 0x55d398326f99059fF775485246999027B3197955"),
        ),
        warnings = listOf(
            "Step 1: token 0x544028231562a43b106FbceCA722B65Cb5C861b0 is not in Bunker's token list; the allowance is in the token's raw units.",
            "Step 1: unlimited Permit2 allowance: the spender can move all of this token from this account until the allowance expires.",
            "Step 3: the transfer goes to 0x3d7295cDafD0d65E27a63CAE1625f9f3DC1419ef, which is not this account.",
        ),
    )

    /** PancakeSwap Smart Router exactInputSingle, a plain swap. */
    val simpleSwap = review(
        "Swap",
        listOf(
            f("Protocol", "PancakeSwap"),
            f("Contract", "PancakeSwap Smart Router 0x13f4EA83D0bd40E75C8222255bc855a974568Dd4"),
            f("Amount to send", "1.9382 USDT", FieldKind.TOKEN_AMOUNT),
            f("Minimum to receive", "0.0031 WBNB", FieldKind.TOKEN_AMOUNT),
            f("Pool fee", "0.25 %"),
            f("Recipient", "$ME (this account)"),
            f("BNB sent with call", "0 BNB", FieldKind.AMOUNT),
        ) + fees,
        details = listOf(f("params.sqrtPriceLimitX96", "0")),
    )

    /** EIP-2612 permit: typed data, with the off-chain notice and warnings. */
    val permit = review(
        "Permit token spending",
        listOf(
            f("Token", "USDT 0x55d398326f99059fF775485246999027B3197955"),
            f("Owner", "$ME (this account)"),
            f("Spender", "0x31c2F6fcFf4F8759b3Bd5Bf0e1084A055615c768", FieldKind.ADDRESS),
            f("Allowance", "Unlimited", FieldKind.TOKEN_AMOUNT),
            f("Valid until", "never expires (115792089237316195423570985008687907853269984665640564039457584007913129639935)"),
            f("Permit nonce", "0"),
        ),
        details = listOf(f("domain.version", "1")),
        warnings = listOf("Unlimited permit: the spender can move all of this token from this account, now and later."),
        kind = ReviewKind.TYPED_DATA,
        notice = "Off-chain signature. Signing this can let 0x31c2F6fcFf4F8759b3Bd5Bf0e1084A055615c768 take USDT from this " +
            "account later, without another approval or transaction.",
        txType = "EIP-712 typed data",
    )

    val testnetSwap = review(
        "Swap",
        listOf(
            f("Protocol", "PancakeSwap"),
            f("Contract", "PancakeSwap Smart Router 0x9a489505a00cE272eAa5e07Dba6491314CaE3796"),
            f("Amount to send", "0.01 tBNB", FieldKind.AMOUNT),
            f("Minimum to receive", "3.912 CAKE", FieldKind.TOKEN_AMOUNT),
            f("Recipient", "$ME (this account)"),
        ) + fees,
        chain = 97u,
    )

    const val refusal = "This is a contract call Bunker cannot show (function 0x38ed1739). It was not signed."

    const val testnetRefusal = "This is a BNB Smart Chain Testnet request (chain 97). Turn on Testnet in Settings to sign it."

    val tokenList = StoredTokenList(ByteArray(0), TokenListInfo(7u, 1_795_000_000u, 214u, 56u, emptyList()))

    /** A short, static signature UR (one frame). */
    const val signatureUr = "UR:ETH-SIGNATURE/OEADTPDAGDNDCAWMGTFRKIGRPMNDUTDNBTKGFSSBJNAOHDFZDKSTMSFTWZLNTMFNDYFWJSZOHHWFPKSTFPRFPESNWLWZOLDDOYTSWEOEMKISFLAXHPMWDBNYKOSNEOLPLMYAMNSAOLNSEMWZTRSTLHSPMKAXAAIBNCPKNSPRTONLYFTRRSOTBWSWNSYWS"
}
