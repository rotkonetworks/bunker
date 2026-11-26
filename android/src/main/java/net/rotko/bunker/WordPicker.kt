package net.rotko.bunker

/**
 * Logic of the built-in recovery phrase keyboard: the user taps letters and
 * picks a word from the BIP39 list, so no system keyboard (IME) or clipboard
 * ever sees the phrase. The list comes from the core
 * (`bip39EnglishWords()`); pure Kotlin so it can be tested on the host.
 */
class WordPicker(wordlist: List<String>) {
    private val words: List<String> = wordlist.toList()

    init {
        require(words.size == WORD_COUNT) { "a BIP39 list has $WORD_COUNT words, got ${words.size}" }
        require(words.all { w -> w.isNotEmpty() && w.all { it in 'a'..'z' } }) { "BIP39 English words are a-z" }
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
        const val MAX_SUGGESTIONS = 8
        val PHRASE_LENGTHS = listOf(12, 15, 18, 21, 24)
    }
}
