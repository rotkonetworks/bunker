package net.rotko.bunker

import android.content.Context
import android.nfc.NfcAdapter
import android.provider.Settings

/**
 * Read-only snapshot of the radios. Each field is null when the state could
 * not be read; the UI treats null as "unknown", never as "off".
 *
 * Wi-Fi and Bluetooth are read from Settings.Global rather than WifiManager /
 * BluetoothAdapter, so no ACCESS_WIFI_STATE or BLUETOOTH_CONNECT permission is
 * needed. Not covered: Wi-Fi/Bluetooth background scanning, cellular data
 * (needs READ_PHONE_STATE), and USB data connections other than debugging.
 */
data class AirGapStatus(
    val airplaneMode: Boolean?,
    val wifi: Boolean?,
    val bluetooth: Boolean?,
    val nfc: Boolean?,
    /**
     * USB debugging (adb). Not a radio, but a computer on the cable can then
     * reach the phone, so while it is on the phone is not sealed: it is one
     * of [problems]. Null (not read) is not counted, unlike a radio: the
     * setting is absent on some builds.
     */
    val usbDebugging: Boolean? = null,
) {
    /** Everything that makes the phone reachable now: radios on or unreadable, and USB debugging. */
    val problems: List<String>
        get() = if (usbDebugging == true) radioProblems + "USB debugging is on" else radioProblems

    /** Radios that are on or unreadable. */
    val radioProblems: List<String>
        get() = buildList {
            when (airplaneMode) {
                false -> add("Airplane mode is off")
                null -> add("Airplane mode: unknown")
                true -> {}
            }
            if (wifi != false) add(if (wifi == null) "Wi-Fi: unknown" else "Wi-Fi is on")
            if (bluetooth != false) add(if (bluetooth == null) "Bluetooth: unknown" else "Bluetooth is on")
            // A device without NFC hardware reports false, which is fine.
            if (nfc != false) add(if (nfc == null) "NFC: unknown" else "NFC is on")
        }

    val isAirGapped: Boolean get() = problems.isEmpty()

    // ---- the gate on secret-bearing actions ----
    object Gate {
        /** The word typed to go on while exposed: long enough that it is never typed by habit. */
        const val BYPASS_WORD = "EXPOSED"

        /**
         * What stands between the phone and a secret-bearing action: nothing
         * when it is sealed, else what is on. A status not read yet counts as
         * exposed: no reading is not a clean reading.
         */
        fun blockers(status: AirGapStatus?): List<String> = status?.problems ?: listOf("The radios have not been read yet")

        /** Whether [typed] is the deliberate word. Surrounding spaces are forgiven; case is not. */
        fun isBypass(typed: String): Boolean = typed.trim() == BYPASS_WORD
    }

    companion object {
        fun read(context: Context): AirGapStatus {
            val resolver = context.contentResolver
            fun global(key: String): Boolean? =
                runCatching { Settings.Global.getInt(resolver, key) != 0 }.getOrNull()
            return AirGapStatus(
                airplaneMode = global(Settings.Global.AIRPLANE_MODE_ON),
                // WIFI_ON: 0 off, 1 on, 2 on (airplane mode), 3 off (airplane mode).
                wifi = runCatching {
                    when (Settings.Global.getInt(resolver, Settings.Global.WIFI_ON)) {
                        1, 2 -> true
                        else -> false
                    }
                }.getOrNull(),
                bluetooth = global(Settings.Global.BLUETOOTH_ON),
                nfc = runCatching { NfcAdapter.getDefaultAdapter(context)?.isEnabled ?: false }.getOrNull(),
                usbDebugging = global(Settings.Global.ADB_ENABLED),
            )
        }
    }
}
