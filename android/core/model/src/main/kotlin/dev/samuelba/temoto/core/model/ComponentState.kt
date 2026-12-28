package dev.samuelba.temoto.core.model

/** What a component shows right now, as the desktop last said. */
sealed interface ComponentState {
    data class Audio(val level: Float, val isMuted: Boolean) : ComponentState

    data class Media(
        val isPlaying: Boolean,
        val title: String,
        val artist: String,
        val cover: PictureId?,
        val canPrevious: Boolean,
        val canNext: Boolean,
    ) : ComponentState

    /**
     * Some measure two things at once, such as memory and swap; [second] is how full the other one is.
     * A temperature may have a [background] of its own, in place of the face's.
     */
    data class Gauge(
        val fill: Float,
        val text: String,
        val second: Float? = null,
        val background: Rgb? = null,
    ) : ComponentState

    /** [isOn] and [text] tell of what the button is for, if the computer looks at that. */
    data class Action(val status: ActionStatus, val isOn: Boolean? = null, val text: String? = null) : ComponentState

    data object Unavailable : ComponentState
}

enum class ActionStatus { IDLE, RUNNING, DONE, FAILED }

/** A PNG file. */
class Picture(val png: ByteArray)
