package net.rotko.bunker

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.fragment.app.FragmentActivity
import net.rotko.bunker.ui.BunkerApp
import net.rotko.bunker.ui.BunkerTheme

/** FragmentActivity because BiometricPrompt hosts itself in a fragment. */
class MainActivity : FragmentActivity() {
    private val vm: AppViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // No screenshots, no screen recording, blank in the recents switcher.
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        val auth = Authenticator(this)
        setContent {
            BunkerTheme { BunkerApp(vm, auth) }
        }
    }

    override fun onStop() {
        super.onStop()
        vm.onBackground()
    }
}
