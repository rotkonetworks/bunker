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
}
