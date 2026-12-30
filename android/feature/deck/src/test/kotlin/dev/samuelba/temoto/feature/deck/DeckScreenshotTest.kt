package dev.samuelba.temoto.feature.deck

import android.content.Context
import android.graphics.Bitmap
import android.os.VibrationAttributes
import android.os.Vibrator
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.SemanticsMatcher.Companion.keyNotDefined
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.core.content.ContextCompat
import androidx.core.graphics.createBitmap
import androidx.core.graphics.drawable.toBitmap
import dev.samuelba.temoto.core.designsystem.Feel
import dev.samuelba.temoto.core.designsystem.LocalFeel
import dev.samuelba.temoto.core.designsystem.Palette
import dev.samuelba.temoto.core.designsystem.rememberFeel
import dev.samuelba.temoto.core.model.ActionStatus
import dev.samuelba.temoto.core.model.Area
import dev.samuelba.temoto.core.model.Battery
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Dial
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.Face
import dev.samuelba.temoto.core.model.GaugeView
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.Grid
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.PointerButton
import dev.samuelba.temoto.core.model.Progress
import dev.samuelba.temoto.core.model.Refusal
import dev.samuelba.temoto.core.model.Rgb
import dev.samuelba.temoto.core.model.ValuePair
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.core.model.VolumeControl
import dev.samuelba.temoto.core.model.Way
import dev.samuelba.temoto.feature.deck.tile.LocalNow
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.emptyFlow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowVibrator
import java.io.File
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlin.math.abs
import kotlin.math.sin
import dev.samuelba.temoto.core.designsystem.R as Design

private const val PHONE = "w393dp-h851dp-xhdpi"
private const val PHONE_TURNED = "w851dp-h393dp-land-xhdpi"
private const val TABLET = "w800dp-h1280dp-hdpi"
private const val TABLET_TURNED = "w1280dp-h800dp-land-hdpi"

/** Draws the deck into `build/screenshots`, to be looked at, and touches it. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = PHONE)
class DeckScreenshotTest {

    @get:Rule
    val compose = createComposeRule()

    private val now = 1_766_779_800_000L
    private val events = mutableListOf<DeckEvent>()
    private var gets = 0
    private val context: Context get() = RuntimeEnvironment.getApplication()

    private fun icon(drawable: Int): ImageBitmap =
        checkNotNull(ContextCompat.getDrawable(context, drawable)).toBitmap(144, 144).asImageBitmap()

    private val pictures by lazy {
        mapOf(
            "volume" to Design.drawable.ic_volume_2,
            "mic" to Design.drawable.ic_mic,
            "timer" to Design.drawable.ic_rotate_ccw,
            "monitor" to Design.drawable.ic_monitor,
            "usb" to Design.drawable.ic_usb,
        ).entries.associate { (name, drawable) -> PictureId(name) to icon(drawable) } +
            (PictureId("cover") to createBitmap(64, 64).apply { eraseColor(0xFF3B6E8F.toInt()) }.asImageBitmap())
    }

    private val home = arrayOf(
        placed(1, Control.Clock(withSeconds = false, withDate = true), Area(0, 0, 4, 1)),
        placed(2, Control.Media, Area(0, 1, 4, 2)),
        placed(3, Control.Volume(VolumeControl.SLIDER), Area(0, 3, 1, 4), icon = "volume"),
        placed(4, Control.Microphone, Area(1, 3, 3, 2), icon = "mic"),
        placed(5, Control.Countdown(300), Area(1, 5, 2, 2), icon = "timer"),
        placed(6, Control.Stopwatch(withMillis = false), Area(3, 5, 1, 2), icon = "timer"),
    )
    private val zoo = arrayOf(
        placed(11, Control.Gauge(GaugeView.GRAPH), Area(0, 0, 4, 2), "CPU", "monitor"),
        placed(12, Control.Gauge(GaugeView.BAR), Area(0, 2, 2, 1), "RAM", "monitor"),
        placed(13, Control.PhoneBattery(GaugeView.BAR), Area(2, 2, 2, 1), "Phone", "monitor"),
        placed(14, Control.Gauge(GaugeView.VALUE), Area(0, 3, 2, 1), "GPU", "monitor"),
        placed(15, Control.Gauge(GaugeView.VALUE), Area(2, 3, 1, 1), "VRAM", "monitor"),
        placed(16, Control.Media, Area(3, 3, 1, 1)),
        placed(17, Control.Button(false), Area(0, 4, 1, 1), "Files", "monitor", 0x2F6FED),
        placed(18, Control.Button(false), Area(1, 4, 1, 1), "Terminal", "monitor"),
        placed(19, Control.Button(true), Area(2, 4, 1, 1), "Backup everything", "usb", 0xFFC861),
        placed(20, Control.Button(false), Area(3, 4, 1, 1), icon = "usb"),
        placed(21, Control.Volume(VolumeControl.DOWN), Area(0, 5, 1, 1), icon = "volume"),
        placed(22, Control.Volume(VolumeControl.MUTE), Area(1, 5, 1, 1), icon = "volume"),
        placed(23, Control.Volume(VolumeControl.SLIDER), Area(2, 5, 2, 1), icon = "volume"),
        placed(24, Control.Media, Area(0, 6, 3, 1)),
        placed(25, Control.Microphone, Area(3, 6, 1, 1), icon = "mic"),
    )

    private val rows = arrayOf(
        placed(24, Control.Media, Area(0, 0, 4, 1)),
        placed(2, Control.Media, Area(0, 1, 3, 1)),
        placed(26, Control.Media, Area(0, 2, 3, 1), icon = "volume"),
        placed(27, Control.Page(PageId(2)), Area(3, 1, 1, 1), "More", "monitor"),
        placed(28, Control.Page(null), Area(3, 2, 1, 1), "Gone", "monitor"),
        placed(31, Control.Gauge(GaugeView.BAR), Area(0, 3, 4, 1), "RAM / swap", "monitor"),
        placed(32, Control.Gauge(GaugeView.BAR), Area(0, 4, 2, 1), "RAM / swap", "monitor"),
        placed(33, Control.Gauge(GaugeView.VALUE), Area(2, 4, 2, 1), "RAM / swap", "monitor"),
        placed(34, Control.Gauge(GaugeView.GRAPH), Area(0, 5, 4, 1), "RAM / swap", "monitor"),
        placed(35, Control.Gauge(GaugeView.VALUE), Area(0, 6, 1, 1), "RAM / swap", "monitor"),
        placed(36, Control.Gauge(GaugeView.BAR), Area(1, 6, 1, 1), "RAM / swap", "monitor"),
        placed(6, Control.Stopwatch(withMillis = true), Area(2, 6, 2, 1), icon = "timer"),
    )

    private val memory = ValuePair("12.4", "1.2", "GB")
    private val network = ValuePair("↓ 12.4", "↑ 0.8", "MB/s")
    private val pairs = arrayOf(
        placed(51, Control.Gauge(GaugeView.GRAPH), Area(0, 0, 4, 2), "Network", "monitor"),
        placed(52, Control.Gauge(GaugeView.BAR), Area(0, 2, 2, 1), "Network", "monitor"),
        placed(53, Control.Gauge(GaugeView.VALUE), Area(2, 2, 2, 1), "Network", "monitor"),
        placed(54, Control.Gauge(GaugeView.BAR), Area(0, 3, 1, 1), "Network", "monitor"),
        placed(55, Control.Gauge(GaugeView.VALUE), Area(1, 3, 1, 1), "Network", "monitor"),
        placed(56, Control.Gauge(GaugeView.BAR), Area(2, 3, 2, 1), "Disk", "monitor"),
        placed(57, Control.Gauge(GaugeView.BAR), Area(0, 4, 1, 1), "Disk", "monitor"),
        placed(58, Control.Gauge(GaugeView.BAR), Area(1, 4, 1, 1), "GPU fan", "monitor"),
        placed(59, Control.Gauge(GaugeView.BAR), Area(2, 4, 2, 1), "Down", "monitor"),
    )

    private val sideways = arrayOf(
        placed(1, Control.Clock(withSeconds = false, withDate = true), Area(0, 0, 1, 4)),
        placed(2, Control.Media, Area(1, 0, 2, 4)),
        placed(3, Control.Volume(VolumeControl.SLIDER), Area(3, 0, 4, 1), icon = "volume"),
        placed(12, Control.Gauge(GaugeView.BAR), Area(3, 1, 1, 2), "RAM", "monitor"),
        placed(11, Control.Gauge(GaugeView.GRAPH), Area(4, 1, 1, 2), "CPU", "monitor"),
        placed(24, Control.Media, Area(5, 1, 2, 3)),
    )

    private fun state(layout: Layout) = DeckUiState(
        status = LinkStatus.Connected(Way.USB),
        layout = layout,
        pictures = pictures,
        states = buildMap {
            val progress = Progress(position = 60_000, length = 300_000, speed = 1f, canSeek = true, since = now - 15_000)
            val media =
                ComponentState.Media(true, "Clair de lune", "Claude Debussy", PictureId("cover"), true, true, progress)
            put(2, media)
            put(3, ComponentState.Audio(0.42f, isMuted = false))
            put(4, ComponentState.Audio(1f, isMuted = false))
            put(11, ComponentState.Gauge(0.4f, "38 %"))
            put(12, ComponentState.Gauge(0.62f, "19.8 GB"))
            put(14, ComponentState.Gauge(0.88f, "190 °F", background = Rgb(0xB91C1C)))
            put(15, ComponentState.Gauge(0.3f, "4.2 GB"))
            put(16, media)
            put(17, ComponentState.Action(ActionStatus.DONE))
            put(18, ComponentState.Action(ActionStatus.RUNNING))
            put(19, ComponentState.Action(ActionStatus.FAILED))
            put(21, ComponentState.Audio(0.42f, isMuted = true))
            put(22, ComponentState.Audio(0.42f, isMuted = true))
            put(23, ComponentState.Audio(0.42f, isMuted = false))
            put(24, media.copy(canNext = false, isPlaying = false))
            put(25, ComponentState.Audio(1f, isMuted = true))
            (31..36).forEach { put(it, ComponentState.Gauge(0.39f, "12.4 | 1.2 GB", 0.15f, pair = memory)) }
            (51..55).forEach { put(it, ComponentState.Gauge(0.7f, "↓ 12.4 | ↑ 0.8 MB/s", 0.05f, pair = network)) }
            put(56, ComponentState.Gauge(0.88f, "1.6 TB used | 239 GB free", pair = ValuePair("1.6 TB used", "239 GB free", "")))
            put(58, ComponentState.Gauge(0.3f, "1200 rpm"))
            put(59, ComponentState.Gauge(0.3f, "99.2 Mbit/s"))
            put(57, ComponentState.Gauge(0.88f, "1.6 TB used | 239 GB free", pair = ValuePair("1.6 TB used", "239 GB free", "")))
        }.mapKeys { (id, _) -> ComponentId(id.toLong()) },
        runs = mapOf(
            ComponentId(5) to Run(startedAt = now - 95_000),
            ComponentId(6) to Run(startedAt = null, collected = 754_321),
        ),
        history = mapOf(
            ComponentId(11) to List(48) { GraphPoint(0.4f + 0.25f * sin(it / 4f)) },
            ComponentId(51) to List(48) { GraphPoint(0.5f + 0.2f * sin(it / 4f), second = 0.2f + 0.1f * sin(it / 3f)) },
            ComponentId(34) to List(48) { GraphPoint(0.5f + 0.1f * sin(it / 4f), second = 0.15f) },
        ),
        battery = Battery(charge = 0.8f, isCharging = false),
    )

    /** The clock never stands still, so the test moves it by hand. */
    private fun show(state: DeckUiState, turns: Flow<PageId> = emptyFlow(), onDimmed: (Boolean) -> Unit = {}) {
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalNow provides { now }) { DeckScreen(state, events::add, {}, { gets++ }, {}, turns, onDimmed) }
        }
        compose.mainClock.advanceTimeBy(1_000)
    }

    private fun shootAfter(
        name: String,
        minutes: Int,
        settings: Settings = Settings(),
        onDimmed: (Boolean) -> Unit,
    ) {
        show(state(layout(*home)).copy(settings = settings), onDimmed = onDimmed)
        compose.mainClock.advanceTimeBy(minutes * 60_000L + 2_000)
        save(name)
    }

    private fun shoot(name: String, state: DeckUiState) {
        show(state)
        save(name)
    }

    private fun save(name: String) {
        val directory = File("build/screenshots").apply { mkdirs() }
        val picture = compose.onRoot().captureToImage().asAndroidBitmap()
        File(directory, "$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun home() = shoot("phone_home", state(layout(*home)))

    @Test
    fun zoo() = shoot("phone_zoo", state(layout(*zoo)))

    @Test
    fun rows() = shoot("phone_rows", state(layout(*rows)))

    @Test
    @Config(qualifiers = "w393dp-h640dp-xhdpi")
    fun `low rows`() = shoot("phone_low_rows", state(layout(*rows)))

    private val dials = arrayOf(
        placed(71, Control.Clock(withSeconds = true, withDate = true, Dial.PLAIN), Area(0, 0, 4, 2)),
        placed(72, Control.Clock(withSeconds = true, withDate = false, Dial.PLAIN), Area(0, 2, 1, 1)),
        placed(73, Control.Clock(withSeconds = true, withDate = false, Dial.STATION), Area(1, 2, 1, 1)),
        placed(74, Control.Clock(withSeconds = false, withDate = true, Dial.PLAIN), Area(2, 2, 2, 1)),
        placed(75, Control.Clock(withSeconds = true, withDate = true, Dial.STATION), Area(0, 3, 3, 3)),
        placed(76, Control.Clock(withSeconds = true, withDate = true, Dial.STATION), Area(0, 6, 4, 1)),
    )

    @Test
    fun `clocks with hands`() {
        val time = now + 36_000
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalNow provides { time }) {
                DeckScreen(state(layout(*dials)), events::add, {}, {}, {})
            }
        }
        compose.mainClock.advanceTimeBy(1_000)
        save("phone_dials")
        val shown = DateTimeFormatter.ofPattern("h:mm").format(Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()))
        compose.onAllNodesWithContentDescription(shown, substring = true).assertCountEquals(dials.size)
        val (mark, plate) = stationColors()
        assertEquals(Palette.Dark.background, plate)
        assertTrue("light marks", mark.luminance() > 0.7f)
    }

    /** That of the mark at the top of the largest one, and that next to it. */
    private fun stationColors(): Pair<Color, Color> {
        val large = SemanticsMatcher("is large") { it.size.width == it.size.height && it.size.width > 400 }
        val pixels = compose.onNode(hasContentDescription(":", substring = true) and large).captureToImage().toPixelMap()
        fun at(x: Float, y: Float) = pixels[(pixels.width * x).toInt(), (pixels.height * y).toInt()]
        return at(0.5f, 0.09f) to at(0.6f, 0.115f)
    }

    @Test
    fun `clocks with hands in large letters`() {
        RuntimeEnvironment.setFontScale(1.5f)
        shoot("phone_dials_large", state(layout(*dials, isLight = true)))
        assertEquals(Color.Black to Color.White, stationColors())
    }

    @Test
    fun light() = shoot("phone_light", state(layout(*home, isLight = true)))

    @Test
    fun offline() = shoot("phone_offline", state(layout(*home)).copy(status = LinkStatus.Connecting))

    @Test
    fun locked() = shoot("phone_locked", state(layout(*zoo)).copy(isLocked = true))

    @Test
    @Config(qualifiers = "w320dp-h640dp-xhdpi", fontScale = 1.3f)
    fun `locked on a small phone`() = shoot("phone_locked_small", state(layout(*zoo)).copy(isLocked = true))

    @Test
    fun confirm() = shoot("phone_confirm", state(layout(*zoo)).copy(confirming = zoo[8]))

    private val tea = placed(5, Control.Countdown(5_430, usual = 300), Area(1, 5, 2, 2), "Tea", "timer")
    private val timing get() = state(layout(tea, *(home.toList() - home[4]).toTypedArray())).copy(timing = tea.id)

    @Test
    fun `another time`() = shoot("phone_time", timing)

    @Test
    @Config(qualifiers = PHONE_TURNED)
    fun `another time on a turned phone`() = shoot("phone_time_turned", timing)

    @Test
    fun `a time is put together from its parts`() {
        show(timing)
        fun turn(wheel: String, to: Float) {
            compose.onNodeWithContentDescription(wheel).performSemanticsAction(SemanticsActions.SetProgress) { it(to) }
            compose.mainClock.advanceTimeBy(500)
        }
        turn("Hours", 0f)
        turn("Minutes", 0f)
        turn("Seconds", 0f)
        compose.onNodeWithText("Set").assertIsNotEnabled()
        turn("Seconds", 45f)
        turn("Minutes", 59f)
        compose.onNodeWithText("Set").performClick()
        compose.onNodeWithText("As on the computer: 5:00").performClick()
        val chosen = events.filterIsInstance<DeckEvent.TimeChosen>()
        assertEquals(listOf(DeckEvent.TimeChosen(59 * 60 + 45), DeckEvent.TimeChosen(300)), chosen)
    }

    @Test
    fun `a wheel stops at a number`() {
        show(timing)
        compose.onNodeWithContentDescription("Minutes").performTouchInput {
            swipe(center, center.copy(y = center.y - height * 0.45f), durationMillis = 400)
        }
        compose.mainClock.advanceTimeBy(2_000)
        compose.onNodeWithText("Set").performClick()
        val chosen = events.filterIsInstance<DeckEvent.TimeChosen>().single().seconds
        assertTrue("$chosen", chosen > 5_430 && (chosen - 5_430) % 60 == 0L)
    }

    @Test
    fun `not paired`() = shoot("phone_not_paired", DeckUiState(status = LinkStatus.NotPaired))

    @Test
    fun `another version`() {
        shoot("phone_version", DeckUiState(status = LinkStatus.Refused(Refusal.VERSION)))
        compose.onNodeWithText("Get the latest app").performClick()
        assertEquals(1, gets)
    }

    @Test
    fun refused() = shoot("phone_refused", DeckUiState(status = LinkStatus.Refused(Refusal.NOT_PAIRED)))

    @Test
    fun `two values`() = shoot("phone_pairs", state(layout(*pairs)))

    @Test
    fun `two values in light`() = shoot("phone_pairs_light", state(layout(*pairs).copy(isLight = true)))

    @Test
    @Config(qualifiers = PHONE_TURNED)
    fun `phone turned`() = shoot("phone_turned", state(layout(*home)))

    @Test
    fun `a page with its own grid`() {
        val usual = layout()
        val corner = placed(81, Control.Microphone, Area(2, 1, 1, 1), "Corner", "monitor")
        val page = usual.pages.first().copy(components = listOf(corner), grid = Grid(columns = 3, rows = 2))
        shoot("phone_page_grid", state(usual.copy(pages = listOf(page))))
        val corners = compose.onNodeWithText("Corner").fetchSemanticsNode().boundsInRoot.center
        val screen = compose.onRoot().fetchSemanticsNode().size
        assertTrue("in the last column of three", corners.x > screen.width * 0.7f)
        assertTrue("in the second row of two", corners.y in screen.height * 0.6f..screen.height * 0.85f)
    }

    @Test
    @Config(qualifiers = PHONE_TURNED)
    fun sideways() = shoot("phone_sideways", state(layout(*sideways, columns = 7, rows = 4)))

    @Test
    @Config(qualifiers = "w393dp-h851dp-xhdpi", fontScale = 1.3f)
    fun `large letters`() = shoot("phone_rows_large", state(layout(*rows)))

    @Test
    @Config(qualifiers = PHONE_TURNED)
    fun `many small cells`() {
        val small = arrayOf(
            placed(1, Control.Clock(withSeconds = false, withDate = true), Area(0, 0, 2, 1)),
            placed(2, Control.Media, Area(0, 3, 3, 1)),
            placed(3, Control.Volume(VolumeControl.SLIDER), Area(7, 0, 1, 4), icon = "volume"),
            placed(36, Control.Gauge(GaugeView.BAR), Area(3, 3, 1, 1), "RAM / swap", "monitor"),
            placed(33, Control.Gauge(GaugeView.VALUE), Area(4, 3, 1, 1), "RAM / swap", "monitor"),
            placed(32, Control.Gauge(GaugeView.BAR), Area(5, 3, 2, 1), "RAM / swap", "monitor"),
            placed(6, Control.Stopwatch(withMillis = true), Area(6, 0, 1, 1), icon = "timer"),
            placed(27, Control.Page(PageId(2)), Area(5, 0, 1, 1), "More", "monitor"),
        )
        shoot("phone_small_cells", state(layout(*small, columns = 8, rows = 4)))
    }

    @Test
    @Config(qualifiers = TABLET)
    fun tablet() = shoot("tablet", state(layout(*zoo)))

    @Test
    @Config(qualifiers = TABLET_TURNED)
    fun `tablet turned`() = shoot("tablet_turned", state(layout(*home)))

    @Test
    fun `touches say what was meant`() {
        show(state(layout(*home)).copy(runs = emptyMap()))
        compose.onNodeWithContentDescription("Microphone").performClick()
        compose.onNodeWithContentDescription("Next").performClick()
        compose.onNodeWithContentDescription("Countdown").performClick()
        compose.onNodeWithContentDescription("Stopwatch").performSemanticsAction(SemanticsActions.OnLongClick)
        compose.onNodeWithContentDescription("Countdown").performSemanticsAction(SemanticsActions.OnLongClick)
        compose.mainClock.advanceTimeBy(100)
        assertEquals(
            listOf(
                DeckEvent.Touched(home[3], Gesture.Tap),
                DeckEvent.Touched(home[1], Gesture.Next),
                DeckEvent.TimerToggled(home[4]),
                DeckEvent.TimerReset(home[5]),
                DeckEvent.TimeAsked(home[4]),
            ),
            events.filterNot { it is DeckEvent.PageShown },
        )
    }

    @Test
    fun `only a button that takes it can be held`() {
        val lamp = placed(61, Control.Button(false, canHold = true), Area(0, 0, 1, 1), "Lamp")
        val heater = placed(62, Control.Button(false), Area(1, 0, 1, 1), "Heater")
        show(state(layout(lamp, heater)))
        compose.onNodeWithContentDescription("Lamp").performSemanticsAction(SemanticsActions.OnLongClick)
        compose.onNodeWithContentDescription("Heater").assert(keyNotDefined(SemanticsActions.OnLongClick))
        compose.mainClock.advanceTimeBy(100)
        assertEquals(DeckEvent.Touched(lamp, Gesture.Hold), events.last())
    }

    @Test
    fun `holding a countdown that was started puts it back`() {
        show(state(layout(*home)))
        compose.onNodeWithContentDescription("Countdown").performSemanticsAction(SemanticsActions.OnLongClick)
        compose.mainClock.advanceTimeBy(100)
        assertEquals(DeckEvent.TimerReset(home[4]), events.last())
    }

    @Test
    fun `a button turns to its page`() {
        show(state(layout(*rows)).copy(status = LinkStatus.Connecting))
        compose.onNodeWithContentDescription("Gone").assertIsNotEnabled()
        compose.onNodeWithContentDescription("More").performClick()
        compose.mainClock.advanceTimeBy(2_000)
        assertEquals(DeckEvent.PageShown(PageId(2)), events.last())
        assertTrue("only the pages are told of", events.all { it is DeckEvent.PageShown })
    }

    @Test
    fun `the computer turns the pages that there are`() {
        val turns = MutableSharedFlow<PageId>(extraBufferCapacity = 2)
        show(state(layout(*rows)), turns)
        turns.tryEmit(PageId(99))
        compose.mainClock.advanceTimeBy(2_000)
        assertEquals(listOf(DeckEvent.PageShown(PageId(1))), events)
        turns.tryEmit(PageId(2))
        compose.mainClock.advanceTimeBy(2_000)
        assertEquals(DeckEvent.PageShown(PageId(2)), events.last())
    }

    @Test
    fun `buttons show what they switch`() {
        val green = Face("Door", onBackground = Rgb(0x2E7D32), onForeground = Rgb(0xFFF59D))
        val inGreen = placed(55, Control.Button(false), Area(1, 1, 1, 1)).copy(face = green)
        val buttons = arrayOf(
            placed(51, Control.Button(false), Area(0, 0, 1, 1), "Lamp", "monitor"),
            placed(52, Control.Button(false), Area(1, 0, 1, 1), "Heater", "monitor"),
            placed(53, Control.Button(false), Area(2, 0, 2, 1), "Outside", "monitor"),
            placed(54, Control.Button(false), Area(0, 1, 1, 1), "Week", "monitor"),
            inGreen,
        )
        val states = mapOf(
            51L to ComponentState.Action(ActionStatus.DONE, isOn = true),
            52L to ComponentState.Action(ActionStatus.IDLE, isOn = false),
            53L to ComponentState.Action(ActionStatus.IDLE, text = "21 °C"),
            55L to ComponentState.Action(ActionStatus.IDLE, isOn = true),
            54L to ComponentState.Action(ActionStatus.IDLE, text = "a line that is too long for its tile"),
        ).mapKeys { (id, _) -> ComponentId(id) }
        shoot("phone_status", state(layout(*buttons)).copy(states = states))
        fun says(name: String, state: String) = compose.onNodeWithContentDescription(name)
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, state))
        says("Lamp", "Done, On")
        fun colorOf(name: String) = compose.onNodeWithContentDescription(name).captureToImage().run {
            toPixelMap()[width / 2, height / 10]
        }
        assertEquals(Color(0xFF2E7D32), colorOf("Door"))
        assertEquals("the accent", Color(0xFFE4572E), colorOf("Lamp"))
        says("Heater", "Off")
        says("Outside", "21 °C")
    }

    @Test
    fun `what the app cannot draw asks for an update`() {
        show(state(layout(placed(41, Control.Unknown, Area(0, 0, 2, 2), "New thing", "monitor"))))
        compose.onNodeWithText("New thing").assertExists()
        compose.onNodeWithText("Update the app").assertExists()
    }

    @Test
    fun `a gauge says what it measures even where its name has no room`() {
        show(state(layout(*rows)))
        compose.onAllNodesWithContentDescription("RAM / swap, 12.4, 1.2 GB").assertCountEquals(6)
    }

    @Test
    fun `thousandths go on while the stopwatch runs`() {
        var time = now
        val running = state(layout(*rows)).copy(runs = mapOf(ComponentId(6) to Run(startedAt = now)))
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalNow provides { time }) { DeckScreen(running, events::add, {}, {}, {}) }
        }
        time = now + 61_234
        compose.mainClock.advanceTimeBy(100)
        compose.onNodeWithText("1:01.234", useUnmergedTree = true).assertExists()
    }

    @Test
    fun `a touch moves the motor, unless that is turned off`() {
        lateinit var feel: Feel
        var isOn by mutableStateOf(false)
        compose.setContent { feel = rememberFeel(isOn) }
        val motor = shadowOf(context.getSystemService(Vibrator::class.java))
        feel.press()
        assertNull(motor.vibrationAttributesFromLastVibration)
        isOn = true
        compose.waitForIdle()
        feel.press()
        val attributes = motor.vibrationAttributesFromLastVibration as VibrationAttributes
        assertEquals("not as touch feedback, which the phone may ignore", VibrationAttributes.USAGE_MEDIA, attributes.usage)
    }

    @Test
    fun `the volume is felt when it is taken hold of, and not while it moves`() {
        compose.setContent {
            CompositionLocalProvider(LocalFeel provides rememberFeel(isOn = true)) {
                DeckScreen(state(layout(*home)), events::add, {}, {}, {})
            }
        }
        val volume = compose.onNodeWithContentDescription("Volume")
        val motor = shadowOf(context.getSystemService(Vibrator::class.java))
        volume.performTouchInput {
            down(center)
            moveBy(Offset(0f, -height / 10f))
        }
        assertNotNull(motor.vibrationAttributesFromLastVibration)
        ShadowVibrator.reset()
        volume.performTouchInput {
            repeat(5) { moveBy(Offset(0f, -height / 20f)) }
            up()
        }
        assertNull(motor.vibrationAttributesFromLastVibration)
    }

    @Test
    fun `switches between computers`() {
        val desktops = listOf(PairedDesktop("ab", "Workshop", emptyList()), PairedDesktop("cd", "Attic", emptyList()))
        val several = state(layout(*home)).copy(desktops = desktops, desktop = "ab")
        shoot("phone_computers", several.copy(isChoosingDesktop = true))
        compose.onNodeWithText("Attic").performClick()
        assertEquals(DeckEvent.DesktopChosen("cd"), events.last())
        compose.onNodeWithContentDescription("Connected over USB").performClick()
        assertEquals(DeckEvent.DesktopsAsked, events.last())
    }

    @Test
    fun `asks to ring`() {
        shoot("phone_ring", state(layout(*home)).copy(isAskingToRing = true))
        compose.onNodeWithText("Not now").performClick()
        assertEquals(DeckEvent.AskedToRing, events.last())
    }

    @Test
    fun `the first touch on a dimmed deck does something`() {
        var isDim = false
        shootAfter("phone_dim", minutes = 5) { isDim = it }
        assertTrue(isDim)
        events.clear()
        compose.onNodeWithContentDescription("Next").performTouchInput { click() }
        compose.mainClock.advanceTimeBy(1_000)
        assertFalse(isDim)
        assertEquals(listOf(DeckEvent.Touched(home[1], Gesture.Next)), events)
    }

    @Test
    fun `the touch that wakes up the deck does nothing else, if the user wants that`() {
        var isDim = false
        shootAfter("phone_dim", minutes = 5, Settings(touchWhileDim = false)) { isDim = it }
        assertTrue(isDim)
        events.clear()
        compose.onNodeWithContentDescription("Next").performTouchInput { click() }
        compose.mainClock.advanceTimeBy(1_000)
        assertFalse(isDim)
        assertEquals(emptyList<DeckEvent>(), events)
        compose.onNodeWithContentDescription("Next").performTouchInput { click() }
        compose.mainClock.advanceTimeBy(1_000)
        assertEquals(DeckEvent.Touched(home[1], Gesture.Next), events.last())
        compose.mainClock.advanceTimeBy(4 * 60_000)
        assertFalse("it was touched", isDim)
        compose.mainClock.advanceTimeBy(60_000)
        assertTrue(isDim)
    }

    @Test
    fun `a deck that is needed stays bright`() {
        var isDim = false
        val usual = state(layout(*home))
        var state by mutableStateOf(usual.copy(isRinging = true))
        fun become(next: DeckUiState, forMillis: Long) {
            compose.runOnUiThread { state = next }
            compose.waitForIdle()
            compose.mainClock.advanceTimeBy(forMillis)
        }
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalNow provides { now }) { DeckScreen(state, {}, {}, {}, {}) { isDim = it } }
        }
        compose.mainClock.advanceTimeBy(6 * 60_000L)
        assertFalse("it rings", isDim)
        become(usual.copy(settings = Settings(dimAfter = DimAfter.NEVER)), 20 * 60_000L)
        assertFalse("the user does not want it", isDim)
        become(usual.copy(settings = Settings(keepScreenOn = false)), 20 * 60_000L)
        assertFalse("the phone turns it off", isDim)
        become(usual, 6 * 60_000L)
        assertTrue(isDim)
        become(usual.copy(isRinging = true), 1_000)
        assertFalse("it rings again", isDim)
    }

    @Test
    fun `only a clock is left after a long time`() {
        var isDim = false
        shootAfter("phone_clock", minutes = 30) { isDim = it }
        assertTrue(isDim)
        val time = DateTimeFormatter.ofPattern("h:mm").format(Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()))
        compose.onAllNodesWithText(time, substring = true).assertCountEquals(2)
        events.clear()
        compose.onNodeWithContentDescription("Next").performTouchInput { click() }
        compose.mainClock.advanceTimeBy(2_000)
        assertFalse(isDim)
        assertEquals("the touch only wakes it up", emptyList<DeckEvent>(), events)
        save("phone_awake")
    }

    @Test
    fun `the clock that is left can have hands`() = restsWith(Dial.PLAIN)

    @Test
    fun `the clock that is left can be that of a station`() = restsWith(Dial.STATION)

    private fun restsWith(dial: Dial) {
        shootAfter("phone_clock_${dial.name.lowercase()}", minutes = 30, Settings(clockDial = dial)) {}
        val time = DateTimeFormatter.ofPattern("h:mm").format(Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()))
        compose.onNodeWithContentDescription(time, substring = true).assertExists()
        events.clear()
        compose.onNodeWithContentDescription("Next").performTouchInput { click() }
        compose.mainClock.advanceTimeBy(2_000)
        assertEquals("the touch only wakes it up", emptyList<DeckEvent>(), events)
        compose.onNodeWithContentDescription(time, substring = true).assertDoesNotExist()
    }

    @Test
    fun `the clock is somewhere else every minute`() {
        val places = (0L..200L).map(::clockPlace)
        assertTrue(places.all { (x, y) -> x in 0f..1f && y in 0f..1f })
        assertTrue(places.zipWithNext().all { (a, b) -> abs(a.first - b.first) + abs(a.second - b.second) > 0.3f })
        val quarters = places.groupingBy { (x, y) -> (x * 2).toInt() to (y * 2).toInt() }.eachCount()
        assertTrue("$quarters", quarters.size == 4 && quarters.values.all { it > 40 })
    }

    @Test
    fun `a page that the computer turns wakes up the deck, unless that is turned off`() {
        var isDim = false
        val turns = MutableSharedFlow<PageId>(extraBufferCapacity = 1)
        val usual = state(layout(*rows))
        var state by mutableStateOf(usual)
        fun turnTo(page: Long, afterMinutes: Int) {
            compose.mainClock.advanceTimeBy(afterMinutes * 60_000L + 2_000)
            assertTrue(isDim)
            turns.tryEmit(PageId(page))
            compose.mainClock.advanceTimeBy(2_000)
        }
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalNow provides { now }) { DeckScreen(state, {}, {}, {}, {}, turns) { isDim = it } }
        }
        turnTo(99, afterMinutes = 5)
        assertTrue("there is no such page", isDim)
        turnTo(2, afterMinutes = 30)
        assertFalse(isDim)
        compose.runOnUiThread { state = usual.copy(settings = Settings(wakeOnTurn = false)) }
        compose.waitForIdle()
        turnTo(1, afterMinutes = 5)
        assertTrue("the user does not want it", isDim)
    }

    @Test
    fun `the deck wanders within its margin`() {
        val places = (0..500).map(::wanderedAfter)
        assertEquals(0 to 0, places.first())
        assertTrue(places.all { (x, y) -> abs(x) <= 4 && abs(y) <= 3 })
        assertTrue(places.zipWithNext().all { (a, b) -> abs(a.first - b.first) <= 1 && abs(a.second - b.second) <= 1 })
        assertTrue(places.toSet().size > 20)
    }

    @Test
    fun `a track goes on where the finger is lifted`() {
        show(state(layout(*home)))
        val bar = compose.onNodeWithContentDescription("Position")
        bar.assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "1:15 of 5:00"))
        bar.performTouchInput { swipe(centerLeft, center, durationMillis = 300) }
        compose.mainClock.advanceTimeBy(100)
        bar.assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "2:30 of 5:00"))
        bar.performTouchInput { click(center.copy(x = width * 0.75f)) }
        compose.mainClock.advanceTimeBy(100)
        val said = events.mapNotNull { ((it as? DeckEvent.Touched)?.gesture as? Gesture.Set)?.value }
        assertEquals(2, said.size)
        assertEquals(0.5f, said.first(), 0.01f)
        assertEquals(0.75f, said.last(), 0.01f)
        compose.mainClock.advanceTimeBy(2_000)
        bar.assert(SemanticsMatcher.expectValue(SemanticsProperties.StateDescription, "1:15 of 5:00"))
    }

    private fun touchpad(hasButtons: Boolean = false, hasPages: Boolean = true) =
        placed(91, Control.Touchpad(hasButtons, hasPages), Area(0, 0, 4, 7), icon = "monitor")

    private fun allowed(touchpad: Placed): DeckUiState = state(layout(touchpad)).run {
        copy(states = states + (touchpad.id to ComponentState.Action(ActionStatus.IDLE)))
    }

    private fun gestures() = events.mapNotNull { (it as? DeckEvent.Touched)?.gesture }

    private fun pagesShown() = events.mapNotNull { (it as? DeckEvent.PageShown)?.page }

    @Test
    fun `a finger on the touchpad moves the pointer and not the page`() {
        shoot("phone_touchpad", allowed(touchpad()))
        compose.onNodeWithContentDescription("Touchpad").performTouchInput {
            swipe(centerRight.copy(x = width * 0.9f), centerLeft.copy(x = width * 0.1f), durationMillis = 300)
        }
        compose.mainClock.advanceTimeBy(2_000)
        assertTrue("${gestures()}", gestures().isNotEmpty() && gestures().all { it is Gesture.Move && it.x <= 0f })
        assertEquals(listOf(PageId(1)), pagesShown())
    }

    @Test
    fun `taps on the touchpad click`() {
        show(allowed(touchpad()))
        val pad = compose.onNodeWithContentDescription("Touchpad")
        pad.performTouchInput { click() }
        compose.mainClock.advanceTimeBy(1_000)
        assertEquals(listOf(Gesture.Press(PointerButton.LEFT), Gesture.Release), gestures())
        events.clear()
        pad.performTouchInput {
            down(0, center)
            down(1, center.copy(x = width * 0.7f))
            advanceEventTime(50)
            up(0)
            up(1)
        }
        compose.mainClock.advanceTimeBy(1_000)
        assertEquals(listOf<Gesture>(Gesture.Click(PointerButton.RIGHT)), gestures())
    }

    @Test
    fun `a touch that Android takes away does not click`() {
        show(allowed(touchpad()))
        compose.onNodeWithContentDescription("Touchpad").performTouchInput {
            down(center)
            advanceEventTime(50)
            cancel()
        }
        compose.mainClock.advanceTimeBy(1_000)
        assertEquals(emptyList<Gesture>(), gestures())
    }

    @Test
    fun `the arrows of a touchpad turn the page`() {
        show(allowed(touchpad()))
        compose.onNodeWithContentDescription("Next page").performClick()
        compose.mainClock.advanceTimeBy(2_000)
        assertEquals(listOf(PageId(1), PageId(2)), pagesShown())
        assertEquals(emptyList<Gesture>(), gestures())
    }

    @Test
    fun `a touchpad has buttons if the user wants them`() {
        shoot("phone_touchpad_buttons", allowed(touchpad(hasButtons = true, hasPages = false)))
        compose.onNodeWithContentDescription("Next page").assertDoesNotExist()
        compose.onNodeWithContentDescription("Touchpad").performTouchInput {
            down(0, bottomRight.copy(x = width * 0.75f, y = height * 0.97f))
            down(1, center)
            repeat(10) {
                advanceEventTime(16)
                moveBy(1, Offset(10f, 0f))
            }
            up(1)
            up(0)
        }
        compose.mainClock.advanceTimeBy(1_000)
        assertEquals(Gesture.Press(PointerButton.RIGHT), gestures().first())
        assertEquals(Gesture.Release, gestures().last())
        assertTrue("${gestures()}", gestures().drop(1).dropLast(1).run { isNotEmpty() && all { it is Gesture.Move } })
    }

    @Test
    fun `the button that was touched last is the one that is held`() {
        show(allowed(touchpad(hasButtons = true)))
        compose.onNodeWithContentDescription("Touchpad").performTouchInput {
            val low = bottomCenter.copy(y = height * 0.97f)
            down(0, low.copy(x = width * 0.25f))
            down(1, low.copy(x = width * 0.75f))
            up(0)
            advanceEventTime(50)
            up(1)
        }
        compose.mainClock.advanceTimeBy(1_000)
        val each = listOf(PointerButton.LEFT, PointerButton.RIGHT)
        assertEquals(each.flatMap { listOf(Gesture.Press(it), Gesture.Release) }, gestures())
    }

    @Test
    fun `no button stays down when the touchpad goes away`() {
        var shown by mutableStateOf(allowed(touchpad(hasButtons = true)))
        compose.mainClock.autoAdvance = false
        compose.setContent { DeckScreen(shown, events::add, {}, {}, {}) }
        compose.mainClock.advanceTimeBy(1_000)
        compose.onNodeWithContentDescription("Touchpad").performTouchInput { down(center.copy(y = height * 0.97f)) }
        compose.mainClock.advanceTimeBy(100)
        shown = shown.copy(isLocked = true)
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(100)
        assertEquals(listOf(Gesture.Press::class, Gesture.Release::class), gestures().map { it::class })
    }

    @Test
    fun `a touchpad that is not allowed says so and lets the page turn`() {
        shoot("phone_touchpad_not_allowed", state(layout(touchpad())).run {
            copy(states = states + (ComponentId(91) to ComponentState.Unavailable))
        })
        compose.onNodeWithText("Allow it on the computer").assertExists()
        compose.onNodeWithContentDescription("Touchpad").performTouchInput {
            swipe(centerRight.copy(x = width * 0.9f), centerLeft.copy(x = width * 0.1f), durationMillis = 300)
        }
        compose.mainClock.advanceTimeBy(2_000)
        assertEquals(emptyList<Gesture>(), gestures())
        assertEquals(PageId(2), pagesShown().last())
    }

    @Test
    fun `the slider follows the finger from where it was`() {
        show(state(layout(*home)))
        compose.onNodeWithContentDescription("Volume").performTouchInput {
            swipe(center, center.copy(y = center.y - height / 4f), durationMillis = 300)
        }
        compose.mainClock.advanceTimeBy(1_000)
        val said = events.mapNotNull { ((it as? DeckEvent.Touched)?.gesture as? Gesture.Set)?.value }
        assertTrue("$said", said.isNotEmpty() && said.first() < 0.55f && said.last() in 0.55f..0.68f)
        compose.onNodeWithContentDescription("Volume").performClick()
        compose.mainClock.advanceTimeBy(100)
        assertEquals(DeckEvent.Touched(home[2], Gesture.Tap), events.last())
    }
}
