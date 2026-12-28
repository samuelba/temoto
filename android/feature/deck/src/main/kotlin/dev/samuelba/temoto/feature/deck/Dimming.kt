package dev.samuelba.temoto.feature.deck

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import dev.samuelba.temoto.core.model.DimAfter
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.time.Duration.Companion.minutes

/** On top of the lowest brightness of the screen, which is still bright in a dark room. */
private const val DARKNESS = 0.6f

/**
 * Darkens [content] when it was not touched for a while, unless [isNeeded]. The touch that wakes it up does nothing
 * else.
 */
@Composable
internal fun Dimming(after: DimAfter, isNeeded: Boolean, onDimmed: (Boolean) -> Unit, content: @Composable () -> Unit) {
    var touches by remember { mutableIntStateOf(0) }
    var isDim by remember { mutableStateOf(false) }
    val tell by rememberUpdatedState(onDimmed)
    LaunchedEffect(after, isNeeded, touches) {
        isDim = false
        val minutes = after.minutes
        if (minutes == null || isNeeded) return@LaunchedEffect
        delay(minutes.minutes)
        isDim = true
    }
    LaunchedEffect(isDim) { tell(isDim) }
    LifecycleResumeEffect(Unit) {
        touches++
        onPauseOrDispose {}
    }
    val darkness by animateFloatAsState(if (isDim) DARKNESS else 0f, tween(if (isDim) 1_000 else 150), label = "darkness")
    Box(
        Modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        if (event.type == PointerEventType.Press || event.type == PointerEventType.Release) touches++
                    }
                }
            }
            .drawWithContent {
                drawContent()
                if (darkness > 0) drawRect(Color.Black, alpha = darkness)
            },
    ) {
        content()
        if (isDim) Box(Modifier.fillMaxSize().pointerInput(Unit) {})
    }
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
