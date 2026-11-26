package net.rotko.bunker

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Random

/** account_xpub of the "abandon ... about" test phrase, from rust/core's tests. */
private const val XPUB =
    "[73c5da0a/44'/60'/0']xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt"

class WalletProfileTest {
    private val base = PublicAccount(
        fingerprint = "73c5da0a",
        addresses = List(PublicAccount.ADDRESS_COUNT) { "0x9858EfFD232B4033E47d90003D41EC34EcaEda9$it" },
        exportParts = listOf("ur:crypto-hdkey/lpad"),
        accountXpub = XPUB,
    )
    private val slip = base.copy(wallet = WalletProfile(WalletProfile.Kind.SLIP39, 33, "SLIP-39 shares: any 2 of 3"))

    @Test
    fun walletLinesRoundTrip() {
        val text = PublicAccount.encode(slip)
        assertTrue(text.contains("kind=slip39\nwords=33\nbackup=SLIP-39 shares: any 2 of 3\n"))
        assertEquals(slip, PublicAccount.decode(text))
        val bip = base.copy(wallet = WalletProfile(WalletProfile.Kind.BIP39, 24, "24-word recovery phrase, restored from Banana Split"))
        assertEquals(bip, PublicAccount.decode(PublicAccount.encode(bip)))
        // A cache without wallet lines still decodes (the app then asks for an unlock).
        assertEquals(base, PublicAccount.decode(PublicAccount.encode(base)))
    }

    @Test
    fun walletLinesAreStrict() {
        val text = PublicAccount.encode(slip)
        assertNull(PublicAccount.decode(text.replace("kind=slip39", "kind=other")))
        assertNull(PublicAccount.decode(text.replace("words=33", "words=24")))
        assertNull(PublicAccount.decode(text.replace("words=33", "words=033")))
        assertNull(PublicAccount.decode(text.replace("backup=SLIP-39 shares: any 2 of 3\n", "")))
        assertNull(PublicAccount.decode(text.replace("any 2", "any é")))
        assertNull(PublicAccount.decode(text + "kind=slip39\n"))
        assertNull(PublicAccount.decode(text + "backup=x\n"))
    }

    @Test
    fun profileRejectsBadValues() {
        assertThrows(IllegalArgumentException::class.java) { WalletProfile(WalletProfile.Kind.BIP39, 33, "x") }
        assertThrows(IllegalArgumentException::class.java) { WalletProfile(WalletProfile.Kind.SLIP39, 20, "") }
    }

    @Test
    fun slip39PickerTakesTheShorterList() {
        val list = List(WordPicker.SLIP39_WORD_COUNT) { i -> "w" + Integer.toString(i, 26).map { c -> if (c.isDigit()) 'a' + (c - '0') else c + 10 }.joinToString("").padStart(3, 'a') }.sorted()
        val p = WordPicker(list, WordPicker.SLIP39_WORD_COUNT)
        assertTrue(p.isWord(list[0]))
        assertThrows(IllegalArgumentException::class.java) { WordPicker(list) }
        assertThrows(IllegalArgumentException::class.java) { WordPicker(list.reversed(), WordPicker.SLIP39_WORD_COUNT) }
    }

    @Test
    fun shareWordsCoverEnoughShares() {
        repeat(500) { seed ->
            val picks = WordCheck.pickShareWords(5, 3, 33, random = Random(seed.toLong()))
            assertEquals(6, picks.size)
            assertEquals(3, picks.map { it.share }.toSet().size)
            assertTrue(picks.all { it.share in 0 until 5 && it.position in 0 until 33 })
            picks.groupBy { it.share }.values.forEach { assertEquals(2, it.map { w -> w.position }.toSet().size) }
        }
        assertThrows(IllegalArgumentException::class.java) { WordCheck.pickShareWords(2, 3, 33) }
    }

    @Test
    fun shareWordAnswers() {
        val shares = listOf(listOf("academic", "acid", "acne"), listOf("zero", "zone", "zero"))
        val checks = listOf(WordCheck.ShareWord(0, 1), WordCheck.ShareWord(1, 0), WordCheck.ShareWord(1, 9))
        assertEquals(listOf(checks[2]), WordCheck.wrongShareWords(shares, checks, listOf("ACID ", "zero", "zero")))
        assertEquals(checks.take(2), WordCheck.wrongShareWords(shares, checks.take(2), listOf("acne", "")))
    }
}
