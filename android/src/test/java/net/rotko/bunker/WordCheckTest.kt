package net.rotko.bunker

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Random

class WordCheckTest {
    private val words = WordCheck.words(
        "abandon ability able about above absent absorb abstract absurd abuse access accident " +
            "account accuse achieve acid acoustic acquire across act action actor actress actual",
    )

    @Test
    fun splitsOnAnyWhitespace() {
        assertEquals(listOf("a", "b", "c"), WordCheck.words("  a \n b\t\tc  "))
        assertEquals(emptyList<String>(), WordCheck.words("   "))
        assertEquals(24, words.size)
    }

    @Test
    fun positionsAreDistinctSortedAndInRange() {
        repeat(2_000) { seed ->
            val p = WordCheck.pickPositions(24, random = Random(seed.toLong()))
            assertEquals(3, p.size)
            assertEquals(p.sorted(), p)
            assertEquals(3, p.toSet().size)
            assertTrue(p.all { it in 0 until 24 })
        }
    }

    @Test
    fun everyPositionCanBePicked() {
        val seen = mutableSetOf<Int>()
        repeat(2_000) { seen += WordCheck.pickPositions(24, random = Random(it.toLong())) }
        assertEquals((0 until 24).toSet(), seen)
    }

    @Test
    fun pickAllPositionsWhenCountEqualsWords() {
        assertEquals(listOf(0, 1, 2), WordCheck.pickPositions(3, 3))
    }

    @Test(expected = IllegalArgumentException::class)
    fun cannotPickMoreThanAvailable() {
        WordCheck.pickPositions(2, 3)
    }

    @Test
    fun correctAnswersPassIgnoringCaseAndSpaces() {
        val wrong = WordCheck.wrongPositions(words, listOf(0, 11, 23), listOf(" Abandon", "ACCIDENT ", "actual"))
        assertEquals(emptyList<Int>(), wrong)
    }

    @Test
    fun wrongAnswersAreReportedByPosition() {
        val wrong = WordCheck.wrongPositions(words, listOf(0, 11, 23), listOf("abandon", "account", ""))
        assertEquals(listOf(11, 23), wrong)
    }

    @Test
    fun prefixIsNotEnough() {
        // BIP39 words are unique in 4 letters, but the check wants the whole word.
        assertEquals(listOf(0), WordCheck.wrongPositions(words, listOf(0), listOf("aban")))
    }

    @Test
    fun outOfRangePositionNeverPasses() {
        assertEquals(listOf(30), WordCheck.wrongPositions(words, listOf(30), listOf("abandon")))
    }
}
