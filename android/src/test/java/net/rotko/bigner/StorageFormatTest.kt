package net.rotko.bigner

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** account_xpub of the "abandon ... about" test phrase, from rust/core's tests. */
private const val XPUB =
    "[73c5da0a/44'/60'/0']xpub6DCoCpSuQZB2jawqnGMEPS63ePKWkwWPH4TU45Q7LPXWuNd8TMtVxRrgjtEshuqpK3mdhaWHPFsBngh5GFZaM6si3yZdUsT8ddYM3PwnATt"

class StorageFormatTest {
    private val account = PublicAccount(
        fingerprint = "73c5da0a",
        addresses = listOf(
            "0x9858EfFD232B4033E47d90003D41EC34EcaEda94",
            "0x6Fac4D18c912343BF86fa7049364Dd4E424Ab9C0",
            "0xb6716976A3ebe8D39aCEB04372f22Ff8e6802D7A",
            "0xF3f50213C1d2e255e4B2bAD430F8A38EEF8D718E",
            "0x51cA8ff9f1C0a99f88E86B8112eA3237F55374cA",
        ),
        exportParts = listOf("ur:crypto-hdkey/1-2/lpadaocsfwcy", "ur:crypto-hdkey/2-2/lpaoaocsfwcy"),
        accountXpub = XPUB,
    )

    @Test
    fun v1CacheWithoutXpubIsRefused() {
        val v1 = "bigner-public-v1\nfp=73c5da0a\n" + account.addresses.joinToString("") { "addr=$it\n" } +
            "part=ur:crypto-hdkey/lpad\n"
        assertNull(PublicAccount.decode(v1))
    }

    @Test
    fun publicAccountRoundTrips() {
        assertEquals(account, PublicAccount.decode(PublicAccount.encode(account)))
    }

    @Test
    fun publicAccountRejectsTampering() {
        val text = PublicAccount.encode(account)
        assertNull(PublicAccount.decode(""))
        assertNull(PublicAccount.decode(text.replace("bigner-public-v2", "bigner-public-v1")))
        assertNull(PublicAccount.decode(text.replace("fp=73c5da0a", "fp=73c5da0")))
        assertNull(PublicAccount.decode(text.replace("0x9858", "0xZZ58")))
        assertNull(PublicAccount.decode(text.replace("ur:crypto-hdkey/1-2", "ur:eth-signature/1-2")))
        assertNull(PublicAccount.decode(text + "extra=1\n"))
        // Missing an address.
        assertNull(PublicAccount.decode(text.lines().filterNot { it.startsWith("addr=0x51") }.joinToString("\n")))
        // Missing, malformed, other-wallet or duplicate xpub.
        assertNull(PublicAccount.decode(text.lines().filterNot { it.startsWith("xpub=") }.joinToString("\n")))
        assertNull(PublicAccount.decode(text.replace("xpub=[", "xpub=")))
        assertNull(PublicAccount.decode(text.replace("/0']xpub", "/1']xpub")))
        assertNull(PublicAccount.decode(text.replace("xpub6", "tpub6")))
        assertNull(PublicAccount.decode(text.replace(XPUB, XPUB.dropLast(1))))
        assertNull(PublicAccount.decode(text.replace("[73c5da0a/", "[00000000/")))
        assertNull(PublicAccount.decode(text + "xpub=$XPUB\n"))
        // Duplicate fingerprint line.
        assertNull(PublicAccount.decode(text + "fp=00000000\n"))
    }

    @Test
    fun seedBlobRoundTrips() {
        val iv = ByteArray(12) { it.toByte() }
        val ct = ByteArray(40) { (it * 7).toByte() }
        val decoded = SeedBlob.decode(SeedBlob(iv, ct).encode())!!
        assertArrayEquals(iv, decoded.iv)
        assertArrayEquals(ct, decoded.ciphertext)
    }

    @Test
    fun seedBlobRejectsBadInput() {
        val good = SeedBlob(ByteArray(12), ByteArray(17)).encode()
        assertNull(SeedBlob.decode(byteArrayOf()))
        assertNull(SeedBlob.decode(byteArrayOf(2) + good.copyOfRange(1, good.size)))
        // Ciphertext shorter than tag + 1 byte.
        assertNull(SeedBlob.decode(SeedBlob(ByteArray(12), ByteArray(16)).encode()))
        // IV length out of range.
        assertNull(SeedBlob.decode(SeedBlob(ByteArray(4), ByteArray(32)).encode()))
    }

    @Test
    fun urPartsAreUpperCasedForQr() {
        assertEquals("UR:CRYPTO-HDKEY/1-2/LPAD", Qr.urForQr("ur:crypto-hdkey/1-2/lpad"))
    }
}
