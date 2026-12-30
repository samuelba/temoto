package dev.samuelba.temoto.feature.deck

import androidx.compose.ui.geometry.Offset
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.PointerButton
import dev.samuelba.temoto.core.model.Side
import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.pow

private const val TAP_MILLIS = 250L

/** How long after a tap a finger may touch again to go on with it. Laptops wait as long. */
private const val AGAIN_MILLIS = 180L

/** How far a finger goes, in dp, before it means to. */
private const val SLOP = 7f
private const val SWIPE = 40f

/** By how much two fingers part for one step of the zoom. */
private const val ZOOM_STEP = 1.15f

/** The desktop takes about 120 a second. */
private const val SAID_EVERY_MILLIS = 12L

/** In dp per millisecond, between which the pointer goes from as far as the finger to [FASTEST] times that. */
private const val SLOW = 0.1f
private const val FAST = 1.5f
private const val FASTEST = 3.5f

/**
 * Finds out what fingers on a touchpad mean, as those of laptops do. A tap holds the button down for a moment,
 * so that a finger that touches again drags with the same press; a click before it would make that a double click.
 *
 * Places are in dp and times in milliseconds.
 */
internal class TouchpadGestures(say: (Gesture) -> Unit) {

    private enum class Meaning { OPEN, POINT, SCROLL, ZOOM, SPENT }

    private enum class HeldBy { TAP, BUTTON }

    private val outlet = Outlet(say)
    private var fingers = emptyMap<Long, Offset>()

    /** Where the fingers were when their number changed. */
    private var origin = emptyMap<Long, Offset>()
    private var meaning = Meaning.OPEN
    private var most = 0

    /** Whether the fingers did something, so that lifting them is no tap. */
    private var hasMoved = false

    /** Whether nothing more comes of these fingers. */
    private var isOver = false
    private var startedAt = 0L
    private var touchedAt = 0L
    private var spread = 1f

    private var heldBy: HeldBy? = null
    private var releaseAt: Long? = null

    /** When [pass] has something to do, unless a finger does something before. */
    val due: Long? get() = listOfNotNull(releaseAt, outlet.due).minOrNull()

    fun pass(at: Long) {
        releaseAt?.let { if (at >= it) release() }
        outlet.pass(at)
    }

    /** Takes the places of all [now] that touch, whenever one of them changes. */
    fun touch(now: Map<Long, Offset>, at: Long) {
        pass(at)
        val before = fingers
        fingers = now
        when {
            now.size < before.size -> lift(at)
            now.keys != before.keys -> land(isFirst = before.isEmpty(), at)
            now != before -> move(before, at)
        }
        touchedAt = at
    }

    /** Holds a button down until [letGo]. */
    fun hold(button: PointerButton) {
        if (heldBy != null) release()
        hasMoved = true
        press(button, HeldBy.BUTTON)
    }

    fun letGo() {
        if (heldBy == HeldBy.BUTTON) release()
    }

    /** The fingers are gone without having been lifted. */
    fun cancel() {
        fingers = emptyMap()
        if (heldBy != null) release()
    }

    private fun land(isFirst: Boolean, at: Long) {
        if (isFirst) {
            startedAt = at
            most = 0
            hasMoved = heldBy == HeldBy.BUTTON
            isOver = false
            releaseAt = null
        }
        most = maxOf(most, fingers.size)
        if (fingers.size > 1 && heldBy == HeldBy.TAP) release()
        meaning = if (isOver) Meaning.SPENT else Meaning.OPEN
        origin = fingers
    }

    private fun lift(at: Long) {
        if (fingers.isNotEmpty()) {
            // They are never lifted all at once, and after a gesture the last one should not move the pointer.
            if (meaning != Meaning.OPEN) meaning = Meaning.SPENT
            origin = fingers
            return
        }
        if (heldBy == HeldBy.TAP) release()
        if (!hasMoved && at - startedAt <= TAP_MILLIS) tap(at)
    }

    private fun tap(at: Long) {
        when (most) {
            1 -> {
                press(PointerButton.LEFT, HeldBy.TAP)
                releaseAt = at + AGAIN_MILLIS
            }
            2 -> outlet.say(Gesture.Click(PointerButton.RIGHT))
            3 -> outlet.say(Gesture.Click(PointerButton.MIDDLE))
        }
    }

    private fun press(button: PointerButton, by: HeldBy) {
        outlet.say(Gesture.Press(button))
        heldBy = by
    }

    private fun release() {
        outlet.say(Gesture.Release)
        heldBy = null
        releaseAt = null
    }

    private fun move(before: Map<Long, Offset>, at: Long) {
        val by = fingers.center() - before.center()
        when (meaning) {
            Meaning.OPEN -> decide(at)
            Meaning.POINT -> {
                val far = by * pointerFactor(by.getDistance() / (at - touchedAt).coerceAtLeast(1))
                outlet.add(Gesture.Move(far.x, far.y), at)
            }
            Meaning.SCROLL -> outlet.add(Gesture.Scroll(by.x, by.y), at)
            Meaning.ZOOM -> zoom()
            Meaning.SPENT -> Unit
        }
    }

    private fun decide(at: Long) {
        val by = fingers.center() - origin.center()
        val far = by.getDistance()
        when (fingers.size) {
            1 -> if (far > SLOP || far > 0 && at - startedAt > TAP_MILLIS) mean(Meaning.POINT)
            2 -> {
                val parted = abs(fingers.spread() - origin.spread())
                if (maxOf(far, parted) > SLOP) mean(if (parted > far) Meaning.ZOOM else Meaning.SCROLL)
                spread = origin.spread()
            }
            3 -> {
                if (far > SLOP) hasMoved = true
                if (maxOf(abs(by.x), abs(by.y)) > SWIPE) {
                    outlet.say(Gesture.Swipe(by.side()))
                    mean(Meaning.SPENT)
                    isOver = true
                }
            }
        }
    }

    private fun mean(what: Meaning) {
        meaning = what
        hasMoved = true
    }

    private fun zoom() {
        val steps = (ln(fingers.spread() / spread) / ln(ZOOM_STEP)).toInt()
        if (steps == 0) return
        spread *= ZOOM_STEP.pow(steps)
        outlet.say(Gesture.Zoom(steps))
    }
}

/** Adds up movement, so that it is said no more often than the desktop takes it, and before anything else. */
private class Outlet(private val tell: (Gesture) -> Unit) {
    private var waiting: Gesture? = null
    private var saidAt = -SAID_EVERY_MILLIS

    val due: Long? get() = waiting?.let { saidAt + SAID_EVERY_MILLIS }

    fun add(movement: Gesture, at: Long) {
        val before = waiting
        val sum = if (before == null) movement else before + movement
        if (sum == null) flush()
        waiting = sum ?: movement
        pass(at)
    }

    fun pass(at: Long) {
        if (waiting == null || at < saidAt + SAID_EVERY_MILLIS) return
        flush()
        saidAt = at
    }

    fun say(gesture: Gesture) {
        flush()
        tell(gesture)
    }

    private fun flush() {
        waiting?.let(tell)
        waiting = null
    }
}

/** Both in one, if they are of the same kind. */
private operator fun Gesture.plus(next: Gesture): Gesture? = when {
    this is Gesture.Move && next is Gesture.Move -> Gesture.Move(x + next.x, y + next.y)
    this is Gesture.Scroll && next is Gesture.Scroll -> Gesture.Scroll(x + next.x, y + next.y)
    else -> null
}

private fun pointerFactor(speed: Float): Float =
    1 + (FASTEST - 1) * ((speed - SLOW) / (FAST - SLOW)).coerceIn(0f, 1f)

private fun Map<Long, Offset>.center(): Offset = values.fold(Offset.Zero, Offset::plus) / size.toFloat()

/** The one that it leads to most. */
private fun Offset.side(): Side = when {
    abs(x) > abs(y) -> if (x < 0) Side.LEFT else Side.RIGHT
    else -> if (y < 0) Side.UP else Side.DOWN
}

/** How far the first two are from each other. */
private fun Map<Long, Offset>.spread(): Float {
    val (one, other) = values.toList()
    return (one - other).getDistance().coerceAtLeast(1f)
}
