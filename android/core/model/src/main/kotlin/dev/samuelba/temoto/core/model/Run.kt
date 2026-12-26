package dev.samuelba.temoto.core.model

/** A countdown or stopwatch that was started. Times are in milliseconds, [startedAt] by the wall clock. */
data class Run(val startedAt: Long?, val collected: Long = 0) {

    val isRunning get() = startedAt != null

    fun elapsed(now: Long): Long = (collected + (startedAt?.let { now - it } ?: 0)).coerceAtLeast(0)

    fun toggled(now: Long): Run =
        if (isRunning) Run(startedAt = null, collected = elapsed(now)) else copy(startedAt = now)

    /** When it has run for [total], unless it is paused. */
    fun endsAt(total: Long): Long? = startedAt?.let { it + total - collected }
}
