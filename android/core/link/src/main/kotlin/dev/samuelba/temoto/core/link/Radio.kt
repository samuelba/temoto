package dev.samuelba.temoto.core.link

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import javax.inject.Inject
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.minutes

/** The Wi-Fi of this phone. To save power it sleeps between two beacons, which delays answers by up to 200 ms. */
internal interface Radio {
    fun stayAwake(isNeeded: Boolean)
}

internal class WifiRadio @Inject constructor(@ApplicationContext context: Context) : Radio {

    private val lock = context.getSystemService(WifiManager::class.java)
        .createWifiLock(MODE, "temoto:touchpad")
        .apply { setReferenceCounted(false) }

    override fun stayAwake(isNeeded: Boolean) = when {
        isNeeded == lock.isHeld -> Unit
        isNeeded -> lock.acquire()
        else -> lock.release()
    }

    private companion object {
        /** Before Android 14 the other one does it on more phones, and since then it is the same. */
        @Suppress("DEPRECATION")
        val MODE = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            WifiManager.WIFI_MODE_FULL_LOW_LATENCY
        } else {
            WifiManager.WIFI_MODE_FULL_HIGH_PERF
        }
    }
}

/**
 * Keeps the [radio] awake while a finger moves the pointer, and a moment longer. Not every phone
 * follows that: after a short silence its Wi-Fi sends only every 100 ms at first. So once the finger
 * rests, this also has [sayAnything] said often enough that the next movement leaves at once.
 */
internal class PointerWatch(private val radio: Radio, private val sayAnything: () -> Unit) {
    private val touches = MutableSharedFlow<Unit>(extraBufferCapacity = 1, onBufferOverflow = BufferOverflow.DROP_OLDEST)

    fun touched() {
        touches.tryEmit(Unit)
    }

    suspend fun run(isOnNetwork: Flow<Boolean>): Nothing {
        isOnNetwork.distinctUntilChanged().collectLatest { if (it) followTouches() }
        awaitCancellation()
    }

    private suspend fun followTouches() {
        try {
            touches.collectLatest {
                radio.stayAwake(true)
                repeat(TIMES) {
                    delay(EVERY)
                    sayAnything()
                }
                delay(LINGERS - EVERY * TIMES)
                radio.stayAwake(false)
            }
        } finally {
            radio.stayAwake(false)
        }
    }

    private companion object {
        val LINGERS = 1.minutes
        val EVERY = 50.milliseconds
        const val TIMES = 200
    }
}
