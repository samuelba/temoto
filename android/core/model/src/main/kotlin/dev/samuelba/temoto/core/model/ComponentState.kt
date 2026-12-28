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
        val progress: Progress? = null,
    ) : ComponentState

    /**
     * Some measure two things at once, such as memory and swap; [second] is how full the other one is.
     * A temperature may have a [background] of its own, in place of the face's. [pair] is what [text] consists of if it
     * tells two values. [full] is what a full one is, always in the same unit, if that changes with the recent peak.
     */
    data class Gauge(
        val fill: Float,
        val text: String,
        val second: Float? = null,
        val background: Rgb? = null,
        val pair: ValuePair? = null,
        val full: Float? = null,
    ) : ComponentState

    /** [isOn] and [text] tell of what the button is for, if the computer looks at that. */
    data class Action(val status: ActionStatus, val isOn: Boolean? = null, val text: String? = null) : ComponentState

    data object Unavailable : ComponentState
}

/** Two values in the same [unit], which may be empty. */
data class ValuePair(val first: String, val second: String, val unit: String)

/**
 * How far a track was at [since], in milliseconds since 1970. All times are in milliseconds. A [speed] of 1 is normal,
 * and 0 means that it does not play.
 */
data class Progress(
    val position: Long,
    val length: Long,
    val speed: Float,
    val canSeek: Boolean,
    val since: Long,
) {
    fun at(now: Long): Long =
        (position + ((now - since).coerceAtLeast(0) * speed.toDouble()).toLong()).coerceIn(0, length)
}

enum class ActionStatus { IDLE, RUNNING, DONE, FAILED }

/** A PNG file. */
class Picture(val png: ByteArray)
