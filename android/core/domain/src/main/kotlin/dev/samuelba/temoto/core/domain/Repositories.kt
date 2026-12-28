package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.Battery
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.CountdownEnds
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.core.model.Timers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow

/** The paired desktops, one of which is chosen as long as there are any. */
interface DesktopRepository {
    val desktops: Flow<List<PairedDesktop>>

    /** The one whose deck is shown. */
    val desktop: Flow<PairedDesktop?>

    /** Adds and chooses it, in place of what was known of it before. */
    suspend fun save(desktop: PairedDesktop)
    suspend fun choose(fingerprint: String)

    /** Forgets also what happened to its deck on this phone. */
    suspend fun forget(fingerprint: String)

    /** Changes and returns the desktop of this [fingerprint], or returns null if it is no longer paired. */
    suspend fun update(fingerprint: String, change: (PairedDesktop) -> PairedDesktop): PairedDesktop?
}

interface SettingsRepository {
    val settings: Flow<Settings>
    suspend fun update(change: (Settings) -> Settings)
}

interface TimerRepository {
    /** Those of the chosen desktop, or nothing without one. */
    val timers: Flow<Timers?>

    /** Changes one; nothing means that it is back at its start. */
    suspend fun update(desktop: String, component: ComponentId, change: (Run?) -> Run?)

    /** Nothing means that the desktop decides again. */
    suspend fun choose(desktop: String, component: ComponentId, time: ChosenTime?)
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

/** Says that countdowns have ended which the app does not show, and also after it was closed. */
interface Bell {
    /** Rings at these ends, and at no others of this desktop that it was told of before. */
    suspend fun plan(ends: CountdownEnds)

    /** Stops for the countdowns of this desktop, as the app says it by itself. */
    fun hush(desktop: String)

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
