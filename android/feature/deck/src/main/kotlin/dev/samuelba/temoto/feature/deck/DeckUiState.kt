package dev.samuelba.temoto.feature.deck

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.ImageBitmap
import dev.samuelba.temoto.core.model.Battery
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings

/** How full something was, and the [second] thing that is measured with it. */
data class GraphPoint(val fill: Float, val second: Float? = null)

@Immutable
data class DeckUiState(
    val status: LinkStatus = LinkStatus.Connecting,
    val layout: Layout? = null,
    /** All that are paired. */
    val desktops: List<PairedDesktop> = emptyList(),
    /** The fingerprint of the one that is chosen. */
    val desktop: String? = null,
    /** Whether to ask which one to show. */
    val isChoosingDesktop: Boolean = false,
    val states: Map<ComponentId, ComponentState> = emptyMap(),
    val pictures: Map<PictureId, ImageBitmap> = emptyMap(),
    /** Whether the computer's screen is locked. */
    val isLocked: Boolean = false,
    val runs: Map<ComponentId, Run> = emptyMap(),
    /** What the graphs showed lately, the latest last. */
    val history: Map<ComponentId, List<GraphPoint>> = emptyMap(),
    val battery: Battery? = null,
    /** Whether a countdown ended that nobody has touched yet. */
    val isRinging: Boolean = false,
    val settings: Settings = Settings(),
    /** The button that waits for the user to say that they mean it. */
    val confirming: Placed? = null,
    /** The countdown that is being given another time. */
    val timing: ComponentId? = null,
    /** Whether to ask if countdowns may also ring while the app is closed. */
    val isAskingToRing: Boolean = false,
) {
    val isConnected get() = status is LinkStatus.Connected

    /** Whether the computer does what this control asks for right now. */
    fun takes(control: Control) =
        isConnected && !(isLocked && (control is Control.Button || control == Control.Microphone))

    /** What [timing] looks like now. */
    val timed: Placed? get() = timing?.let { id -> layout?.components?.find { it.id == id } }
}

sealed interface DeckEvent {
    data class PageShown(val page: PageId) : DeckEvent
    data class Touched(val component: Placed, val gesture: Gesture) : DeckEvent

    /** Starts or pauses a countdown or stopwatch, or puts a countdown that ended back. */
    data class TimerToggled(val component: Placed) : DeckEvent
    data class TimerReset(val component: Placed) : DeckEvent

    /** Asks for another time for a countdown that does not run. */
    data class TimeAsked(val component: Placed) : DeckEvent
    /** Asks which computer to show. */
    data object DesktopsAsked : DeckEvent
    data class DesktopChosen(val fingerprint: String) : DeckEvent
    data class TimeChosen(val seconds: Long) : DeckEvent

    /** The user has said whether countdowns may ring while the app is closed. */
    data object AskedToRing : DeckEvent
    data object Confirmed : DeckEvent
    data object Dismissed : DeckEvent
}

sealed interface DeckEffect {
    /** A touch that no desktop heard. */
    data object Unheard : DeckEffect
}
