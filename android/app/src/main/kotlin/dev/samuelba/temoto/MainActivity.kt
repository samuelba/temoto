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
import dev.samuelba.temoto.core.link.LinkTrial
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** For now only tries the connection, over Wi-Fi with `--es desktop HOST:PORT`; the deck replaces this. */
class MainActivity : ComponentActivity() {

    private val lines = mutableStateListOf("Waiting for the desktop")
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
        connect()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        connect()
    }

    private fun connect() {
        if (trial?.isActive == true) return
        val usb = getSystemService(UsbManager::class.java)
        val address = intent.getStringExtra("desktop")
        trial = lifecycleScope.launch(Dispatchers.IO) {
            fun report(line: String) = runOnUiThread { lines += line }
            while (isActive) {
                val accessory = usb.accessoryList?.firstOrNull()?.takeIf(usb::hasPermission)
                runCatching {
                    when {
                        address != null ->
                            LinkTrial().overNetwork(address.substringBefore(':'), address.substringAfter(':').toInt(), ::report)
                        accessory != null -> LinkTrial().overUsb(usb, accessory, ::report)
                    }
                }.onFailure { report("Ended: $it") }
                delay(1_000)
            }
        }
    }
}
