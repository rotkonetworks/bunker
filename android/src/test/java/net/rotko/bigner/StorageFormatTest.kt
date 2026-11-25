package net.rotko.bigner

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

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
        assertNull(PublicAccount.decode(text.replace("bigner-public-v3", "bigner-public-v2")))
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

    private fun hmac(key: ByteArray): (ByteArray) -> ByteArray = { data ->
        Mac.getInstance("HmacSHA256").run {
            init(SecretKeySpec(key, "HmacSHA256"))
            doFinal(data)
        }
    }

    private val mac = hmac(ByteArray(32) { it.toByte() })

    @Test
    fun sealedCacheRoundTrips() {
        val sealed = PublicAccount.seal(account, mac)
        assertEquals(account, PublicAccount.open(sealed, mac))
        val text = String(sealed, Charsets.UTF_8)
        assertEquals(PublicAccount.encode(account), text.substringBeforeLast("mac="))
        // RFC 4231-style sanity: the MAC line is HMAC-SHA256 of the body in hex.
        val body = PublicAccount.encode(account).toByteArray(Charsets.UTF_8)
        val want = mac(body).joinToString("") { "%02x".format(it.toInt() and 0xff) }
        assertEquals("mac=$want\n", text.substring(text.lastIndexOf("mac=")))
    }

    /** Reviewer finding M2: a cached xpub swapped for another wallet's. */
    @Test
    fun sealedCacheRejectsTampering() {
        val sealed = String(PublicAccount.seal(account, mac), Charsets.UTF_8)
        val otherXpub =
            "[73c5da0a/44'/60'/0']xpub6Bh6Cg7bvjFdW6VEAaZmsyhZh86WdJ9Kr5aqqY5LN7UFLpxTrxsiys213UCu8MAYjcq5JhF7jzZXvruGfWfPbxqsByNNhwWaNQRuhP3JcC3"
        val swapped = sealed.replace(XPUB, otherXpub)
        // Still a well-formed cache, so only the MAC can catch it.
        assertEquals(otherXpub, PublicAccount.decode(swapped.substringBeforeLast("mac="))?.accountXpub)
        assertNull(PublicAccount.open(swapped.toByteArray(), mac))
        // Another key, no MAC line, a truncated or upper-case MAC, a flipped body byte.
        assertNull(PublicAccount.open(sealed.toByteArray(), hmac(ByteArray(32))))
        assertNull(PublicAccount.open(PublicAccount.encode(account).toByteArray(), mac))
        assertNull(PublicAccount.open(sealed.dropLast(2).plus("\n").toByteArray(), mac))
        assertNull(PublicAccount.open(sealed.substringBeforeLast("mac=").plus(sealed.substringAfterLast("mac=").uppercase()).toByteArray(), mac))
        assertNull(PublicAccount.open(sealed.replace("addr=0x9858", "addr=0x9859").toByteArray(), mac))
        assertNull(PublicAccount.open(byteArrayOf(), mac))
        assertNull(PublicAccount.open(byteArrayOf(0xff.toByte(), '\n'.code.toByte()), mac))
        // A v2 cache (no MAC) is refused even if a MAC line is appended for it.
        val v2 = PublicAccount.encode(account).replace("bigner-public-v3", "bigner-public-v2").toByteArray()
        val v2mac = "mac=" + mac(v2).joinToString("") { "%02x".format(it.toInt() and 0xff) } + "\n"
        assertNull(PublicAccount.open(v2 + v2mac.toByteArray(), mac))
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
