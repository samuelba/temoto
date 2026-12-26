package dev.samuelba.temoto.core.link.wire

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** The desktop's side of these is in `crates/temoto-protocol/src/message.rs`; both are tested against `protocol/fixtures`. */
internal const val PROTOCOL_VERSION = 1

internal val WireJson = Json {
    ignoreUnknownKeys = true
    encodeDefaults = true
    explicitNulls = false
}

@Serializable
internal sealed interface FromPhone {
    @Serializable
    @SerialName("hello")
    data class Hello(
        val version: Int,
        val app: String,
        val device: String,
        val width: Int,
        val height: Int,
    ) : FromPhone

    @Serializable
    @SerialName("page_shown")
    data class PageShown(val page: Long) : FromPhone

    @Serializable
    @SerialName("touched")
    data class Touched(val component: Long, val gesture: WireGesture) : FromPhone

    @Serializable
    @SerialName("want_blobs")
    data class WantBlobs(val ids: List<String>) : FromPhone

    @Serializable
    @SerialName("pong")
    data class Pong(val id: Long) : FromPhone
}

@Serializable
internal sealed interface WireGesture {
    @Serializable
    @SerialName("tap")
    data object Tap : WireGesture

    @Serializable
    @SerialName("set")
    data class Set(val value: Float) : WireGesture {
        init {
            require(value in 0f..1f) { "a slider goes from 0 to 1, not to $value" }
        }
    }

    @Serializable
    @SerialName("previous")
    data object Previous : WireGesture

    @Serializable
    @SerialName("play_pause")
    data object PlayPause : WireGesture

    @Serializable
    @SerialName("next")
    data object Next : WireGesture
}

@Serializable
internal sealed interface FromDesktop {
    @Serializable
    @SerialName("welcome")
    data class Welcome(val version: Int, val app: String, val desktop: String) : FromDesktop

    @Serializable
    @SerialName("layout")
    data class Layout(
        val columns: Int,
        val rows: Int,
        val orientation: WireOrientation,
        val light: Boolean,
        val accent: String,
        val pages: List<WirePage>,
    ) : FromDesktop

    @Serializable
    @SerialName("states")
    data class States(val states: List<WireComponentState>) : FromDesktop

    @Serializable
    @SerialName("ping")
    data class Ping(val id: Long) : FromDesktop
}

@Serializable
internal enum class WireOrientation {
    @SerialName("portrait") PORTRAIT,
    @SerialName("landscape") LANDSCAPE,
}

@Serializable
internal data class WirePage(val id: Long, val name: String, val components: List<WirePlaced>)

@Serializable
internal data class WirePlaced(val id: Long, val area: WireArea, val control: WireControl, val face: WireFace)

@Serializable
internal data class WireArea(val column: Int, val row: Int, val width: Int, val height: Int)

@Serializable
internal data class WireFace(
    val label: String? = null,
    val icon: WireIcon? = null,
    val background: String? = null,
    val foreground: String? = null,
)

@Serializable
internal data class WireIcon(val blob: String, val tint: Boolean)

@Serializable
internal sealed interface WireControl {
    @Serializable
    @SerialName("volume")
    data class Volume(val control: WireVolumeControl) : WireControl

    @Serializable
    @SerialName("microphone")
    data object Microphone : WireControl

    @Serializable
    @SerialName("media")
    data object Media : WireControl

    @Serializable
    @SerialName("clock")
    data class Clock(val seconds: Boolean, val date: Boolean) : WireControl

    @Serializable
    @SerialName("countdown")
    data class Countdown(val seconds: Long) : WireControl

    @Serializable
    @SerialName("stopwatch")
    data object Stopwatch : WireControl

    @Serializable
    @SerialName("button")
    data class Button(val confirm: Boolean) : WireControl

    @Serializable
    @SerialName("gauge")
    data class Gauge(val view: WireView) : WireControl

    @Serializable
    @SerialName("phone_battery")
    data class PhoneBattery(val view: WireView) : WireControl
}

@Serializable
internal enum class WireVolumeControl {
    @SerialName("slider") SLIDER,
    @SerialName("up") UP,
    @SerialName("down") DOWN,
    @SerialName("mute") MUTE,
}

@Serializable
internal enum class WireView {
    @SerialName("value") VALUE,
    @SerialName("bar") BAR,
    @SerialName("graph") GRAPH,
}

@Serializable
internal data class WireComponentState(val component: Long, val state: WireState)

@Serializable
internal sealed interface WireState {
    @Serializable
    @SerialName("audio")
    data class Audio(val level: Float, val muted: Boolean) : WireState

    @Serializable
    @SerialName("media")
    data class Media(
        val playing: Boolean,
        val title: String,
        val artist: String,
        val cover: String? = null,
        @SerialName("can_previous") val canPrevious: Boolean,
        @SerialName("can_next") val canNext: Boolean,
    ) : WireState

    @Serializable
    @SerialName("gauge")
    data class Gauge(val fill: Float, val text: String) : WireState

    @Serializable
    @SerialName("action")
    data class Action(val status: WireActionStatus) : WireState

    @Serializable
    @SerialName("unavailable")
    data object Unavailable : WireState
}

@Serializable
internal enum class WireActionStatus {
    @SerialName("idle") IDLE,
    @SerialName("running") RUNNING,
    @SerialName("done") DONE,
    @SerialName("failed") FAILED,
}
