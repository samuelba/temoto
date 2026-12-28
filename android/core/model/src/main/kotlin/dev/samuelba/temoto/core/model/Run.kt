package dev.samuelba.temoto.core.model

/**
 * How long a countdown runs on this phone, [insteadOf] what the desktop says. Once the desktop says something else,
 * that counts again.
 */
data class ChosenTime(val seconds: Long, val insteadOf: Long)

/** When a countdown that runs for [seconds] in all is over, by the wall clock in milliseconds. */
data class CountdownEnd(val at: Long, val seconds: Long, val label: String? = null)

/** The countdowns of one [desktop] that run. */
data class CountdownEnds(val desktop: String, val byComponent: Map<ComponentId, CountdownEnd>)

/** What happened on this phone to the countdowns and stopwatches of one [desktop]. */
data class Timers(
    val desktop: String,
    /** Those that were started. They go on while the app is closed. */
    val runs: Map<ComponentId, Run> = emptyMap(),
    /** The countdowns that run for another time than the desktop says. */
    val times: Map<ComponentId, ChosenTime> = emptyMap(),
)

/** A countdown or stopwatch that was started. Times are in milliseconds, [startedAt] by the wall clock. */
data class Run(val startedAt: Long?, val collected: Long = 0) {

    val isRunning get() = startedAt != null

    fun elapsed(now: Long): Long = (collected + (startedAt?.let { now - it } ?: 0)).coerceAtLeast(0)

    fun toggled(now: Long): Run =
        if (isRunning) Run(startedAt = null, collected = elapsed(now)) else copy(startedAt = now)

    /** When it has run for [total], unless it is paused. */
    fun endsAt(total: Long): Long? = startedAt?.let { it + total - collected }
}
