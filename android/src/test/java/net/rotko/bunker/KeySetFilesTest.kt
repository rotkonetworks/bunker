package net.rotko.bunker

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * Key set storage on the JVM: the layout, the 0.1 -> key sets migration,
 * isolation between key sets and Wipe. The Keystore is replaced by a
 * recorder of deleted aliases.
 */
class KeySetFilesTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val deleted = mutableListOf<String>()
    private fun files(root: File = tmp.root) = KeySetFiles(root) { deleted += it }

    /** What Bunker 0.1 left in noBackupFilesDir: a SeedBlob and a sealed cache. */
    private val legacySeed = SeedBlob(ByteArray(12) { it.toByte() }, ByteArray(48) { (it * 3).toByte() }).encode()
    private val legacyCache = "bunker-public-v3\nfp=73c5da0a\n...\nmac=00\n".toByteArray()

    private fun writeLegacy(seed: Boolean = true, cache: Boolean = true) {
        if (seed) File(tmp.root, "seed.v1.bin").writeBytes(legacySeed)
        if (cache) File(tmp.root, "public.txt").writeBytes(legacyCache)
    }

    private fun addSet(f: KeySetFiles, seed: ByteArray): Int {
        val id = f.allocate()
        f.seedFile(id).writeBytes(seed)
        f.cacheFile(id).writeBytes("cache $id".toByteArray())
        f.nameFile(id).writeBytes("name $id".toByteArray())
        return id
    }

    // ---- migration -------------------------------------------------------------------

    @Test
    fun theSingleWalletBecomesKeySetOneNamedMainByteForByte() {
        writeLegacy()
        val f = files()
        assertTrue(f.migrate())

        assertEquals(listOf(1), f.ids())
        assertArrayEquals(legacySeed, f.seedFile(1).readBytes())
        assertArrayEquals(legacyCache, f.cacheFile(1).readBytes())
        assertEquals(File(tmp.root, "keysets/1/seed.bin"), f.seedFile(1))
        // Moved, not copied: no second copy of the ciphertext stays behind.
        assertFalse(File(tmp.root, "seed.v1.bin").exists())
        assertFalse(File(tmp.root, "public.txt").exists())
        // The Keystore keys are not renamed: key set 1 uses 0.1's aliases.
        assertEquals(KeySetAliases("bunker.seed.v1", "bunker.cache-mac.v1"), KeySetFiles.aliases(1))
        assertEquals("Main", KeySetFiles.defaultName(1))
        // Nothing was deleted from the Keystore.
        assertTrue(deleted.isEmpty())
        // The blob still decodes as before (same format, same AAD).
        assertArrayEquals(SeedBlob.decode(legacySeed)!!.ciphertext, SeedBlob.decode(f.seedFile(1).readBytes())!!.ciphertext)
        // The next key set gets a new id and its own aliases.
        assertEquals(2, f.allocate())
        assertEquals(KeySetAliases("bunker.seed.v1.ks2", "bunker.cache-mac.v1.ks2"), KeySetFiles.aliases(2))
    }

    @Test
    fun migrationIsIdempotent() {
        writeLegacy()
        val f = files()
        assertTrue(f.migrate())
        assertFalse(f.migrate())
        assertFalse(files().migrate())
        assertEquals(listOf(1), f.ids())
        assertArrayEquals(legacySeed, f.seedFile(1).readBytes())
    }

    @Test
    fun aFreshInstallMigratesNothing() {
        val f = files()
        assertFalse(f.migrate())
        assertEquals(emptyList<Int>(), f.ids())
        assertEquals(1, f.allocate())
    }

    /** Killed after the seed moved, before the cache did. */
    @Test
    fun aHalfFinishedMigrationCompletes() {
        writeLegacy()
        val f = files()
        File(tmp.root, "keysets/1").mkdirs()
        File(tmp.root, "seed.v1.bin").renameTo(f.seedFile(1))
        assertTrue(f.migrate())
        assertArrayEquals(legacySeed, f.seedFile(1).readBytes())
        assertArrayEquals(legacyCache, f.cacheFile(1).readBytes())
        assertEquals(listOf(1), f.ids())
    }

    /** A legacy seed and a key set 1 seed both present: the legacy file is left alone, never deleted. */
    @Test
    fun migrationNeverOverwritesOrDeletes() {
        val f = files()
        val other = byteArrayOf(9, 9, 9)
        f.allocate().also { f.seedFile(it).writeBytes(other) }
        writeLegacy(cache = false)
        f.migrate()
        assertArrayEquals(other, f.seedFile(1).readBytes())
        assertArrayEquals(legacySeed, File(tmp.root, "seed.v1.bin").readBytes())
    }

    /** A failed migration leaves seed.v1.bin in place: id 1 (its alias) is not handed out. */
    @Test
    fun idOneIsNotGivenAwayWhileTheLegacySeedIsThere() {
        writeLegacy()
        val f = files()
        assertEquals(2, f.allocate())
        assertTrue(File(tmp.root, "seed.v1.bin").exists())
    }

    @Test
    fun aCacheWithoutASeedIsNotMigrated() {
        writeLegacy(seed = false)
        val f = files()
        assertFalse(f.migrate())
        assertEquals(emptyList<Int>(), f.ids())
        assertTrue(File(tmp.root, "public.txt").exists())
    }

    /** AtomicFile's legacy backup is what a crash during a 0.1 write leaves. */
    @Test
    fun anAtomicFileBackupIsMigratedToo() {
        File(tmp.root, "seed.v1.bin.bak").writeBytes(legacySeed)
        val f = files()
        assertTrue(f.migrate())
        assertArrayEquals(legacySeed, f.seedFile(1).readBytes())
    }

    // ---- isolation -------------------------------------------------------------------

    @Test
    fun deletingOneKeySetLeavesTheOthers() {
        writeLegacy()
        val f = files()
        f.migrate()
        val two = addSet(f, byteArrayOf(2))
        val three = addSet(f, byteArrayOf(3))
        assertEquals(listOf(1, 2, 3), f.ids())

        f.delete(two)
        assertEquals(listOf(1, 3), f.ids())
        assertFalse(File(tmp.root, "keysets/2").exists())
        // Only key set 2's two aliases.
        assertEquals(listOf("bunker.seed.v1.ks2", "bunker.cache-mac.v1.ks2"), deleted)
        // The others, byte for byte.
        assertArrayEquals(legacySeed, f.seedFile(1).readBytes())
        assertArrayEquals(legacyCache, f.cacheFile(1).readBytes())
        assertArrayEquals(byteArrayOf(3), f.seedFile(three).readBytes())
        assertArrayEquals("cache 3".toByteArray(), f.cacheFile(three).readBytes())
        assertArrayEquals("name 3".toByteArray(), f.nameFile(three).readBytes())

        deleted.clear()
        f.delete(1)
        assertEquals(listOf("bunker.seed.v1", "bunker.cache-mac.v1"), deleted)
        assertEquals(listOf(3), f.ids())
    }

    @Test
    fun idsAreNeverReused() {
        val f = files()
        val a = addSet(f, byteArrayOf(1))
        val b = addSet(f, byteArrayOf(2))
        f.delete(b)
        assertEquals(b + 1, f.allocate())
        f.delete(a)
        assertEquals(b + 2, files().allocate())
    }

    @Test
    fun aDirectoryWithoutASeedIsNotAKeySet() {
        val f = files()
        val id = f.allocate() // a store that was cancelled before writing
        assertEquals(emptyList<Int>(), f.ids())
        File(f.dir, "notanid").mkdirs()
        File(f.dir, "007").mkdirs()
        File(f.dir, "007/seed.bin").writeBytes(byteArrayOf(1))
        assertEquals(emptyList<Int>(), f.ids())
        f.seedFile(id).writeBytes(byteArrayOf(1))
        assertEquals(listOf(id), f.ids())
    }

    @Test
    fun wipeRemovesEverySetEveryAliasAndTheLegacyFiles() {
        writeLegacy()
        val f = files()
        f.migrate()
        addSet(f, byteArrayOf(2))
        f.allocate() // orphan id 3: a key may exist without a seed file
        File(tmp.root, "seed.v1.bin").writeBytes(legacySeed) // stray legacy file
        f.wipeAll()
        assertEquals(emptyList<Int>(), f.ids())
        assertFalse(f.dir.exists())
        assertFalse(File(tmp.root, "seed.v1.bin").exists())
        assertTrue(deleted.containsAll(listOf("bunker.seed.v1", "bunker.cache-mac.v1", "bunker.seed.v1.ks2", "bunker.seed.v1.ks3", "bunker.cache-mac.v1.ks3")))
    }

    @Test
    fun aliasesAreDistinctPerId() {
        val all = (1..50).flatMap { KeySetFiles.aliases(it).let { a -> listOf(a.seed, a.cacheMac) } }
        assertEquals(all.size, all.toSet().size)
        // The token list key is never a key set's.
        assertFalse(CacheMac.TOKEN_LIST_KEY_ALIAS in all)
    }

    // ---- names -----------------------------------------------------------------------

    private fun hmac(key: Int): (ByteArray) -> ByteArray = { data ->
        Mac.getInstance("HmacSHA256").run {
            init(SecretKeySpec(ByteArray(32) { key.toByte() }, "HmacSHA256"))
            doFinal(data)
        }
    }

    @Test
    fun namesAreSealedPerKeySet() {
        val sealed = KeySetName.seal(2, "  Savings  ", hmac(2))
        assertEquals("Savings", KeySetName.open(2, sealed, hmac(2)))
        // Another key set's key, another id, a flipped byte.
        assertNull(KeySetName.open(2, sealed, hmac(3)))
        assertNull(KeySetName.open(3, sealed, hmac(2)))
        assertNull(KeySetName.open(2, String(sealed).replace("Savings", "Savingz").toByteArray(), hmac(2)))
        assertNull(KeySetName.open(2, sealed + "x\n".toByteArray(), hmac(2)))
        assertEquals("Café 2 · ok", KeySetName.open(1, KeySetName.seal(1, "Café 2 · ok", hmac(1)), hmac(1)))
    }

    @Test
    fun nameRules() {
        assertNull(KeySetName.clean(""))
        assertNull(KeySetName.clean("   "))
        assertNull(KeySetName.clean("a\nb"))
        assertNull(KeySetName.clean("a\u0000"))
        assertNull(KeySetName.clean("x".repeat(KeySetName.MAX_LENGTH + 1)))
        assertEquals("x".repeat(KeySetName.MAX_LENGTH), KeySetName.clean("x".repeat(KeySetName.MAX_LENGTH)))
        assertEquals("Key set 4", KeySetFiles.defaultName(4))
    }
}
