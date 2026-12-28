package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.Picture
import dev.samuelba.temoto.core.model.PictureId
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow

/** The deck as the paired desktop describes it. What was heard last stays while the connection is gone. */
interface DeckRepository {
    val status: StateFlow<LinkStatus>
    val layout: StateFlow<Layout?>
    val states: StateFlow<Map<ComponentId, ComponentState>>
    val pictures: StateFlow<Map<PictureId, Picture>>

    /** Whether the desktop's screen is locked, so that it refuses what needs an unlocked one. */
    val isLocked: StateFlow<Boolean>

    /** The pages that the desktop wants to be shown, each once. Only one can listen. */
    val turns: Flow<PageId>

    /** Connects to the paired desktop, and again whenever that ends, until cancelled. */
    suspend fun stayConnected(): Nothing

    /** The desktop only measures what is on the page that is shown. */
    fun show(page: PageId)

    /** Returns whether there is a desktop to hear it. */
    fun touch(component: ComponentId, gesture: Gesture): Boolean

    /** Tells the desktop when the running countdowns end, so that it can say so as well. */
    fun follow(countdowns: Map<ComponentId, CountdownEnd>)
}
