package dev.samuelba.temoto.core.data

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import dagger.hilt.EntryPoint
import dagger.hilt.InstallIn
import dagger.hilt.android.EntryPointAccessors
import dagger.hilt.components.SingletonComponent
import dev.samuelba.temoto.core.model.ComponentId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/** Wakes up the app when a countdown ends, and after whatever makes Android forget that it should. */
internal class RingReceiver : BroadcastReceiver() {

    @EntryPoint
    @InstallIn(SingletonComponent::class)
    interface Bells {
        fun bell(): SystemBell
    }

    override fun onReceive(context: Context, intent: Intent) {
        val bell = EntryPointAccessors.fromApplication(context, Bells::class.java).bell()
        val pending = goAsync()
        CoroutineScope(Dispatchers.Default).launch {
            try {
                val component = intent.data?.schemeSpecificPart?.toLongOrNull()?.let(::ComponentId)
                if (intent.action == STOP && component != null) bell.stop(component) else bell.ringDue()
            } finally {
                pending.finish()
            }
        }
    }

    companion object {
        const val RING = "dev.samuelba.temoto.RING"
        const val STOP = "dev.samuelba.temoto.STOP"
    }
}
