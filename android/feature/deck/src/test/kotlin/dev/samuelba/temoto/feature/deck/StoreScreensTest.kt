package dev.samuelba.temoto.feature.deck

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import dev.samuelba.temoto.core.model.ActionStatus
import dev.samuelba.temoto.core.model.Area
import dev.samuelba.temoto.core.model.Battery
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.GaugeView
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PictureId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.Progress
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.model.ValuePair
import dev.samuelba.temoto.core.model.VolumeControl
import dev.samuelba.temoto.core.model.Way
import dev.samuelba.temoto.feature.deck.tile.GRAPH_POINTS
import dev.samuelba.temoto.feature.deck.tile.LocalNow
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import kotlin.math.sin

private const val BLUE = 0x2F6FED
private const val TEAL = 0x12806A
private const val PURPLE = 0x7A4FD0
private const val AMBER = 0xFFC861
private const val RED = 0xC23B4B

/** Draws the decks for the pictures of the store and the README, which the scripts in `docs` use. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w411dp-h891dp-xhdpi")
class StoreScreensTest {

    @get:Rule
    val compose = createComposeRule()

    private val now = 1_777_883_040_000L

    private fun picture(name: String): ImageBitmap =
        checkNotNull(javaClass.getResourceAsStream("/store/$name.png")) { "no picture $name" }
            .use(BitmapFactory::decodeStream)
            .asImageBitmap()

    private val home = arrayOf(
        placed(1, Control.Clock(withSeconds = false, withDate = true), Area(0, 0, 4, 1)),
        placed(2, Control.Media, Area(0, 1, 4, 2)),
        placed(3, Control.Volume(VolumeControl.SLIDER), Area(0, 3, 1, 4), icon = "volume-2"),
        placed(4, Control.Microphone, Area(1, 3, 2, 2), icon = "mic"),
        placed(5, Control.Button(false), Area(3, 3, 1, 1), "Browser", "globe", BLUE),
        placed(6, Control.Button(false), Area(3, 4, 1, 1), "Files", "folder"),
        placed(7, Control.Countdown(1_500), Area(1, 5, 2, 2), "Focus", "hourglass"),
        placed(8, Control.Button(false), Area(3, 5, 1, 1), "Screen off", "monitor-off"),
        placed(9, Control.Page(PageId(2)), Area(3, 6, 1, 1), "More", "layers"),
    )

    private val buttons = arrayOf(
        placed(11, Control.Button(false), Area(0, 0, 1, 1), "Browser", "globe", BLUE),
        placed(12, Control.Button(false), Area(1, 0, 1, 1), "Mail", "mail"),
        placed(13, Control.Button(false), Area(2, 0, 1, 1), "Calendar", "calendar"),
        placed(14, Control.Button(false), Area(0, 1, 1, 1), "Start work", "list-checks"),
        placed(15, Control.Button(false), Area(1, 1, 1, 1), "Editor", "code", PURPLE),
        placed(16, Control.Button(false), Area(2, 1, 1, 1), "Chat", "message-circle", TEAL),
        placed(17, Control.Button(false), Area(0, 2, 1, 1), "Terminal", "terminal"),
        placed(18, Control.Button(false), Area(1, 2, 1, 1), "Headphones", "headphones"),
        placed(19, Control.Button(false), Area(2, 2, 1, 1), "Desk lamp", "lightbulb", AMBER),
        placed(20, Control.Button(false), Area(0, 3, 1, 1), "Screenshot", "camera"),
        placed(21, Control.Button(false), Area(1, 3, 1, 1), "Back up", "hard-drive"),
        placed(22, Control.Button(true), Area(2, 3, 1, 1), "Screen off", "monitor-off", RED),
        placed(23, Control.Page(PageId(1)), Area(0, 4, 1, 1), "Home", "layers"),
        placed(24, Control.Media, Area(1, 4, 2, 1)),
    )

    private val system = arrayOf(
        placed(31, Control.Gauge(GaugeView.GRAPH), Area(0, 0, 4, 2), "CPU", "cpu"),
        placed(32, Control.Gauge(GaugeView.GRAPH), Area(0, 2, 4, 2), "Network", "arrow-down-up"),
        placed(33, Control.Gauge(GaugeView.BAR), Area(0, 4, 4, 1), "RAM / swap", "memory-stick"),
        placed(34, Control.Gauge(GaugeView.BAR), Area(0, 5, 2, 1), "Disk", "hard-drive"),
        placed(35, Control.Gauge(GaugeView.VALUE), Area(2, 5, 2, 1), "CPU", "thermometer"),
        placed(36, Control.PhoneBattery(GaugeView.BAR), Area(0, 6, 2, 1), "Phone", "smartphone"),
        placed(37, Control.Gauge(GaugeView.VALUE), Area(2, 6, 2, 1), "Fan", "fan"),
    )

    private val coding = arrayOf(
        placed(41, Control.Button(false), Area(0, 0, 2, 1), "Save", "save"),
        placed(42, Control.Button(false), Area(2, 0, 2, 1), "Commands", "terminal"),
        placed(43, Control.Button(false), Area(0, 1, 2, 1), "Go to file", "file-search"),
        placed(44, Control.Button(false), Area(2, 1, 2, 1), "Find in files", "search"),
        placed(45, Control.Button(false), Area(0, 2, 2, 1), "Build", "hammer", TEAL),
        placed(46, Control.Button(false), Area(2, 2, 2, 1), "Debug", "bug", PURPLE),
        placed(2, Control.Media, Area(0, 3, 4, 1)),
        placed(1, Control.Clock(withSeconds = false, withDate = true), Area(4, 0, 3, 1)),
        placed(7, Control.Countdown(1_500), Area(4, 1, 3, 1), "Focus", "hourglass"),
        placed(31, Control.Gauge(GaugeView.GRAPH), Area(4, 2, 3, 1), "CPU", "cpu"),
        placed(33, Control.Gauge(GaugeView.BAR), Area(4, 3, 3, 1), "RAM / swap", "memory-stick"),
    )

    private val sideways = arrayOf(
        placed(3, Control.Volume(VolumeControl.SLIDER), Area(0, 0, 1, 4), icon = "volume-2"),
        placed(1, Control.Clock(withSeconds = false, withDate = true), Area(1, 0, 3, 1)),
        placed(2, Control.Media, Area(1, 1, 3, 2)),
        placed(33, Control.Gauge(GaugeView.BAR), Area(1, 3, 3, 1), "RAM / swap", "memory-stick"),
        placed(4, Control.Microphone, Area(4, 0, 2, 2), icon = "mic"),
        placed(5, Control.Button(false), Area(6, 0, 1, 1), "Browser", "globe", BLUE),
        placed(15, Control.Button(false), Area(6, 1, 1, 1), "Editor", "code", PURPLE),
        placed(31, Control.Gauge(GaugeView.GRAPH), Area(4, 2, 2, 2), "CPU", "cpu"),
        placed(19, Control.Button(false), Area(6, 2, 1, 1), "Desk lamp", "lightbulb", AMBER),
        placed(9, Control.Page(PageId(2)), Area(6, 3, 1, 1), "More", "layers"),
    )

    private fun wave(base: Float, height: Float, pace: Float) = List(GRAPH_POINTS) {
        GraphPoint(base + height * sin(it / pace) + height / 2 * sin(it / (pace / 3.7f)) + height / 4 * sin(it * 2.1f))
    }

    private val song = ComponentState.Media(
        isPlaying = true, title = "Clair de lune", artist = "Claude Debussy", cover = PictureId("cover"),
        canPrevious = true, canNext = true,
        progress = Progress(position = 134_000, length = 302_000, speed = 1f, canSeek = true, since = now),
    )

    private fun state(layout: Layout) = DeckUiState(
        status = LinkStatus.Connected(Way.NETWORK),
        layout = layout,
        pictures = picturesOf(layout.pages.flatMap { it.components }),
        states = mapOf(
            2L to song,
            3L to ComponentState.Audio(0.62f, isMuted = false),
            4L to ComponentState.Audio(1f, isMuted = false),
            14L to ComponentState.Action(ActionStatus.DONE),
            18L to ComponentState.Action(ActionStatus.IDLE, isOn = true),
            21L to ComponentState.Action(ActionStatus.RUNNING),
            24L to song,
            31L to ComponentState.Gauge(0.38f, "38 %"),
            32L to ComponentState.Gauge(0.6f, "↓ 84.2 | ↑ 6.1 MB/s", second = 0.05f, pair = ValuePair("↓ 84.2", "↑ 6.1", "MB/s")),
            33L to ComponentState.Gauge(0.39f, "12.4 | 1.2 GB", second = 0.15f, pair = ValuePair("12.4", "1.2", "GB")),
            34L to ComponentState.Gauge(0.62f, "1.2 TB"),
            35L to ComponentState.Gauge(0.52f, "52 °C"),
            37L to ComponentState.Gauge(0.32f, "590 rpm"),
        ).mapKeys { (id, _) -> ComponentId(id) },
        runs = mapOf(ComponentId(7) to Run(startedAt = now - 400_000)),
        history = mapOf(
            ComponentId(31) to wave(base = 0.36f, height = 0.14f, pace = 5f),
            ComponentId(32) to wave(base = 0.5f, height = 0.2f, pace = 9f)
                .zip(wave(base = 0.13f, height = 0.05f, pace = 6f)) { down, up -> down.copy(second = up.fill) },
        ),
        battery = Battery(charge = 0.8f, isCharging = true),
    )

    private fun picturesOf(components: List<Placed>): Map<PictureId, ImageBitmap> =
        (components.mapNotNull { it.face.icon?.picture } + PictureId("cover"))
            .distinct()
            .associateWith { picture(it.value) }

    private fun shoot(name: String, layout: Layout) {
        compose.mainClock.autoAdvance = false
        compose.setContent {
            CompositionLocalProvider(LocalNow provides { now }) { DeckScreen(state(layout), {}, {}, {}, {}) }
        }
        compose.mainClock.advanceTimeBy(1_000)
        val drawn = compose.onRoot().captureToImage().asAndroidBitmap()
        val directory = File("build/screenshots").apply { mkdirs() }
        File(directory, "store_$name.png").outputStream().use { drawn.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun home() = shoot("home", layout(*home))

    @Test
    fun buttons() = shoot("buttons", layout(*buttons, columns = 3, rows = 5))

    @Test
    fun system() = shoot("system", layout(*system))

    @Test
    @Config(qualifiers = "w891dp-h411dp-land-xhdpi")
    fun sideways() = shoot("sideways", layout(*sideways, columns = 7, rows = 4, isLight = true))

    @Test
    @Config(qualifiers = "w891dp-h411dp-land-xhdpi")
    fun `a page for coding`() = shoot("coding", layout(*coding, columns = 7, rows = 4))
}
