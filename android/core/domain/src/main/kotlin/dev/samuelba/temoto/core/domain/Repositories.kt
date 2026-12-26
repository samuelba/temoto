package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.Battery
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import kotlinx.coroutines.flow.Flow

interface DesktopRepository {
    val desktop: Flow<PairedDesktop?>
    suspend fun save(desktop: PairedDesktop?)

    /** Changes and returns the desktop of this [fingerprint], or returns null if it is no longer the paired one. */
    suspend fun update(fingerprint: String, change: (PairedDesktop) -> PairedDesktop): PairedDesktop?
}

interface SettingsRepository {
    val settings: Flow<Settings>
    suspend fun update(change: (Settings) -> Settings)
}

/** The countdowns and stopwatches that were started. They go on while the app is closed. */
interface TimerRepository {
    val runs: Flow<Map<ComponentId, Run>>

    /** Changes one; nothing means that it is back at its start. */
    suspend fun update(component: ComponentId, change: (Run?) -> Run?)
}

interface BatteryRepository {
    val battery: Flow<Battery>
}

/** Says that a countdown has ended. */
interface Alarm {
    fun start(withSound: Boolean, withVibration: Boolean)
    fun stop()
}

fun interface Clock {
    /** Milliseconds since 1970. */
    fun now(): Long
}
