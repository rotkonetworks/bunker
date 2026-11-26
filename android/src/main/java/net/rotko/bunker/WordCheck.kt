package net.rotko.bunker

import java.security.SecureRandom
import java.util.Locale
import java.util.Random

/**
 * The "did you write it down" check after a new phrase is shown: the user
 * types back a few words picked at random positions. Pure Kotlin so it can be
 * unit-tested on the host.
 */
object WordCheck {
    const val CHECKED_WORDS = 3

    /** Splits a normalised phrase into words. */
    fun words(phrase: String): List<String> = phrase.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }

    /** [count] distinct 0-based positions in [0, wordCount), ascending. */
    fun pickPositions(wordCount: Int, count: Int = CHECKED_WORDS, random: Random = SecureRandom()): List<Int> {
        require(wordCount > 0) { "no words" }
        require(count in 1..wordCount) { "cannot pick $count of $wordCount" }
        val picked = sortedSetOf<Int>()
        while (picked.size < count) picked += random.nextInt(wordCount)
        return picked.toList()
    }

    /** Typed answers are compared trimmed and lower-cased; BIP39 English words are ASCII. */
    fun normalise(typed: String): String = typed.trim().lowercase(Locale.ROOT)

    /**
     * Positions (from [positions]) whose answer does not match. Empty means
     * the check passed. [answers] is parallel to [positions].
     */
    fun wrongPositions(words: List<String>, positions: List<Int>, answers: List<String>): List<Int> {
        require(positions.size == answers.size) { "one answer per position" }
        return positions.zip(answers).filter { (pos, answer) ->
            pos !in words.indices || normalise(answer) != words[pos]
        }.map { it.first }
    }

    /** One word to check: [share] and [position] are 0-based. */
    data class ShareWord(val share: Int, val position: Int)

    /**
     * The check after new SLIP-39 shares are shown: [perShare] words from
     * each of [threshold] distinct shares picked at random (at least as many
     * shares as a restore needs). Sorted by share, then position.
     */
    fun pickShareWords(
        shareCount: Int,
        threshold: Int,
        wordsPerShare: Int,
        perShare: Int = WORDS_PER_SHARE,
        random: Random = SecureRandom(),
    ): List<ShareWord> {
        require(threshold in 1..shareCount) { "cannot check $threshold of $shareCount shares" }
        val shares = pickPositions(shareCount, threshold, random)
        return shares.flatMap { s -> pickPositions(wordsPerShare, perShare, random).map { ShareWord(s, it) } }
    }

    /** Checked words whose answer is wrong. [answers] is parallel to [checks]. */
    fun wrongShareWords(shares: List<List<String>>, checks: List<ShareWord>, answers: List<String>): List<ShareWord> {
        require(checks.size == answers.size) { "one answer per word" }
        return checks.zip(answers).filter { (c, a) ->
            val words = shares.getOrNull(c.share)
            words == null || c.position !in words.indices || normalise(a) != words[c.position]
        }.map { it.first }
    }

    const val WORDS_PER_SHARE = 2
}
