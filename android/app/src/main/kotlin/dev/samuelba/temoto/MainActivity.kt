package dev.samuelba.temoto

import android.content.Intent
import android.hardware.usb.UsbManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.ui.Modifier
import androidx.lifecycle.lifecycleScope
import dev.samuelba.temoto.core.link.AccessoryTrial
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** For now only tries the USB connection; the deck replaces this. */
class MainActivity : ComponentActivity() {

    private val lines = mutableStateListOf("Waiting for USB")
    private var trial: Job? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(Modifier.fillMaxSize()) {
                    LazyColumn(Modifier.safeDrawingPadding()) { items(lines.reversed()) { Text(it) } }
                }
            }
        }
        tryAccessory()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        tryAccessory()
    }

    private fun tryAccessory() {
        val usb = getSystemService(UsbManager::class.java)
        val accessory = usb.accessoryList?.firstOrNull() ?: return
        if (trial?.isActive == true) return
        if (!usb.hasPermission(accessory)) {
            lines += "Android has not allowed Temoto to use USB. Plug the cable in again and accept."
            return
        }
        trial = lifecycleScope.launch(Dispatchers.IO) {
            fun report(line: String) = runOnUiThread { lines += line }
            runCatching { AccessoryTrial(usb).run(accessory, ::report) }
                .onFailure { report("Failed: $it") }
        }
    }
}
