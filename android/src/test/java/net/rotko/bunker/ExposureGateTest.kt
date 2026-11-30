package net.rotko.bunker

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ExposureGateTest {
    private val sealed = AirGapStatus(airplaneMode = true, wifi = false, bluetooth = false, nfc = false, usbDebugging = false)

    @Test fun aSealedPhoneGoesStraightThrough() {
        assertTrue(AirGapStatus.Gate.blockers(sealed).isEmpty())
        // USB debugging that could not be read is not counted, like the badge
        assertTrue(AirGapStatus.Gate.blockers(sealed.copy(usbDebugging = null)).isEmpty())
    }

    @Test fun everyRadioAndUsbDebuggingStopsIt() {
        assertEquals(listOf("Wi-Fi is on"), AirGapStatus.Gate.blockers(sealed.copy(wifi = true)))
        assertEquals(listOf("USB debugging is on"), AirGapStatus.Gate.blockers(sealed.copy(usbDebugging = true)))
        assertEquals(
            listOf("Airplane mode is off", "Bluetooth is on", "USB debugging is on"),
            AirGapStatus.Gate.blockers(sealed.copy(airplaneMode = false, bluetooth = true, usbDebugging = true)),
        )
        // an unreadable radio is not a sealed one
        assertEquals(listOf("NFC: unknown"), AirGapStatus.Gate.blockers(sealed.copy(nfc = null)))
    }

    @Test fun noReadingYetIsNotAClean() {
        assertEquals(listOf("The radios have not been read yet"), AirGapStatus.Gate.blockers(null))
    }

    @Test fun onlyTheWholeWordInCapitalsOverrides() {
        assertTrue(AirGapStatus.Gate.isBypass("EXPOSED"))
        assertTrue(AirGapStatus.Gate.isBypass("  EXPOSED "))
        for (no in listOf("", "exposed", "Exposed", "EXPOSE", "EXPOSEDX", "OK", "yes")) {
            assertFalse(no, AirGapStatus.Gate.isBypass(no))
        }
    }
}
