package net.rotko.bunker

import java.io.File

/** The two Android Keystore aliases that belong to one key set. */
data class KeySetAliases(val seed: String, val cacheMac: String)

/**
 * Where each key set lives: its files under `keysets/<id>/` in the no-backup
 * directory, and its two Keystore keys.
 *
 * ```
 * keysets/last-id         highest id ever given out (ids are never reused)
 * keysets/<id>/seed.bin   SeedBlob: the wallet secret, AES-GCM under aliases(id).seed
 * keysets/<id>/public.txt PublicAccount.seal'ed cache, HMAC under aliases(id).cacheMac
 * keysets/<id>/name.txt   KeySetName.seal'ed name, HMAC under aliases(id).cacheMac
 * ```
 *
 * A key set exists when its `seed.bin` does. Key set 1 keeps the aliases the
 * single-wallet app used (`bunker.seed.v1`, `bunker.cache-mac.v1`): Keystore
 * keys cannot be renamed, so [migrate] moves only files.
 *
 * Pure file handling: the Keystore is reached only through [deleteAlias], so
 * the layout, the migration and deletion are unit-tested on the JVM.
 */
class KeySetFiles(private val root: File, private val deleteAlias: (String) -> Unit) {
    val dir: File = File(root, DIR)

    fun seedFile(id: Int) = File(setDir(id), SEED_FILE)
    fun cacheFile(id: Int) = File(setDir(id), CACHE_FILE)
    fun nameFile(id: Int) = File(setDir(id), NAME_FILE)
    private fun setDir(id: Int): File {
        require(id > 0) { "key set ids start at 1" }
        return File(dir, id.toString())
    }

    /** Ids of the stored key sets (those with a seed file), ascending. */
    fun ids(): List<Int> = (dir.listFiles() ?: emptyArray())
        .mapNotNull { f -> f.name.toIntOrNull()?.takeIf { it > 0 && f.name == it.toString() && f.isDirectory } }
        .filter { seedExists(it) }
        .sorted()

    private fun seedExists(id: Int): Boolean {
        val f = seedFile(id)
        // AtomicFile's legacy backup counts: AtomicFile restores it on read.
        return f.exists() || File(f.path + ".bak").exists()
    }

    /** The highest id ever handed out, or 0. */
    fun lastId(): Int {
        val recorded = runCatching { File(dir, LAST_ID_FILE).readText().trim().toInt() }.getOrDefault(0)
        val onDisk = (dir.listFiles() ?: emptyArray()).mapNotNull { it.name.toIntOrNull() }.maxOrNull() ?: 0
        return maxOf(recorded, onDisk, 0)
    }

    /**
     * A new, never-used id with an empty directory. The id is recorded before
     * it is returned, so a crash never hands it out twice.
     */
    fun allocate(): Int {
        // Id 1 means 0.1's Keystore alias: while 0.1's seed file is still
        // unmigrated (a failed migration), a new key set must not take it,
        // or making its key would delete the old wallet's.
        val legacy = legacySource(File(root, LEGACY_SEED_FILE)) != null
        val id = (lastId() + 1).let { if (it == 1 && legacy) 2 else it }
        dir.mkdirs()
        writeLastId(id)
        check(setDir(id).mkdirs() || setDir(id).isDirectory) { "cannot create key set directory" }
        return id
    }

    private fun writeLastId(id: Int) {
        val tmp = File(dir, "$LAST_ID_FILE.new")
        tmp.writeText(id.toString())
        if (!tmp.renameTo(File(dir, LAST_ID_FILE))) {
            tmp.delete()
            throw java.io.IOException("cannot record key set id")
        }
    }

    /**
     * Moves the single wallet of Bunker 0.1 (`seed.v1.bin` and `public.txt` in
     * the no-backup directory) into key set 1, whose default name is "Main".
     * Only renames within one file system: the encrypted bytes and the Keystore
     * keys are untouched. Safe to run at every start and after a crash part
     * way: a legacy file is moved only when its destination does not exist,
     * and is never deleted otherwise.
     *
     * Returns true when anything was moved.
     */
    fun migrate(): Boolean {
        val legacySeed = legacySource(File(root, LEGACY_SEED_FILE))
        val legacyCache = legacySource(File(root, LEGACY_CACHE_FILE))
        if (legacySeed == null && legacyCache == null) return false
        // A legacy cache whose seed is neither in place nor already moved
        // describes no wallet: leave it alone (Wipe removes it).
        if (legacySeed == null && !seedExists(1)) return false
        dir.mkdirs()
        if (lastId() < 1) writeLastId(1)
        setDir(1).mkdirs()
        var moved = false
        if (legacySeed != null && !seedExists(1)) {
            if (!legacySeed.renameTo(seedFile(1))) throw java.io.IOException("cannot move the wallet into key set 1")
            moved = true
        }
        if (legacyCache != null && !cacheFile(1).exists()) {
            // The cache can always be rebuilt by an unlock: a failed move is not fatal.
            moved = legacyCache.renameTo(cacheFile(1)) || moved
        }
        return moved
    }

    /** [base], or AtomicFile's legacy backup of it when only that exists. */
    private fun legacySource(base: File): File? = when {
        base.exists() -> base
        File(base.path + ".bak").exists() -> File(base.path + ".bak")
        else -> null
    }

    /**
     * Deletes key set [id]: its directory, then its two Keystore keys. No
     * other key set's files or keys are touched.
     */
    fun delete(id: Int) {
        setDir(id).deleteRecursively()
        aliases(id).let {
            deleteAlias(it.seed)
            deleteAlias(it.cacheMac)
        }
    }

    /**
     * Deletes every key set and every alias that any id up to [lastId] could
     * have used (orphans from an interrupted store included), and the legacy
     * single-wallet files.
     */
    fun wipeAll() {
        val last = lastId()
        dir.deleteRecursively()
        listOf(LEGACY_SEED_FILE, LEGACY_CACHE_FILE).forEach { name ->
            File(root, name).delete()
            File(root, "$name.bak").delete()
            File(root, "$name.new").delete()
        }
        for (id in 1..maxOf(last, 1)) {
            aliases(id).let {
                deleteAlias(it.seed)
                deleteAlias(it.cacheMac)
            }
        }
    }

    companion object {
        const val DIR = "keysets"
        const val SEED_FILE = "seed.bin"
        const val CACHE_FILE = "public.txt"
        const val NAME_FILE = "name.txt"
        private const val LAST_ID_FILE = "last-id"

        /** Bunker 0.1's single wallet, in the no-backup directory. */
        const val LEGACY_SEED_FILE = "seed.v1.bin"
        const val LEGACY_CACHE_FILE = "public.txt"

        /** Key set 1 keeps 0.1's aliases; every other id has its own. */
        fun aliases(id: Int): KeySetAliases {
            require(id > 0) { "key set ids start at 1" }
            return if (id == 1) {
                KeySetAliases("bunker.seed.v1", "bunker.cache-mac.v1")
            } else {
                KeySetAliases("bunker.seed.v1.ks$id", "bunker.cache-mac.v1.ks$id")
            }
        }

        /** The name a key set shows when it has no valid name file. */
        fun defaultName(id: Int): String = if (id == 1) "Main" else "Key set $id"
    }
}

/**
 * A key set's user-given name, sealed with that key set's cache HMAC key and
 * bound to its id, so a name file cannot be swapped between key sets.
 */
object KeySetName {
    private const val HEADER = "bunker-keyset-name-v1"
    const val MAX_LENGTH = 32

    /** The trimmed name, or null when it is empty, too long or has control characters. */
    fun clean(name: String): String? {
        val t = name.trim()
        if (t.isEmpty() || t.length > MAX_LENGTH) return null
        if (t.any { it.isISOControl() || it == ' ' || it == ' ' }) return null
        return t
    }

    fun seal(id: Int, name: String, mac: (ByteArray) -> ByteArray): ByteArray {
        val n = requireNotNull(clean(name)) { "bad key set name" }
        val body = "$HEADER\nid=$id\nname=$n\n".toByteArray(Charsets.UTF_8)
        return body + "mac=${hex(mac(body))}\n".toByteArray(Charsets.UTF_8)
    }

    /** The name, or null on a wrong MAC, another id or a malformed file. */
    fun open(id: Int, file: ByteArray, mac: (ByteArray) -> ByteArray): String? {
        val text = runCatching { Charsets.UTF_8.newDecoder().decode(java.nio.ByteBuffer.wrap(file)).toString() }.getOrNull()
            ?: return null
        val lines = text.split('\n')
        if (lines.size != 5 || lines[4].isNotEmpty() || lines[0] != HEADER || lines[1] != "id=$id") return null
        if (!lines[2].startsWith("name=") || !lines[3].startsWith("mac=")) return null
        val body = (lines.take(3).joinToString("\n") + "\n").toByteArray(Charsets.UTF_8)
        val want = hex(mac(body)).toByteArray(Charsets.US_ASCII)
        val got = lines[3].removePrefix("mac=").toByteArray(Charsets.US_ASCII)
        if (!java.security.MessageDigest.isEqual(want, got)) return null
        val name = lines[2].removePrefix("name=")
        return clean(name)?.takeIf { it == name }
    }

    private fun hex(b: ByteArray): String = b.joinToString("") { "%02x".format(it.toInt() and 0xff) }
}
