package net.rotko.bunker.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** How review values that hold an address are split for display. */
class AddressSplitTest {
    private val a = "0x13f4EA83D0bd40E75C8222255bc855a974568Dd4"
    private val b = "0x55d398326f99059fF775485246999027B3197955"

    @Test
    fun nameThenAddress() {
        val p = splitAddress("PancakeSwap Smart Router $a")!!
        assertEquals("PancakeSwap Smart Router", p.name)
        assertEquals(a, p.address)
        assertNull(p.note)
    }

    @Test
    fun addressThenNote() {
        val p = splitAddress("$a (this account)")!!
        assertNull(p.name)
        assertEquals(a, p.address)
        assertEquals("(this account)", p.note)
    }

    @Test
    fun bareAddress() {
        val p = splitAddress(a)!!
        assertNull(p.name)
        assertEquals(a, p.address)
    }

    @Test
    fun leftAsWrittenWhenNotOneTrailingAddress() {
        assertNull(splitAddress("unknown token $a -> USDT $b"))
        assertNull(splitAddress("$a is not this account"))
        assertNull(splitAddress("1.5 BNB"))
        // 41 hex digits is not an address.
        assertNull(splitAddress(a + "0"))
    }
}
