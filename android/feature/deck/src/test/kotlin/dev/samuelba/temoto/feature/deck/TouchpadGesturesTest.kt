package dev.samuelba.temoto.feature.deck

import androidx.compose.ui.geometry.Offset
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.PointerButton
import dev.samuelba.temoto.core.model.Side
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

private val PRESS = Gesture.Press(PointerButton.LEFT)

/** An [Offset] cannot be one of many arguments. */
private data class Finger(val x: Float, val y: Float) {
    operator fun plus(by: Offset) = Finger(x + by.x, y + by.y)
    operator fun minus(by: Offset) = Finger(x - by.x, y - by.y)
}

class TouchpadGesturesTest {

    private val said = mutableListOf<Gesture>()
    private val gestures = TouchpadGestures(said::add)
    private var now = 1_000L

    private fun touch(vararg fingers: Finger, after: Long = 10) {
        now += after
        gestures.touch(fingers.withIndex().associate { (id, at) -> id.toLong() to Offset(at.x, at.y) }, now)
    }

    private fun lift(after: Long = 10) = touch(after = after)

    private fun pause(millis: Long) {
        val end = now + millis
        while (true) {
            val due = gestures.due?.takeIf { it <= end } ?: break
            gestures.pass(due)
        }
        now = end
    }

    /** Moves all fingers by the same in ten steps. */
    private fun slide(vararg from: Finger, by: Offset, stepMillis: Long = 20) =
        (1..10).forEach { step -> touch(*from.map { it + by * (step / 10f) }.toTypedArray(), after = stepMillis) }

    private fun moved() = said.filterIsInstance<Gesture.Move>().fold(Offset.Zero) { sum, it -> sum + Offset(it.x, it.y) }

    private val one = Finger(100f, 100f)
    private val two = Finger(160f, 100f)
    private val three = Finger(220f, 100f)

    @Test
    fun `a tap clicks`() {
        touch(one)
        lift(after = 80)
        assertEquals("at once", listOf<Gesture>(PRESS), said)
        pause(500)
        assertEquals(listOf(PRESS, Gesture.Release), said)
        assertNull(gestures.due)
    }

    @Test
    fun `more fingers are the other buttons`() {
        touch(one)
        touch(one, two)
        touch(one)
        lift()
        touch(one, two, three)
        lift()
        pause(500)
        assertEquals(listOf(Gesture.Click(PointerButton.RIGHT), Gesture.Click(PointerButton.MIDDLE)), said)
    }

    @Test
    fun `four fingers and a long touch are no tap`() {
        touch(one, two, three, Finger(280f, 100f))
        lift()
        touch(one)
        lift(after = 600)
        pause(500)
        assertEquals(emptyList<Gesture>(), said)
    }

    @Test
    fun `two taps are a double click`() {
        repeat(2) {
            touch(one, after = 60)
            lift(after = 60)
        }
        pause(500)
        assertEquals(listOf(PRESS, Gesture.Release, PRESS, Gesture.Release), said)
    }

    @Test
    fun `a tap and a touch drag with one press`() {
        touch(one)
        lift(after = 60)
        touch(one, after = 60)
        slide(one, by = Offset(80f, 0f))
        assertEquals(PRESS, said.first())
        assertTrue(said.drop(1).all { it is Gesture.Move })
        assertTrue(moved().x > 40f)
        lift()
        assertEquals(Gesture.Release, said.last())
        assertEquals(1, said.count { it is Gesture.Press })
        assertEquals(1, said.count { it == Gesture.Release })
    }

    @Test
    fun `a second finger ends the drag`() {
        touch(one)
        lift(after = 60)
        touch(one, after = 60)
        touch(one, two)
        assertEquals(listOf(PRESS, Gesture.Release), said)
    }

    @Test
    fun `one finger moves the pointer and does not click`() {
        touch(one)
        slide(one, by = Offset(50f, -100f))
        lift()
        pause(500)
        assertTrue(said.all { it is Gesture.Move })
        assertTrue("${moved()}", moved().x > 25f && moved().y < -50f)
    }

    @Test
    fun `a faster finger moves the pointer further`() {
        touch(one)
        slide(one, by = Offset(100f, 0f), stepMillis = 100)
        lift()
        val slowly = moved().x
        said.clear()
        touch(one, after = 1_000)
        slide(one, by = Offset(100f, 0f), stepMillis = 10)
        lift()
        assertTrue("$slowly and ${moved().x}", moved().x > slowly * 1.5f)
    }

    @Test
    fun `a finger that rests moves the pointer by little`() {
        touch(one)
        touch(one + Offset(0.5f, 0f), after = 400)
        touch(one + Offset(1.5f, 0f), after = 100)
        pause(50)
        assertEquals(Offset(1f, 0f), moved())
    }

    @Test
    fun `movement is added up and nothing of it is lost`() {
        touch(one)
        touch(one + Offset(20f, 0f), after = 300)
        said.clear()
        (1..100).forEach { touch(one + Offset(20f + it * 0.05f, 0f), after = 4) }
        lift()
        pause(20)
        assertTrue("${said.size}", said.size <= 100 * 4 / 12 + 2)
        assertEquals(5f, moved().x, 0.01f)
    }

    @Test
    fun `two fingers scroll`() {
        touch(one, two)
        slide(one, two, by = Offset(0f, -100f))
        touch(one)
        slide(one, by = Offset(90f, 0f))
        lift()
        pause(500)
        assertTrue("$said", said.isNotEmpty() && said.all { it is Gesture.Scroll })
        val far = said.sumOf { (it as Gesture.Scroll).y.toDouble() }
        assertTrue("$far", far in -100.0..-80.0)
    }

    @Test
    fun `fingers that part zoom in, and out when they meet`() {
        touch(one, two)
        (1..10).forEach { touch(one - Offset(6f * it, 0f), two + Offset(6f * it, 0f)) }
        val steps = said.sumOf { (it as Gesture.Zoom).steps }
        assertTrue("$steps", steps in 5..9)
        said.clear()
        (9 downTo 0).forEach { touch(one - Offset(6f * it, 0f), two + Offset(6f * it, 0f)) }
        lift()
        assertTrue("$said", said.isNotEmpty() && said.all { (it as Gesture.Zoom).steps < 0 })
    }

    @Test
    fun `three fingers swipe once`() {
        val fingers = arrayOf(one, two, three)
        touch(*fingers)
        slide(*fingers, by = Offset(-150f, 10f))
        lift()
        assertEquals(listOf<Gesture>(Gesture.Swipe(Side.LEFT)), said)
        said.clear()
        touch(*fingers)
        slide(*fingers, by = Offset(150f, 10f))
        lift()
        assertEquals(listOf<Gesture>(Gesture.Swipe(Side.RIGHT)), said)
        said.clear()
        touch(*fingers)
        slide(*fingers, by = Offset(10f, 150f))
        lift()
        assertEquals(listOf<Gesture>(Gesture.Swipe(Side.DOWN)), said)
        said.clear()
        touch(*fingers)
        slide(*fingers, by = Offset(10f, -150f))
        lift()
        assertEquals(listOf<Gesture>(Gesture.Swipe(Side.UP)), said)
    }

    @Test
    fun `a button that is held drags`() {
        gestures.hold(PointerButton.RIGHT)
        touch(one)
        slide(one, by = Offset(50f, 0f))
        lift()
        touch(one)
        lift()
        assertTrue("a tap does not click meanwhile", said.drop(1).all { it is Gesture.Move })
        gestures.letGo()
        assertEquals(Gesture.Press(PointerButton.RIGHT), said.first())
        assertEquals(Gesture.Release, said.last())
    }

    @Test
    fun `a finger that rested while a button was held does not click`() {
        touch(one)
        gestures.hold(PointerButton.RIGHT)
        gestures.letGo()
        lift(after = 60)
        gestures.hold(PointerButton.RIGHT)
        touch(one)
        gestures.letGo()
        lift(after = 60)
        pause(500)
        val once = listOf(Gesture.Press(PointerButton.RIGHT), Gesture.Release)
        assertEquals(once + once, said)
    }

    @Test
    fun `a finger that only brushes the touchpad does not stop the pointer`() {
        touch(one)
        slide(one, by = Offset(50f, 0f))
        val there = one + Offset(50f, 0f)
        touch(there, two)
        touch(there)
        said.clear()
        slide(there, by = Offset(50f, 0f))
        lift()
        pause(500)
        assertTrue("$said", said.isNotEmpty() && said.all { it is Gesture.Move })
    }

    @Test
    fun `a finger that bounces does not swipe again`() {
        val there = Offset(-60f, 0f)
        touch(one, two, three)
        touch(one + there, two + there, three + there)
        touch(one + there, two + there)
        touch(one + there, two + there, three + there)
        touch(one + there * 2f, two + there * 2f, three + there * 2f)
        lift()
        assertEquals(listOf<Gesture>(Gesture.Swipe(Side.LEFT)), said)
    }

    @Test
    fun `fingers that stay where they are say nothing`() {
        touch(one)
        slide(one, by = Offset(50f, 0f))
        pause(100)
        said.clear()
        touch(one + Offset(50f, 0f))
        pause(100)
        assertEquals(emptyList<Gesture>(), said)
    }

    @Test
    fun `no button stays down when the touch is taken away`() {
        gestures.cancel()
        assertEquals(emptyList<Gesture>(), said)
        gestures.hold(PointerButton.LEFT)
        gestures.cancel()
        assertEquals(listOf(PRESS, Gesture.Release), said)
        said.clear()
        touch(one)
        lift(after = 60)
        touch(one, after = 60)
        gestures.cancel()
        pause(500)
        assertEquals(listOf(PRESS, Gesture.Release), said)
    }
}
