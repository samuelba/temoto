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

    data class Gauge(val fill: Float, val text: String) : ComponentState

    data class Action(val status: ActionStatus) : ComponentState

    data object Unavailable : ComponentState
}

enum class ActionStatus { IDLE, RUNNING, DONE, FAILED }

/** A PNG file. */
class Picture(val png: ByteArray)
