package net.rotko.bunker

/**
 * Logic of the built-in recovery phrase keyboard: the user taps letters and
 * picks a word from the list, so no system keyboard (IME) or clipboard ever
 * sees the phrase. The lists come from the core (`bip39EnglishWords()`,
 * 2048 words, or `slip39EnglishWords()`, [SLIP39_WORD_COUNT] words for
 * SLIP-39 shares); pure Kotlin so it can be tested on the host.
 */
class WordPicker(wordlist: List<String>, expectedSize: Int = WORD_COUNT) {
    private val words: List<String> = wordlist.toList()

    init {
        require(words.size == expectedSize) { "the word list has $expectedSize words, got ${words.size}" }
        require(words.all { w -> w.isNotEmpty() && w.all { it in 'a'..'z' } }) { "the words are a-z" }
        require(words.zipWithNext().all { (a, b) -> a < b }) { "the list is sorted" }
    }

    /** Words starting with [prefix], at most [limit]. Nothing for an empty prefix. */
    fun matches(prefix: String, limit: Int = MAX_SUGGESTIONS): List<String> =
        if (prefix.isEmpty()) emptyList() else words.asSequence().filter { it.startsWith(prefix) }.take(limit).toList()

    /** Letters that keep [prefix] the start of at least one word; the keyboard enables only these. */
    fun nextLetters(prefix: String): Set<Char> =
        words.asSequence().filter { it.length > prefix.length && it.startsWith(prefix) }.map { it[prefix.length] }.toSet()

    /** Whether [word] is in the list. */
    fun isWord(word: String): Boolean = words.binarySearch(word) >= 0

    companion object {
        const val WORD_COUNT = 2048
        const val SLIP39_WORD_COUNT = 1024
        const val MAX_SUGGESTIONS = 8
        val PHRASE_LENGTHS = listOf(12, 15, 18, 21, 24)
    }
}
