package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.CountdownEnds
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.Timers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import javax.inject.Inject

/** Brings together what the desktop says about countdowns and what happens to them on this phone. */
class Countdowns @Inject constructor(deck: DeckRepository, private val timers: TimerRepository) {

    /** For a moment after another desktop was chosen, the two are not of the same one. */
    private val known: Flow<Pair<Layout?, Timers?>> = combine(deck.layout, timers.timers) { layout, timers ->
        layout to timers?.takeIf { it.desktop == layout?.desktop }
    }

    /** The deck with the times that were chosen on this phone. */
    val layout: Flow<Layout?> = known.map { (layout, timers) -> layout?.with(timers?.times.orEmpty()) }

    /** When those end that run, or nothing as long as the deck is not known. */
    val ends: Flow<CountdownEnds?> = known.map { (layout, timers) ->
        if (layout == null || timers == null) return@map null
        val ends = layout.with(timers.times).components.mapNotNull { placed ->
            val seconds = (placed.control as? Control.Countdown)?.seconds
            val at = seconds?.let { timers.runs[placed.id]?.endsAt(it * 1_000) }
            at?.let { placed.id to CountdownEnd(it, seconds, placed.face.label) }
        }
        CountdownEnds(timers.desktop, ends.toMap())
    }.distinctUntilChanged()

    /**
     * Forgets the chosen times that no longer count, for as long as this runs. Otherwise one would count again if
     * the desktop ever went back to the time that it replaced.
     */
    suspend fun forgetLapsedTimes() = known.collect { (layout, timers) ->
        if (layout == null || timers == null) return@collect
        layout.components.forEach { placed ->
            val time = timers.times[placed.id] ?: return@forEach
            val isLapsed = time.insteadOf != (placed.control as? Control.Countdown)?.usual
            if (isLapsed) this.timers.choose(timers.desktop, placed.id, null)
        }
    }
}
