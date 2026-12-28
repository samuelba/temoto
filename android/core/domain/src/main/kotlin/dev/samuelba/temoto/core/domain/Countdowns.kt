package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.Layout
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import javax.inject.Inject

/** Brings together what the desktop says about countdowns and what happens to them on this phone. */
class Countdowns @Inject constructor(deck: DeckRepository, timers: TimerRepository, desktops: DesktopRepository) {

    /** The deck with the times that were chosen on this phone. */
    val layout: Flow<Layout?> = combine(deck.layout, timers.times) { layout, times -> layout?.with(times) }

    /** When those end that run, or nothing as long as the deck is not known. */
    val ends: Flow<Map<ComponentId, CountdownEnd>?> =
        combine(layout, timers.runs, desktops.desktop) { layout, runs, desktop ->
            if (desktop == null) return@combine emptyMap()
            layout?.components?.mapNotNull { placed ->
                val seconds = (placed.control as? Control.Countdown)?.seconds
                val at = seconds?.let { runs[placed.id]?.endsAt(it * 1_000) }
                at?.let { placed.id to CountdownEnd(it, seconds, placed.face.label) }
            }?.toMap()
        }.distinctUntilChanged()
}
