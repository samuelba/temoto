package dev.samuelba.temoto.core.link.wire

import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.modules.SerializersModule

/** The desktop's side of these is in `crates/temoto-protocol/src/message.rs`; both are tested against `protocol/fixtures`. */
internal const val PROTOCOL_VERSION = 2

internal val WireJson = Json {
    ignoreUnknownKeys = true
    encodeDefaults = true
    explicitNulls = false
    serializersModule = SerializersModule {
        polymorphicDefaultDeserializer(FromDesktop::class) { FromDesktop.Unknown.serializer() }
        polymorphicDefaultDeserializer(WireControl::class) { WireControl.Unknown.serializer() }
        polymorphicDefaultDeserializer(WireState::class) { WireState.Unknown.serializer() }
    }
}

/** What this app can do beyond the first version of the protocol. A newer desktop asks for no more than that. */
internal val KNOWS = setOf("dials", "grids", "hold", "on", "on_colors", "text", "touchpad", "turn")

@Serializable
internal sealed interface FromPhone {
    @Serializable
    @SerialName("hello")
    @OptIn(ExperimentalSerializationApi::class)
    data class Hello(
        val version: Int,
        val app: String,
        val device: String,
        val width: Int,
        val height: Int,
        @EncodeDefault(EncodeDefault.Mode.NEVER) val knows: Set<String> = emptySet(),
    ) : FromPhone

    /** Answers [FromDesktop.PairFirst] with what the QR code said. */
    @Serializable
    @SerialName("pair_with_secret")
    class PairWithSecret(val secret: String) : FromPhone

    /** Answers [FromDesktop.PairFirst] with the hash of a nonce; see `Pairing`. */
    @Serializable
    @SerialName("pair_with_code")
    data class PairWithCode(val commitment: String) : FromPhone

    @Serializable
    @SerialName("pair_reveal")
    data class PairReveal(val nonce: String) : FromPhone

    @Serializable
    @SerialName("page_shown")
    data class PageShown(val page: Long) : FromPhone

    @Serializable
    @SerialName("touched")
    data class Touched(val component: Long, val gesture: WireGesture) : FromPhone

    @Serializable
    @SerialName("want_blobs")
    data class WantBlobs(val ids: List<String>) : FromPhone

    /** All countdowns that run, whenever that changes and after every layout. The desktop reminds of their ends. */
    @Serializable
    @SerialName("countdowns")
    data class Countdowns(val running: List<WireCountdown>) : FromPhone

    /** Said every few seconds, unasked; hearing nothing for a while means the connection broke. */
    @Serializable
    @SerialName("alive")
    data object Alive : FromPhone
}

/** [left] is in milliseconds, and 0 for one that ended and was not touched since. It runs for [seconds] in all. */
@Serializable
internal data class WireCountdown(val component: Long, val left: Long, val seconds: Long)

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

    @Serializable
    @SerialName("hold")
    data object Hold : WireGesture

    @Serializable
    @SerialName("move")
    data class Move(val x: Float, val y: Float) : WireGesture

    @Serializable
    @SerialName("scroll")
    data class Scroll(val x: Float, val y: Float) : WireGesture

    @Serializable
    @SerialName("zoom")
    data class Zoom(val steps: Int) : WireGesture

    @Serializable
    @SerialName("click")
    data class Click(val button: WirePointerButton) : WireGesture

    @Serializable
    @SerialName("press")
    data class Press(val button: WirePointerButton) : WireGesture

    @Serializable
    @SerialName("release")
    data object Release : WireGesture

    @Serializable
    @SerialName("swipe")
    data class Swipe(val to: WireSide) : WireGesture
}

@Serializable
internal enum class WirePointerButton {
    @SerialName("left") LEFT,
    @SerialName("right") RIGHT,
    @SerialName("middle") MIDDLE,
}

@Serializable
internal enum class WireSide {
    @SerialName("left") LEFT,
    @SerialName("right") RIGHT,
    @SerialName("up") UP,
    @SerialName("down") DOWN,
}

@Serializable
internal sealed interface FromDesktop {
    @Serializable
    @SerialName("welcome")
    data class Welcome(val version: Int, val app: String, val desktop: String) : FromDesktop

    @Serializable
    @SerialName("pair_first")
    data object PairFirst : FromDesktop

    @Serializable
    @SerialName("pair_nonce")
    data class PairNonce(val nonce: String) : FromDesktop

    @Serializable
    @SerialName("refused")
    data class Refused(val reason: WireRefusal) : FromDesktop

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

    /** [locked] is whether the computer's screen is locked, if that is new. */
    @Serializable
    @SerialName("states")
    data class States(
        val states: List<WireComponentState>,
        val locked: Boolean? = null,
        /** A page to turn to, once. */
        val page: Long? = null,
    ) : FromDesktop

    @Serializable
    @SerialName("alive")
    data object Alive : FromDesktop

    /** Something only a newer desktop says. */
    @Serializable
    data object Unknown : FromDesktop
}

@Serializable
internal enum class WireRefusal {
    @SerialName("version") VERSION,
    @SerialName("not_paired") NOT_PAIRED,
    @SerialName("expired") EXPIRED,
    @SerialName("declined") DECLINED,
    @SerialName("busy") BUSY,
}

@Serializable
internal enum class WireOrientation {
    @SerialName("portrait") PORTRAIT,
    @SerialName("landscape") LANDSCAPE,
}

@Serializable
internal data class WirePage(
    val id: Long,
    val name: String,
    val components: List<WirePlaced>,
    val grid: WireGrid? = null,
)

@Serializable
internal data class WireGrid(val columns: Int, val rows: Int)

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
    @SerialName("on_background") val onBackground: String? = null,
    @SerialName("on_foreground") val onForeground: String? = null,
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
    data class Clock(val seconds: Boolean, val date: Boolean, val dial: WireDial? = null) : WireControl

    @Serializable
    @SerialName("countdown")
    data class Countdown(val seconds: Long) : WireControl

    @Serializable
    @SerialName("stopwatch")
    data class Stopwatch(val millis: Boolean) : WireControl

    /** Turns to a page, or does nothing when that page is gone. */
    @Serializable
    @SerialName("page")
    data class Page(val page: Long? = null) : WireControl

    @Serializable
    @SerialName("button")
    data class Button(val confirm: Boolean, val hold: Boolean? = null) : WireControl

    @Serializable
    @SerialName("gauge")
    data class Gauge(val view: WireView) : WireControl

    @Serializable
    @SerialName("phone_battery")
    data class PhoneBattery(val view: WireView) : WireControl

    @Serializable
    @SerialName("touchpad")
    data class Touchpad(val buttons: Boolean, val pages: Boolean) : WireControl

    /** Something only a newer app can draw. */
    @Serializable
    data object Unknown : WireControl
}

@Serializable
internal enum class WireVolumeControl {
    @SerialName("slider") SLIDER,
    @SerialName("up") UP,
    @SerialName("down") DOWN,
    @SerialName("mute") MUTE,
}

@Serializable
internal enum class WireDial {
    @SerialName("plain") PLAIN,
    @SerialName("station") STATION,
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
        val progress: WireProgress? = null,
    ) : WireState

    @Serializable
    @SerialName("gauge")
    data class Gauge(
        val fill: Float,
        val text: String,
        val second: Float? = null,
        val full: Float? = null,
        val pair: WirePair? = null,
        val background: String? = null,
    ) : WireState

    @Serializable
    @SerialName("action")
    data class Action(
        val status: WireActionStatus,
        val on: Boolean? = null,
        val text: String? = null,
    ) : WireState

    @Serializable
    @SerialName("unavailable")
    data object Unavailable : WireState

    /** Something only a newer app can show. */
    @Serializable
    data object Unknown : WireState
}

@Serializable
internal enum class WireActionStatus {
    @SerialName("idle") IDLE,
    @SerialName("running") RUNNING,
    @SerialName("done") DONE,
    @SerialName("failed") FAILED,
}

@Serializable
internal data class WirePair(val first: String, val second: String, val unit: String = "")

/** Both times are in milliseconds. */
@Serializable
internal data class WireProgress(
    val position: Long,
    val length: Long,
    val speed: Float,
    @SerialName("can_seek") val canSeek: Boolean,
)
