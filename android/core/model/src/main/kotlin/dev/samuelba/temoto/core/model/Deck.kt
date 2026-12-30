package dev.samuelba.temoto.core.model

@JvmInline
value class ComponentId(val value: Long)

@JvmInline
value class PageId(val value: Long)

/** The hash of a picture's content. */
@JvmInline
value class PictureId(val value: String)

/** An opaque color. */
@JvmInline
value class Rgb(val value: Int) {
    companion object {
        /** Reads `#rrggbb`. */
        fun parse(text: String): Rgb? =
            text.takeIf(HEX::matches)?.let { Rgb(it.drop(1).toInt(16)) }

        private val HEX = Regex("#[0-9a-fA-F]{6}")
    }
}

/** What the desktop wants this phone to show. */
data class Layout(
    val grid: Grid,
    val orientation: Orientation,
    val isLight: Boolean,
    val accent: Rgb?,
    val pages: List<Page>,
    /** The fingerprint of the desktop that says so. Components of two desktops can have the same ID. */
    val desktop: String? = null,
) {
    val components get() = pages.flatMap { it.components }

    /** The same with the times that were chosen on this phone. */
    fun with(times: Map<ComponentId, ChosenTime>): Layout =
        if (times.isEmpty()) this else copy(pages = pages.map { it.with(times) })

    private fun Page.with(times: Map<ComponentId, ChosenTime>) = copy(
        components = components.map { placed ->
            val control = placed.control as? Control.Countdown
            val time = times[placed.id]?.takeIf { it.insteadOf == control?.usual }
            if (control == null || time == null) placed else placed.copy(control = control.copy(seconds = time.seconds))
        },
    )
}

enum class Orientation { PORTRAIT, LANDSCAPE }

data class Grid(val columns: Int, val rows: Int)

/** Without a [grid] of its own it has that of the layout. */
data class Page(val id: PageId, val name: String, val components: List<Placed>, val grid: Grid? = null)

data class Placed(val id: ComponentId, val area: Area, val control: Control, val face: Face)

/** In cells of the grid, counted from the top left. */
data class Area(val column: Int, val row: Int, val width: Int, val height: Int)

data class Face(
    val label: String? = null,
    val icon: Icon? = null,
    val background: Rgb? = null,
    val foreground: Rgb? = null,
    /** In place of the accent, while the component is on. */
    val onBackground: Rgb? = null,
    val onForeground: Rgb? = null,
)

/** [isTinted] pictures are a white shape to draw in the foreground color. */
data class Icon(val picture: PictureId, val isTinted: Boolean)

sealed interface Control {
    data class Volume(val control: VolumeControl) : Control
    data object Microphone : Control
    data object Media : Control

    /** Digital without a [dial]. */
    data class Clock(val withSeconds: Boolean, val withDate: Boolean, val dial: Dial? = null) : Control

    /** [usual] is what the desktop says, and [seconds] what the user of this phone made of it. */
    data class Countdown(val seconds: Long, val usual: Long = seconds) : Control
    data class Stopwatch(val withMillis: Boolean) : Control

    /** Turns to a page of the deck, unless that page is gone. */
    data class Page(val page: PageId?) : Control

    /** [canHold] says whether a long press does something else than a tap, which only a tap must confirm. */
    data class Button(val mustConfirm: Boolean, val canHold: Boolean = false) : Control
    data class Gauge(val view: GaugeView) : Control
    data class PhoneBattery(val view: GaugeView) : Control

    /** Moves the computer's pointer. It can have a left and a right button, and arrows that turn the page. */
    data class Touchpad(val hasButtons: Boolean, val hasPages: Boolean) : Control

    /** Something that only a newer app can draw. */
    data object Unknown : Control
}

enum class VolumeControl { SLIDER, UP, DOWN, MUTE }

/** How a clock with hands looks. The one of a [STATION] is that of the Swiss railways. */
enum class Dial { PLAIN, STATION }

enum class GaugeView { VALUE, BAR, GRAPH }

/** What the user did with a component; the desktop knows what that means. */
sealed interface Gesture {
    data object Tap : Gesture

    /** From 0 to 1. */
    data class Set(val value: Float) : Gesture
    data object Previous : Gesture
    data object PlayPause : Gesture
    data object Next : Gesture

    /** A long press, for a button that takes it. */
    data object Hold : Gesture

    /** To the right and down, in dp, and further the faster the finger is. */
    data class Move(val x: Float, val y: Float) : Gesture

    /** How far two fingers went to the right and down, in dp. */
    data class Scroll(val x: Float, val y: Float) : Gesture

    /** In steps of a mouse wheel, above 0 to see things larger. */
    data class Zoom(val steps: Int) : Gesture
    data class Click(val button: PointerButton) : Gesture

    /** Holds a button down until [Release]. */
    data class Press(val button: PointerButton) : Gesture
    data object Release : Gesture

    /** Three fingers went that way. */
    data class Swipe(val to: Side) : Gesture
}

enum class PointerButton { LEFT, RIGHT, MIDDLE }

enum class Side { LEFT, RIGHT, UP, DOWN }
