package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.Battery
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow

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

    /** The countdowns that run for another time than the desktop says. */
    val times: Flow<Map<ComponentId, ChosenTime>>

    /** Nothing means that the desktop decides again. */
    suspend fun choose(component: ComponentId, time: ChosenTime?)
}

interface BatteryRepository {
    val battery: Flow<Battery>
}

/** Says that a countdown has ended. */
interface Alarm {
    fun start(withSound: Boolean, withVibration: Boolean)
    fun stop()
}

/** Whether the user sees the app. */
interface Presence {
    val isInFront: StateFlow<Boolean>
}

/** Says that countdowns have ended while the app is not in front, and also after it was closed. */
interface Bell {
    /** Rings at these ends, and at no others that it was told of before. */
    suspend fun plan(ends: Map<ComponentId, CountdownEnd>)

    /** Stops, as the app says it by itself. */
    fun hush()

    /** What the user allows by now. */
    fun readiness(): Readiness

    enum class Readiness {
        /** Nothing is allowed, so nothing rings. */
        MUTED,

        /** It may ring some minutes late, as the phone decides when. */
        LATE,
        READY,
    }
}

fun interface Clock {
    /** Milliseconds since 1970. */
    fun now(): Long
}
