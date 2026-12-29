package dev.samuelba.temoto.feature.deck

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import dev.samuelba.temoto.core.designsystem.LocalPalette
import dev.samuelba.temoto.core.model.Dial
import dev.samuelba.temoto.core.model.DimAfter
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.feature.deck.tile.DialColors
import dev.samuelba.temoto.feature.deck.tile.DialPicture
import dev.samuelba.temoto.feature.deck.tile.StationRed
import dev.samuelba.temoto.feature.deck.tile.rememberTimeFormat
import dev.samuelba.temoto.feature.deck.tile.secondsFrom
import kotlinx.coroutines.delay
import java.time.Instant
import java.time.ZoneId
import kotlin.math.abs
import kotlin.time.Duration.Companion.minutes

/** On top of the lowest brightness of the screen, which is still bright in a dark room. */
private const val DARKNESS = 0.6f

/** Bright enough to be read at the lowest brightness, and no brighter. */
private val ClockColor = Color(0xFF9A9A9A)

/** How much is left of the color of the second hand, for the same reason. */
private const val CLOCK_ACCENT = 0.7f
private val DialSize = 180.dp

private enum class Rest { NONE, DIM, CLOCK }

/**
 * Darkens [content] when it was not touched for a while, and later leaves only a clock of it, unless [isNeeded]. The
 * touch that wakes it up does nothing else, except with [Settings.touchWhileDim] while the content can still be seen. It also
 * wakes up when [wakes] changes.
 */
@Composable
internal fun Dimming(
    settings: Settings,
    isNeeded: Boolean,
    wakes: Int,
    onDimmed: (Boolean) -> Unit,
    content: @Composable () -> Unit,
) {
    val after = if (settings.keepScreenOn) settings.dimAfter else DimAfter.NEVER
    var touches by remember { mutableIntStateOf(0) }
    var rest by remember { mutableStateOf(Rest.NONE) }
    val tell by rememberUpdatedState(onDimmed)
    LaunchedEffect(after, settings.clockAfter, isNeeded, touches, wakes) {
        rest = Rest.NONE
        val untilDim = after.minutes
        if (untilDim == null || isNeeded) return@LaunchedEffect
        delay(untilDim.minutes)
        rest = Rest.DIM
        val untilClock = settings.clockAfter.minutes ?: return@LaunchedEffect
        delay((untilClock - untilDim).minutes)
        rest = Rest.CLOCK
    }
    LaunchedEffect(rest != Rest.NONE) { tell(rest != Rest.NONE) }
    LifecycleResumeEffect(Unit) {
        touches++
        onPauseOrDispose {}
    }
    val wanted = when (rest) {
        Rest.NONE -> 0f
        Rest.DIM -> DARKNESS
        Rest.CLOCK -> 1f
    }
    val darkness by animateFloatAsState(wanted, tween(if (rest == Rest.NONE) 150 else 1_000), label = "darkness")
    Box(
        Modifier.fillMaxSize().pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    if (event.type == PointerEventType.Press || event.type == PointerEventType.Release) touches++
                }
            }
        },
    ) {
        Box(
            Modifier.fillMaxSize().drawWithContent {
                if (darkness < 1) drawContent()
                if (darkness > 0) drawRect(Color.Black, alpha = darkness)
            },
        ) { content() }
        val isAwake = rest == Rest.NONE || (rest == Rest.DIM && settings.touchWhileDim)
        if (!isAwake) Box(Modifier.fillMaxSize().pointerInput(Unit) {})
        if (rest == Rest.CLOCK) RestingClock(settings.clockDial)
    }
}

/** The time, at another place every minute. */
@Composable
private fun RestingClock(dial: Dial?) {
    val time = rememberTimeFormat(withSeconds = false)
    val accent = if (dial == Dial.STATION) StationRed else LocalPalette.current.accent
    val colors = DialColors(ClockColor, lerp(Color.Black, accent, CLOCK_ACCENT))
    val minute = secondsFrom(phase = 0, every = MINUTE) / MINUTE
    Crossfade(minute, Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp), tween(1_000), "clock") { shown ->
        val (x, y) = clockPlace(shown)
        Box(Modifier.fillMaxSize(), BiasAlignment(2 * x - 1, 2 * y - 1)) {
            if (dial == null) {
                Text(
                    time.format(Instant.ofEpochMilli(shown * MINUTE).atZone(ZoneId.systemDefault())),
                    color = ClockColor,
                    style = MaterialTheme.typography.displaySmall,
                )
            } else {
                DialPicture(dial, colors, withSeconds = true, Modifier.size(DialSize))
            }
        }
    }
}

private const val MINUTE = 60_000L

/**
 * How far across and down the clock is, from 0 to 1. These steps cover the screen evenly, with one place far from the
 * one before.
 */
internal fun clockPlace(minute: Long): Pair<Float, Float> {
    fun after(step: Double) = (minute * step).mod(1.0).toFloat()
    return after(0.7548776662466927) to after(0.5698402909980532)
}

/** Moves a little every minute, so that nothing burns into the screen. */
@Composable
internal fun Modifier.wandering(): Modifier {
    val minutes by produceState(0) {
        while (true) {
            delay(1.minutes)
            value++
        }
    }
    return offset {
        val (x, y) = wanderedAfter(minutes)
        IntOffset(x.dp.roundToPx(), y.dp.roundToPx())
    }
}

/** In dp, and always less than the margin around the components. The two take turns of different lengths. */
internal fun wanderedAfter(minutes: Int) = wave(minutes, highest = 4) to wave(minutes, highest = 3)

/** Goes from 0 up to [highest], down to its opposite and back, one at a time. */
private fun wave(step: Int, highest: Int): Int =
    highest - abs((step + highest).mod(4 * highest) - 2 * highest)
