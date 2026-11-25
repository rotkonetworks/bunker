package net.rotko.bigner

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class WordPickerTest {
    /** A stand-in list with the real list's shape: 2048 sorted a-z words. */
    private val list: List<String> = buildList {
        addAll(listOf("abandon", "ability", "able", "about", "above", "absent", "zoo"))
        var i = 0
        while (size < WordPicker.WORD_COUNT) {
            add("m" + Integer.toString(i++, 26).map { c -> if (c.isDigit()) 'a' + (c - '0') else c + 10 }.joinToString(""))
        }
    }.sorted()

    private val picker = WordPicker(list)

    @Test
    fun suggestionsFollowThePrefix() {
        assertEquals(listOf("abandon", "ability", "able", "about", "above", "absent"), picker.matches("ab"))
        assertEquals(listOf("about", "above"), picker.matches("abo"))
        assertEquals(listOf("zoo"), picker.matches("z"))
        assertEquals(emptyList<String>(), picker.matches(""))
        assertEquals(emptyList<String>(), picker.matches("abx"))
        assertEquals(3, picker.matches("ab", limit = 3).size)
    }

    @Test
    fun onlyLettersThatLeadToAWordAreEnabled() {
        assertEquals(setOf('a', 'i', 'l', 'o', 's'), picker.nextLetters("ab"))
        assertEquals(setOf('u', 'v'), picker.nextLetters("abo"))
        assertEquals(emptySet<Char>(), picker.nextLetters("zoo"))
        assertTrue('a' in picker.nextLetters(""))
        assertTrue('z' in picker.nextLetters(""))
    }

    @Test
    fun wordMembership() {
        assertTrue(picker.isWord("abandon"))
        assertFalse(picker.isWord("aband"))
        assertFalse(picker.isWord("Abandon"))
    }

    @Test
    fun refusesAListThatIsNotBip39Shaped() {
        assertThrows(IllegalArgumentException::class.java) { WordPicker(list.drop(1)) }
        assertThrows(IllegalArgumentException::class.java) { WordPicker(list.dropLast(1) + "Zoo") }
    }
}
