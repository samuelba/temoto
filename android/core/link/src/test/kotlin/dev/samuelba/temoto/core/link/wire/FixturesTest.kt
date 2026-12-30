package dev.samuelba.temoto.core.link.wire

import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.PointerButton
import dev.samuelba.temoto.core.model.Progress
import dev.samuelba.temoto.core.model.Rgb
import dev.samuelba.temoto.core.model.Side
import dev.samuelba.temoto.core.model.ValuePair
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.floatOrNull
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** Reads and writes the messages the desktop's tests use, so the two sides cannot drift apart. */
private const val NOW = 1_766_779_800_000L

class FixturesTest {

    private fun fixture(name: String) = File(System.getProperty("temoto.fixtures"), name).readText()

    /** Numbers by value: one side writes `1` where the other writes `1.0`. */
    private fun normalized(element: JsonElement): Any? = when (element) {
        is JsonObject -> element.mapValues { normalized(it.value) }
        is JsonArray -> element.map(::normalized)
        JsonNull -> null
        is JsonPrimitive -> if (element.isString) element.content else element.floatOrNull ?: element.content
    }

    private fun <T> check(name: String, serializer: KSerializer<T>): List<T> {
        val text = fixture(name)
        val list = ListSerializer(serializer)
        val messages = WireJson.decodeFromString(list, text)
        assertEquals(
            normalized(WireJson.parseToJsonElement(text)),
            normalized(WireJson.encodeToJsonElement(list, messages)),
        )
        return messages
    }

    @Test
    fun `what phones say matches the fixtures`() {
        val messages = check("from_phone.json", FromPhone.serializer())
        assertEquals(PROTOCOL_VERSION, (messages.first() as FromPhone.Hello).version)
    }

    @Test
    fun `what a touchpad says is what the desktop hears`() {
        val said = check("from_phone.json", FromPhone.serializer()).mapNotNull { (it as? FromPhone.Touched)?.gesture }
        val meant = listOf(
            Gesture.Click(PointerButton.LEFT),
            Gesture.Press(PointerButton.LEFT),
            Gesture.Release,
            Gesture.Swipe(Side.LEFT),
        )
        assertTrue("$said", said.containsAll(meant.map { it.toWire() }))
        assertEquals(WireGesture.Move(4096f, 0f), Gesture.Move(1e9f, Float.NaN).toWire())
    }

    @Test
    fun `what the desktop says matches the fixtures`() {
        val messages = check("from_desktop.json", FromDesktop.serializer())
        assertEquals(PROTOCOL_VERSION, (messages.first() as FromDesktop.Welcome).version)
        val layout = messages.filterIsInstance<FromDesktop.Layout>().single()
        assertEquals("Grüezi", layout.pages.first().components.first().face.label)
        val touchpads = layout.toModel().components.mapNotNull { it.control as? Control.Touchpad }
        assertEquals(listOf(Control.Touchpad(hasButtons = true, hasPages = false)), touchpads)
        assertTrue(layout.pages.last().components.isEmpty())
        val states = messages.filterIsInstance<FromDesktop.States>().flatMap { it.states }
        val heated = states.mapNotNull { (it.state.toModel(NOW) as? ComponentState.Gauge)?.background }
        assertEquals(listOf(Rgb(0xB91C1C)), heated)
        val pairs = states.mapNotNull { (it.state.toModel(NOW) as? ComponentState.Gauge)?.pair }
        assertEquals(listOf(ValuePair("15.5", "1.0", "GB")), pairs)
        assertEquals(listOf(1.5e9f), states.mapNotNull { (it.state.toModel(NOW) as? ComponentState.Gauge)?.full })
        val actions = states.mapNotNull { it.state.toModel(NOW) as? ComponentState.Action }
        assertEquals(listOf(true), actions.mapNotNull { it.isOn })
        assertEquals(listOf("21 °C"), actions.mapNotNull { it.text })
        val tracks = states.mapNotNull { it.state.toModel(NOW) as? ComponentState.Media }
        val progress = Progress(position = 61_500, length = 245_000, speed = 1.5f, canSeek = true, since = NOW)
        assertEquals(listOf(progress, null), tracks.map { it.progress })
    }

    @Test
    fun `two values of an older desktop are told apart as well`() {
        fun pairOf(text: String, second: Float?) =
            (WireState.Gauge(0.4f, text, second).toModel(NOW) as ComponentState.Gauge).pair
        assertEquals(ValuePair("12.4", "1.2", "GB"), pairOf("12.4 + 1.2 GB", second = 0.1f))
        assertEquals(null, pairOf("12.4 GB", second = 0.1f))
        assertEquals(null, pairOf("12.4 + 1.2 GB", second = null))
    }

    @Test
    fun `what only a newer desktop says breaks nothing`() {
        fun hear(json: String) = WireJson.decodeFromString(FromDesktop.serializer(), json)
        assertEquals(FromDesktop.Unknown, hear("""{"type":"later","some":[1]}"""))
        val layout = hear(
            """{"type":"layout","columns":4,"rows":6,"orientation":"portrait","light":false,"accent":"#e4572e",
            "pages":[{"id":1,"name":"","components":[{"id":2,"area":{"column":0,"row":0,"width":1,"height":1},
            "control":{"type":"later","some":{"a":1}},"face":{"label":"New"}}]}]}""",
        ) as FromDesktop.Layout
        val placed = layout.toModel().components.single()
        assertEquals(Control.Unknown, placed.control)
        assertEquals("New", placed.face.label)
        val states = hear("""{"type":"states","states":[{"component":2,"state":{"type":"later","some":1}}]}""")
        assertEquals(ComponentState.Unavailable, (states as FromDesktop.States).states.single().state.toModel(NOW))
    }
}
